//! The program's own terminal, `/dev/tty`: the copy and the two questions
//! go to it, and the replies come back from it.
//!
//! The program writes to its controlling terminal and never to its
//! standard output, so `vt copy < notes.txt > log` still reaches the
//! terminal. It writes the copy with the terminal's mode as it found it, so
//! Ctrl+C can still end a copy that the terminal is slow to take. Each
//! write waits at most [`WRITE_STALL`](super::WRITE_STALL) for the terminal
//! to take another byte, so a terminal that stops reading cannot hold the
//! program forever.
//!
//! Only then does the program set the mode for the replies and ask its two
//! questions. While it waits for the replies, the terminal is in raw mode,
//! so the replies reach the program at once and never show on the screen.
//! Ctrl+C is an ordinary byte then, and a signal that would end the program
//! waits, so neither can end it before it puts the terminal's mode back. The
//! wait lasts at most [`REPLY_WAIT`](super::REPLY_WAIT).
//!
//! A program in a background job may not change the terminal's mode or
//! read from the terminal: the kernel stops it until the shell brings it to
//! the foreground. In the background, the program therefore writes the copy
//! and asks nothing.
//!
//! References:
//! - vtium's ADR-1007 D2: `/dev/tty`, never standard output, and the mode
//!   for the replies.

use std::fs::File;
use std::io::{self, ErrorKind, Write};
use std::os::fd::AsFd;
use std::time::{Duration, Instant};

use rustix::event::{PollFd, PollFlags, Timespec, poll};
use rustix::termios::tcgetpgrp;
use vtium_config_terminal::raw::{Raw, Timed};

use super::REPLIES_MAX;
use crate::terminal::{self, answers};

/// Why the program could not send the copy.
#[derive(Debug)]
pub enum Failed {
    /// `/dev/tty` would not open: the process has no controlling terminal,
    /// as under cron.
    Open(io::Error),
    /// The terminal would not take the bytes.
    Write(io::Error),
    /// The terminal took no byte for the time the program allows, so the
    /// program gave up partway through the write.
    Stalled,
}

/// What came of an exchange whose bytes were all written.
#[derive(Debug, PartialEq, Eq)]
pub enum Sent {
    /// The program asked its questions, and these bytes came back before
    /// the DA1 reply ended them or the wait ran out.
    Replies(Vec<u8>),
    /// The program runs in a background job, so it wrote the copy and asked
    /// nothing.
    Background,
}

/// Opens `/dev/tty` and runs [`exchange_on`] on it.
pub fn exchange(
    copy: &[u8],
    queries: &[u8],
    wait: Duration,
    stall: Duration,
) -> Result<Sent, Failed> {
    let tty = terminal::open("/dev/tty").map_err(Failed::Open)?;
    exchange_on(&tty, copy, queries, wait, stall)
}

/// Writes `copy` to `tty` with its mode as it is, then sets the mode for
/// the replies, writes `queries`, and returns what the terminal sent back
/// before its DA1 reply ended or `wait` ran out. Each write gives up once
/// the terminal has taken no byte for `stall`. `tty` must be open
/// non-blocking. Once `copy` is written, the copy is sent, whatever comes
/// back.
fn exchange_on(
    tty: &File,
    copy: &[u8],
    queries: &[u8],
    wait: Duration,
    stall: Duration,
) -> Result<Sent, Failed> {
    if in_background(tty) {
        write_all(tty, copy, stall)?;
        return Ok(Sent::Background);
    }
    write_all(tty, copy, stall)?;
    let raw = Raw::new(tty);
    write_all(tty, queries, stall)?;
    let mut replies = Vec::new();
    // A terminal whose mode cannot be set would show its replies as they
    // come, so the program reads none.
    if let Ok(mut raw) = raw {
        let mut timed = Timed::new(tty.as_fd(), Instant::now() + wait);
        // A terminal that hangs up has said all that it will.
        let _ = terminal::hear(&mut timed, REPLIES_MAX, &mut replies);
        // Raw drops the input left unread, which can be the rest of a reply
        // that came late or was cut off. After a full answer the person
        // typed it, and it stays for the shell.
        if answers(&replies).da1 {
            raw.typed_ahead();
        }
    }
    Ok(Sent::Replies(replies))
}

/// Whether the program runs in a background job of `tty`: the terminal's
/// foreground process group is not the program's own. When the terminal
/// cannot say, the program counts as in the foreground.
fn in_background(tty: &File) -> bool {
    tcgetpgrp(tty).is_ok_and(|foreground| foreground != rustix::process::getpgrp())
}

/// Writes all of `bytes` to the non-blocking `tty`. When the terminal takes
/// nothing, the program waits until it can write again, but gives up once
/// the terminal has taken no byte for `stall`.
fn write_all(tty: &File, bytes: &[u8], stall: Duration) -> Result<(), Failed> {
    let mut out = tty;
    let start = Instant::now();
    write_with(
        bytes,
        stall,
        |rest| out.write(rest),
        |wait| ready(tty, wait),
        || start.elapsed(),
    )
}

