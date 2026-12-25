//! Draw only the visible part of the picture. The screen guard drops
//! before the raw mode guard, while the signals that end the viewer are
//! still blocked.
//!
//! References:
//! - vtium's ADR-1010 D5–D6: fonts, scrolling and leaving the view.

use super::{Options, Picture, words};
use crate::terminal;
use nix::sys::signal::{SigSet, Signal};
use nix::sys::signalfd::SignalFd;
use rustix::event::{PollFd, PollFlags, Timespec, poll};
use rustix::termios::{tcgetpgrp, tcgetwinsize};
use std::fs::File;
use std::io::{self, Read, Write};
use std::time::Instant;
use vtium_config_terminal::{
    query, raw,
    reply::{self, Reply},
};

// An exit signal or interrupt key ends the view. Both ask and write_all
// retry Interrupted, so pass cancellation through them as ConnectionAborted.
struct Display<'a> {
    tty: &'a File,
    stop: Option<&'a SignalFd>,
    until: Instant,
}

impl Display<'_> {
    fn ready(&self, interest: PollFlags) -> io::Result<bool> {
        let left = self.until.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return Ok(false);
        }
        let timeout = Timespec::try_from(left).map_err(|_| io::ErrorKind::InvalidInput)?;
        let tty = PollFd::new(self.tty, interest);
        if let Some(stop) = self.stop {
            let mut fds = [tty, PollFd::new(stop, PollFlags::IN)];
            let n = poll(&mut fds, Some(&timeout))?;
            if !fds[1].revents().is_empty() {
                stop.read_signal()?;
                return Err(io::ErrorKind::ConnectionAborted.into());
            }
            Ok(n != 0)
        } else {
            Ok(poll(&mut [tty], Some(&timeout))? != 0)
        }
    }
}

impl Read for Display<'_> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        while self.ready(PollFlags::IN)? {
            match self.tty.read(buf) {
                Ok(0) => return Err(io::ErrorKind::UnexpectedEof.into()),
                Ok(n) if buf[..n].iter().any(|b| matches!(b, 3 | 0x1c)) => {
                    return Err(io::ErrorKind::ConnectionAborted.into());
                }
                Err(e) if e.kind() == io::ErrorKind::WouldBlock => continue,
                result => return result,
            }
        }
        Ok(0)
    }
}

impl Write for Display<'_> {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        loop {
            match self.tty.write(buf) {
                Err(e) if e.kind() == io::ErrorKind::WouldBlock => {
                    if !self.ready(PollFlags::OUT)? {
                        return Err(io::ErrorKind::TimedOut.into());
                    }
                }
                result => return result,
            }
        }
    }
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

fn probe(display: &mut Display<'_>) -> io::Result<(bool, Option<String>)> {
    let deadline = display.until;
    let queries = [query::XTVERSION, query::SCREEN_MODES].concat();
    let id = raw::ask(display, &queries, deadline)?;
    // Mode 1049 clears the alternate screen even when it is already active.
    // Terminals without mode reports retain the usual main-screen default.
    if id.modes.iter().any(|m| matches!(m, (1049, 1 | 3))) {
        return Err(io::Error::other(words::ALTERNATE));
    }
    let visible = !id.modes.iter().any(|m| matches!(m, (25, 2 | 4)));
    if !id.version().is_some_and(reply::is_vtium) || id.attributes.is_none() {
        return Ok((visible, None));
    }
    let answer = raw::ask(display, b"\x1b]50;?\x1b\\", deadline)?;
    if answer.attributes.is_none() {
        return Ok((visible, None));
    }
    let font = answer.replies.into_iter().find_map(|r| match r {
        Reply::Font(name)
            if !name.is_empty()
                && !name.contains(char::is_control)
                && !name.starts_with("trial:")
                && !name.starts_with(['?', '#']) =>
        {
            Some(name)
        }
        _ => None,
    });
    Ok((visible, font))
}

