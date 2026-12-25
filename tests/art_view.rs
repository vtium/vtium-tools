//! `vt art` on a pty, with vtium's terminal engine at the other end.

use rustix::event::{PollFd, PollFlags, Timespec, poll};
use rustix::process::{Pid, PidfdFlags, Signal, kill_process, pidfd_open};
use rustix::pty::{OpenptFlags, grantpt, openpt, ptsname, unlockpt};
use rustix::termios::{Action as Flow, Winsize, tcflow, tcgetattr, tcsetwinsize};
use std::fs::{File, OpenOptions};
use std::io::{Read, Write};
use std::os::unix::fs::OpenOptionsExt;
use std::process::{Child, Command, Stdio};
use vtium_term::Terminal;

// A pty runs the viewer. The engine at the other end supplies the
// actual version, font and device replies.
struct ChildGuard(Child);
impl Drop for ChildGuard {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

enum Action {
    Navigate,
    Terminate,
    Interrupt(&'static [u8]),
    NextFifo,
    Probe(usize, u8),
    Alternate,
    Hidden,
    Full,
    Stalled,
    Stopped,
}

fn exercise(native: bool, action: Action) {
    let master = openpt(OpenptFlags::RDWR | OpenptFlags::NOCTTY | OpenptFlags::CLOEXEC).unwrap();
    grantpt(&master).unwrap();
    unlockpt(&master).unwrap();
    let name = ptsname(&master, Vec::new()).unwrap();
    let slave = OpenOptions::new()
        .read(true)
        .write(true)
        .custom_flags(rustix::fs::OFlags::NOCTTY.bits() as i32)
        .open(name.to_str().unwrap())
        .unwrap();
    let mut master = File::from(master);
    let stalled = matches!(action, Action::Stalled);
    let width = if stalled { 320 } else { 4 };
    let height = if stalled { 180 } else { 2 };
    tcsetwinsize(
        &slave,
        Winsize {
            ws_col: width,
            ws_row: height,
            ws_xpixel: 0,
            ws_ypixel: 0,
        },
    )
    .unwrap();
    let mut terminal = Terminal::new(4, 2, 0);
    if matches!(action, Action::Alternate) {
        terminal.input(b"\x1b[?1049hKEEP");
    }
    if matches!(action, Action::Hidden | Action::Alternate) {
        terminal.input(b"\x1b[?25l");
    }
    terminal.set_font_ops(true);
    assert!(terminal.set_font_name("terminus"));
    if !native {
        terminal.set_version("other").unwrap();
    }
    let flags = rustix::fs::fcntl_getfl(&slave).unwrap();
    let before = tcgetattr(&slave).unwrap();
    let mut first = tempfile::NamedTempFile::new().unwrap();
    let directory = tempfile::tempdir().unwrap();
    let second = directory.path().join("second.ans");
    first.write_all(b"ABCDE\r\n12345\r\nFGHIJ").unwrap();
    if stalled {
        first.write_all(&vec![b'X'; 320 * 180]).unwrap();
    }
    if matches!(action, Action::NextFifo) {
        rustix::fs::mkfifoat(rustix::fs::CWD, &second, rustix::fs::Mode::RUSR).unwrap();
    } else {
        std::fs::write(&second, b"Next").unwrap();
    }
    let mut child = ChildGuard(
        Command::new(env!("CARGO_BIN_EXE_vtium-tools"))
            .args(["art", "--font", "ibm-vga", "--verbose", "--width"])
            .arg(if stalled { "320" } else { "6" })
            .arg(first.path())
            .arg(second)
            .stdin(
                OpenOptions::new()
                    .read(true)
                    .custom_flags(rustix::fs::OFlags::NOCTTY.bits() as i32)
                    .open(name.to_str().unwrap())
                    .unwrap(),
            )
            .stdout(slave.try_clone().unwrap())
            .stderr(if matches!(action, Action::Full) {
                File::options()
                    .write(true)
                    .open("/dev/full")
                    .unwrap()
                    .into()
            } else if matches!(action, Action::Stopped) {
                slave.try_clone().unwrap().into()
            } else {
                Stdio::null()
            })
            .spawn()
            .unwrap(),
    );
    let pid = Pid::from_raw(child.0.id() as i32).unwrap();
    let pidfd = pidfd_open(pid, PidfdFlags::empty()).unwrap();
    let timeout = Timespec {
        tv_sec: 2,
        tv_nsec: 0,
    };
    let mut seen = Vec::new();
    let mut switched = Vec::new();
    let mut step = 0;
    let steps: [(&[u8], &[u8]); 5] = [
        (
            if matches!(action, Action::Stopped) {
                b"1234\x1b[0m"
            } else {
                b"ABCD"
            },
            b"\x1b[C",
        ),
        (b"BCDE", b"\x1b[B"),
        (b"GHIJ", b"n"),
        (b"Next", b"p"),
        (b"ABCD", b"q"),
    ];
    let mut offset = 0;
    let mut batch = 0;
    let mut exited = [PollFd::new(&pidfd, PollFlags::IN)];
    for _ in 0..80 {
        let mut pollfd = [
            PollFd::new(&master, PollFlags::IN),
            PollFd::new(&pidfd, PollFlags::IN),
        ];
        assert_ne!(
            poll(&mut pollfd, Some(&timeout)).unwrap(),
            0,
            "no output at {step}"
        );
        if pollfd[0].revents().is_empty() {
            break;
        }
        let mut buf = [0; 4096];
        let n = master.read(&mut buf).unwrap();
        seen.extend_from_slice(&buf[..n]);
        if seen.ends_with(b"\x1b[c") {
            batch += 1;
            if let Action::Probe(number, byte) = action
                && number == batch
            {
                master.write_all(&[byte]).unwrap();
            }
        }
        let mut part = &buf[..n];
        while !part.is_empty() {
            let consumed = terminal.input(part);
            assert!(consumed > 0);
            part = &part[consumed..];
            if let Some(font) = terminal.take_font_request() {
                assert!(terminal.set_font_name(&font));
                switched.push(font);
            }
            master.write_all(&terminal.take_replies()).unwrap();
        }
        if seen.ends_with(b"\x1b[?1049l") {
            break;
        }
        if let Some((expected, key)) = steps.get(step)
            && seen[offset..]
                .windows(expected.len())
                .any(|s| s == *expected)
        {
            offset = seen.len();
            match action {
                Action::Navigate => {
                    master.write_all(key).unwrap();
                    step += 1;
                    continue;
                }
                Action::Terminate => kill_process(pid, Signal::TERM).unwrap(),
                Action::Interrupt(bytes) => master.write_all(bytes).unwrap(),
                Action::NextFifo => master.write_all(b"n").unwrap(),
                Action::Stopped => {
                    tcflow(&slave, Flow::OOff).unwrap();
                    master.write_all(b"q").unwrap();
                    break;
                }
                Action::Stalled => {
                    // Reading the first part of the frame can leave room for
                    // the restore sequence. Keep output stopped through exit.
                    tcflow(&slave, Flow::OOff).unwrap();
                    kill_process(pid, Signal::TERM).unwrap();
                    break;
                }
                Action::Full | Action::Hidden | Action::Alternate | Action::Probe(..) => {
                    master.write_all(b"q").unwrap()
                }
            }
            step = steps.len();
        }
    }
    assert_eq!(poll(&mut exited, Some(&timeout)).unwrap(), 1);
    let status = child.0.wait().unwrap();
    assert_eq!(tcgetattr(&slave).unwrap().local_modes, before.local_modes);
    assert_eq!(rustix::fs::fcntl_getfl(&slave).unwrap(), flags);
    let stopped = matches!(action, Action::Stalled | Action::Stopped);
    if stopped {
        tcflow(&slave, Flow::OOn).unwrap();
    }
    let failed = stopped || matches!(action, Action::NextFifo | Action::Alternate | Action::Full);
    assert_eq!(status.code(), Some(i32::from(failed)));
    if stopped {
        assert!(seen.windows(4).any(|s| s == b"ABCD"));
        return;
    }
    assert_eq!(
        terminal.screen().alternate(),
        matches!(action, Action::Alternate)
    );
    assert_eq!(
        terminal.screen().cursor_visible(),
        !matches!(action, Action::Hidden | Action::Alternate)
    );
    if matches!(action, Action::Alternate | Action::Probe(..)) {
        assert!(!seen.windows(8).any(|s| s == b"\x1b[?1049h"));
        assert!(switched.is_empty());
        if let Action::Probe(number, _) = action {
            assert_eq!(batch, number);
        }
        return;
    }
    assert!(seen.ends_with(b"\x1b[?1049l"));
    assert_eq!(step, steps.len());
    if native {
        assert_eq!(switched.first().unwrap(), "ibm-vga");
        assert_eq!(switched.last().unwrap(), "terminus");
    } else {
        assert!(!seen.windows(4).any(|s| s == b"\x1b]50"));
    }
}

#[test]
fn navigation_returns_to_original_font() {
    exercise(true, Action::Navigate);
}
#[test]
fn interrupt_restores_screen_and_terminal() {
    exercise(true, Action::Terminate);
}
#[test]
fn another_terminal_receives_no_font_commands() {
    exercise(false, Action::Navigate);
}

#[test]
fn ctrl_c_interrupts_a_partial_cursor_key() {
    exercise(true, Action::Interrupt(b"\x1b[\x03"));
}

#[test]
fn ctrl_backslash_interrupts_a_partial_cursor_key() {
    exercise(true, Action::Interrupt(b"\x1bO\x1c"));
}

#[test]
fn unopened_fifo_restores_the_terminal_without_waiting_for_a_writer() {
    exercise(true, Action::NextFifo);
}

#[test]
fn ctrl_c_during_the_version_query_cancels_startup() {
    exercise(true, Action::Probe(1, 3));
}

#[test]
fn ctrl_backslash_during_the_font_query_cancels_startup() {
    exercise(true, Action::Probe(2, 0x1c));
}

#[test]
fn the_viewer_leaves_an_existing_alternate_screen_alone() {
    exercise(true, Action::Alternate);
}

#[test]
fn the_cursor_stays_hidden_if_the_caller_hid_it() {
    exercise(true, Action::Hidden);
}

#[test]
fn a_failed_diagnostic_leaves_the_terminal_usable() {
    exercise(true, Action::Full);
}

#[test]
fn a_stalled_reader_cannot_prevent_exit_on_sigterm() {
    exercise(true, Action::Stalled);
}

#[test]
fn stopped_output_reports_a_failed_restore_without_waiting_to_print_the_error() {
    exercise(true, Action::Stopped);
}