/// The loop of [`write_all`], with the terminal's write, the wait until it
/// can write again, and the clock passed in, so that a test can play a
/// terminal whose room turns up only as a wait runs out. The clock gives the
/// time since the write began.
///
/// The program gives up at a fixed time: `stall` after the last byte the
/// terminal took. Each wait lasts only for the time left until then, so a
/// signal that ends a wait early adds no time. When a wait ends at that time
/// and reports room, the program gives up all the same. A pty's buffer can
/// make room without waking the program, when the kernel hands buffered
/// bytes on to the terminal's side late, as under load, and the wait then
/// sees the room only as it runs out. The terminal has still taken nothing
/// for the whole wait, and writing into that room would give the write a
/// second `stall` from a terminal that reads nothing.
fn write_with(
    bytes: &[u8],
    stall: Duration,
    mut write: impl FnMut(&[u8]) -> io::Result<usize>,
    mut wait: impl FnMut(Duration) -> bool,
    now: impl Fn() -> Duration,
) -> Result<(), Failed> {
    let mut rest = bytes;
    let mut give_up = now() + stall;
    while !rest.is_empty() {
        match write(rest) {
            Ok(0) => return Err(Failed::Write(ErrorKind::WriteZero.into())),
            Ok(n) => {
                rest = rest.get(n..).unwrap_or_default();
                give_up = now() + stall;
            }
            Err(e) if e.kind() == ErrorKind::Interrupted => {}
            Err(e) if e.kind() == ErrorKind::WouldBlock => {
                let left = give_up.saturating_sub(now());
                if left.is_zero() || !wait(left) || now() >= give_up {
                    return Err(Failed::Stalled);
                }
            }
            Err(e) => return Err(Failed::Write(e)),
        }
    }
    Ok(())
}