struct View<'a> {
    display: Display<'a>,
    visible: bool,
    restored: &'a mut io::Result<()>,
    original: Option<String>,
}

impl Drop for View<'_> {
    fn drop(&mut self) {
        // Give cleanup one bounded chance even after an interrupt.
        self.display.stop = None;
        self.display.until = raw::deadline();
        let mut restore = String::new();
        if let Some(name) = &self.original {
            restore = format!("\x1b]50;{name}\x1b\\");
        }
        restore.push_str("\x1b[0m");
        if self.visible {
            restore.push_str("\x1b[?25h");
        }
        restore.push_str("\x1b[?1049l");
        *self.restored = self.display.write_all(restore.as_bytes());
    }
}

enum Key {
    Exit,
    Next,
    Previous,
    Left,
    Right,
    Up,
    Down,
    PageUp,
    PageDown,
    Home,
    End,
    Redraw,
}

fn key(tty: &mut &File, signals: &SignalFd) -> io::Result<Key> {
    // Esc can be a key by itself or the start of a cursor key.
    let mut bytes = Vec::with_capacity(8);
    let timeout = Timespec {
        tv_sec: 0,
        tv_nsec: 80_000_000,
    };
    loop {
        let mut fds = [
            PollFd::new(*tty, PollFlags::IN),
            PollFd::new(signals, PollFlags::IN),
        ];
        if poll(&mut fds, (!bytes.is_empty()).then_some(&timeout))? == 0 {
            return Ok(if bytes == b"\x1b" {
                Key::Exit
            } else {
                Key::Redraw
            });
        }
        if !fds[1].revents().is_empty() {
            let signal = signals.read_signal()?.ok_or(io::ErrorKind::Interrupted)?;
            return Ok(if signal.ssi_signo == Signal::SIGWINCH as u32 {
                Key::Redraw
            } else {
                Key::Exit
            });
        }
        let mut byte = [0];
        // In raw mode Ctrl+C and Ctrl+backslash arrive as bytes. They
        // interrupt even when only part of a cursor key has arrived.
        if tty.read(&mut byte)? == 0 || matches!(byte[0], 0x03 | 0x1c) {
            return Ok(Key::Exit);
        }
        bytes.push(byte[0]);
        return Ok(match bytes.as_slice() {
            b"q" => Key::Exit,
            b"n" => Key::Next,
            b"p" => Key::Previous,
            b"\x1b" | b"\x1b[" | b"\x1bO" | b"\x1b[5" | b"\x1b[6" | b"\x1b[1" | b"\x1b[4" => {
                continue;
            }
            b"\x1b[A" | b"\x1bOA" => Key::Up,
            b"\x1b[B" | b"\x1bOB" => Key::Down,
            b"\x1b[C" | b"\x1bOC" => Key::Right,
            b"\x1b[D" | b"\x1bOD" => Key::Left,
            b"\x1b[5~" => Key::PageUp,
            b"\x1b[6~" => Key::PageDown,
            b"\x1b[H" | b"\x1bOH" | b"\x1b[1~" => Key::Home,
            b"\x1b[F" | b"\x1bOF" | b"\x1b[4~" => Key::End,
            _ => {
                bytes.clear();
                continue;
            }
        });
    }
}