/// Waits at most `wait` for `tty` to take more, and says whether it can. A signal that interrupts the wait counts as ready, and
/// the caller tries again.
fn ready(tty: &File, wait: Duration) -> bool {
    let timeout = Timespec::try_from(wait).ok();
    let mut fds = [PollFd::new(tty, PollFlags::OUT)];
    match poll(&mut fds, timeout.as_ref()) {
        Ok(n) => n > 0,
        Err(e) => e == rustix::io::Errno::INTR,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rustix::fs::OFlags;
    use rustix::termios::{LocalModes, OptionalActions, tcgetattr, tcsetattr};
    use std::fs::OpenOptions;
    use std::io::Read;
    use std::os::unix::fs::OpenOptionsExt;

    use rustix::pty::{OpenptFlags, grantpt, openpt, ptsname, unlockpt};

    /// A pty: its master, and its slave opened non-blocking without
    /// becoming this process's controlling terminal.
    fn pair() -> (File, File) {
        let master =
            openpt(OpenptFlags::RDWR | OpenptFlags::NOCTTY | OpenptFlags::CLOEXEC).expect("a pty");
        grantpt(&master).expect("grantpt");
        unlockpt(&master).expect("unlockpt");
        let name = ptsname(&master, Vec::new()).expect("ptsname");
        let slave = OpenOptions::new()
            .read(true)
            .write(true)
            .custom_flags((OFlags::NOCTTY | OFlags::NONBLOCK).bits().cast_signed())
            .open(name.to_str().expect("a path"))
            .expect("the slave");
        (File::from(master), slave)
    }

    /// The input `tty` still holds for the next reader, read in
    /// noncanonical mode so that a line cut off partway counts too.
    fn unread(mut tty: &File) -> Vec<u8> {
        let mut mode = tcgetattr(tty).expect("tcgetattr");
        mode.local_modes.remove(LocalModes::ICANON);
        tcsetattr(tty, OptionalActions::Now, &mode).expect("tcsetattr");
        let mut left = Vec::new();
        let mut buf = [0u8; 256];
        while let Ok(n @ 1..) = tty.read(&mut buf) {
            left.extend_from_slice(&buf[..n]);
        }
        left
    }

    /// A terminal that a test plays for [`write_with`], on a clock that
    /// moves only while the program waits. It takes `room` bytes and then
    /// refuses more.
    #[derive(Default)]
    struct Played {
        elapsed: Duration,
        room: usize,
        taken: usize,
        /// Room that turns up just after the program starts to wait,
        /// without waking it, as a pty does when it hands its buffered bytes
        /// on to the terminal's side. The wait sees this room only once it
        /// runs out.
        silent: usize,
        /// How many waits a signal ends halfway, with no new room.
        interrupts: u32,
        /// One byte of room turns up this often and wakes the program, as
        /// when the terminal reads.
        trickle: Option<Duration>,
    }

    impl Played {
        fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
            if self.room == 0 {
                return Err(ErrorKind::WouldBlock.into());
            }
            let n = bytes.len().min(self.room);
            self.room -= n;
            self.taken += n;
            Ok(n)
        }

        fn wait(&mut self, wait: Duration) -> bool {
            if let Some(every) = self.trickle.filter(|every| *every < wait) {
                self.elapsed += every;
                self.room += 1;
                return true;
            }
            if self.interrupts > 0 {
                self.interrupts -= 1;
                self.elapsed += wait / 2;
                return true;
            }
            self.elapsed += wait;
            self.room += std::mem::take(&mut self.silent);
            self.room > 0
        }
    }

    /// Runs [`write_with`] for `bytes` against `played` with `stall`, and
    /// returns what came of it and the terminal as it was left.
    fn play(played: Played, bytes: &[u8], stall: Duration) -> (Result<(), Failed>, Played) {
        let played = std::cell::RefCell::new(played);
        let result = write_with(
            bytes,
            stall,
            |rest| played.borrow_mut().write(rest),
            |wait| played.borrow_mut().wait(wait),
            || played.borrow().elapsed,
        );
        (result, played.into_inner())
    }

    // Room that the terminal makes without waking the program, and that the
    // wait reports only as it runs out, does not buy the write another
    // WRITE_STALL: the terminal has taken nothing for the whole wait, so the
    // write gives up then. A pty that nobody reads does this when the kernel
    // hands its buffered bytes on to the terminal's side late, as under load.
    #[test]
    fn room_seen_only_as_the_wait_runs_out_ends_the_write() {
        let stall = Duration::from_secs(5);
        let played = Played {
            room: 4,
            silent: 3,
            ..Played::default()
        };
        let (result, played) = play(played, b"0123456789", stall);
        assert!(matches!(result, Err(Failed::Stalled)), "{result:?}");
        assert_eq!(played.taken, 4, "nothing written once the stall ran out");
        assert_eq!(played.elapsed, stall);
    }

    // A signal that ends a wait early gives the write no more time: the
    // write still gives up once the terminal has taken nothing for
    // WRITE_STALL in all.
    #[test]
    fn a_wait_cut_short_by_a_signal_keeps_its_end() {
        let stall = Duration::from_secs(5);
        let played = Played {
            room: 4,
            interrupts: 3,
            ..Played::default()
        };
        let (result, played) = play(played, b"0123456789", stall);
        assert!(matches!(result, Err(Failed::Stalled)), "{result:?}");
        assert_eq!(played.taken, 4);
        assert_eq!(played.elapsed, stall);
    }

    // A terminal that takes a byte now and then, each within WRITE_STALL of
    // the last, gets the whole copy however long that takes, as over a slow
    // line: only a terminal that takes nothing for WRITE_STALL stops it.
    #[test]
    fn a_terminal_that_keeps_taking_bytes_gets_them_all() {
        let stall = Duration::from_secs(5);
        let played = Played {
            room: 4,
            trickle: Some(Duration::from_secs(4)),
            ..Played::default()
        };
        let (result, played) = play(played, b"0123456789", stall);
        assert!(result.is_ok(), "{result:?}");
        assert_eq!(played.taken, 10);
        assert_eq!(played.elapsed, Duration::from_secs(24));
    }

    // A reply that comes after the wait has run out is discarded, so that
    // it never reaches the shell as if it had been typed. With no time to
    // wait, the program reads nothing, and the reply that is already there
    // stands for one that came late.
    #[test]
    fn a_wait_that_runs_out_discards_the_input_left_unread() {
        let (mut master, slave) = pair();
        master.write_all(b"\x1bP>|vt").expect("a reply cut off");
        let sent = exchange_on(&slave, b"", b"", Duration::ZERO, Duration::from_secs(1));
        assert_eq!(sent.expect("sent"), Sent::Replies(Vec::new()));
        assert_eq!(unread(&slave), b"");
    }
    // Keys that come after the whole answer were typed for the shell, so
    // they stay. The answer fills the program's first read exactly, which
    // leaves the keys unread.
    #[test]
    fn keys_typed_after_the_answer_stay_for_the_shell() {
        let (mut master, slave) = pair();
        let answer = b"\x1bP>|vtium(0)\x1b\\\x1b[?62;22c";
        let mut said = vec![b'x'; 512 - answer.len()];
        said.extend_from_slice(answer);
        master.write_all(&said).expect("the answer");
        master.write_all(b"ls").expect("the keys");
        let wait = Duration::from_secs(1);
        let sent = exchange_on(&slave, b"", b"", wait, wait);
        assert_eq!(sent.expect("sent"), Sent::Replies(said));
        assert_eq!(unread(&slave), b"ls");
    }
}