impl View<'_> {
    fn show(&mut self, picture: &Picture, opts: &Options, signals: &SignalFd) -> io::Result<Key> {
        self.display.until = raw::deadline();
        if self.original.is_some() {
            let name = opts
                .font
                .as_deref()
                .or_else(|| picture.sauce.as_ref()?.font_set())
                .unwrap_or("ansi-ibm-vga-9x16");
            write!(self.display, "\x1b]50;{name}\x1b\\")?;
        }
        let (mut left, mut top) = (0usize, 0usize);
        let mut row = Vec::new();
        loop {
            let size = tcgetwinsize(self.display.tty)?;
            let cols = usize::from(size.ws_col).max(1);
            let rows = usize::from(size.ws_row).max(1);
            left = left.min(picture.width().saturating_sub(cols));
            top = top.min(picture.height().saturating_sub(rows));
            self.display.until = raw::deadline();
            self.display
                .write_all(b"\x1b[0;48;2;0;0;0m\x1b[2J\x1b[0m")?;
            for y in 0..rows.min(picture.height() - top) {
                row.clear();
                write!(row, "\x1b[{};1H", y + 1)?;
                picture.row(&mut row, top + y, left, cols)?;
                self.display.write_all(&row)?;
            }
            match key(&mut self.display.tty, signals)? {
                Key::Left => left = left.saturating_sub(1),
                Key::Right => left += 1,
                Key::Up => top = top.saturating_sub(1),
                Key::Down => top += 1,
                Key::PageUp => top = top.saturating_sub(rows),
                Key::PageDown => top += rows,
                Key::Home => {
                    left = 0;
                    top = 0;
                }
                Key::End => top = picture.height(),
                Key::Redraw => {}
                other => return Ok(other),
            }
        }
    }
}

pub fn run(opts: &Options) -> io::Result<()> {
    let stdin = io::stdin();
    let stdout = io::stdout();
    let foreground = tcgetpgrp(&stdin);
    if !rustix::termios::isatty(&stdout)
        || !rustix::termios::isatty(&stdin)
        || rustix::fs::fstat(&stdout)?.st_rdev != rustix::fs::fstat(&stdin)?.st_rdev
        || foreground.is_ok_and(|g| g != rustix::process::getpgrp())
    {
        return Err(io::Error::other(words::TERMINAL));
    }
    // A duplicate would share O_NONBLOCK with the shell. A pty can
    // also be open without being the process's controlling terminal.
    let path = if foreground.is_ok() {
        "/dev/tty"
    } else {
        "/proc/self/fd/1"
    };
    let tty = terminal::open(path)?;
    let mut restored = Ok(());
    let shown = play(opts, &tty, &mut restored);
    // Always restore input before reporting a failure. A redirected
    // diagnostic can block or fail too.
    restored.map_err(|e| io::Error::new(e.kind(), words::cannot_restore(&e)))?;
    match shown {
        Ok(picture) => opts.describe(&picture),
        Err(e) if e.kind() == io::ErrorKind::ConnectionAborted => Ok(()),
        Err(e) => Err(e),
    }
}

fn play(opts: &Options, tty: &File, restored: &mut io::Result<()>) -> io::Result<Picture> {
    let load = |i: usize| {
        let path = &opts.files[i];
        opts.read(path)
            .map_err(|e| io::Error::new(e.kind(), words::cannot_read(path, &e)))
    };
    let mut index = 0;
    let mut picture = load(index)?;
    let _raw = raw::Raw::new(tty)?;
    let mut mask = SigSet::empty();
    for s in [
        Signal::SIGINT,
        Signal::SIGTERM,
        Signal::SIGHUP,
        Signal::SIGQUIT,
        Signal::SIGTSTP,
    ] {
        mask.add(s);
    }
    // A resize can wait for the key loop. Exit signals also wake a
    // stalled writer or a query waiting for a reply.
    let stop = SignalFd::new(&mask)?;
    mask.add(Signal::SIGWINCH);
    mask.thread_block()?;
    let signals = SignalFd::new(&mask)?;
    let mut display = Display {
        tty,
        stop: Some(&stop),
        until: raw::deadline(),
    };
    let (visible, original) = probe(&mut display)?;
    let mut view = View {
        display,
        visible,
        original,
        restored,
    };
    view.display.until = raw::deadline();
    view.display.write_all(b"\x1b[?1049h")?;
    if visible {
        view.display.write_all(b"\x1b[?25l")?;
    }
    loop {
        match view.show(&picture, opts, &signals)? {
            Key::Next if index + 1 < opts.files.len() => index += 1,
            Key::Previous if index > 0 => index -= 1,
            Key::Exit => return Ok(picture),
            _ => continue,
        }
        drop(picture);
        picture = load(index)?;
    }
}
