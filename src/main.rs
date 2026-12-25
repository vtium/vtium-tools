//! `vt TOOL`, vtium's small terminal tools.

use nix::sys::signal::{SigSet, Signal};
use nix::sys::signalfd::SignalFd;
use rustix::event::{PollFd, PollFlags, Timespec, poll};
use rustix::termios::tcgetwinsize;
use std::ffi::OsString;
use std::fs::File;
use std::io::{self, Read, Write};
use std::os::fd::AsFd;
use std::path::Path;
use std::process::ExitCode;
use vtium_config_terminal::raw::{Raw, Timed, deadline};
use vtium_tools::app::{App, Look, Size};
use vtium_tools::conf::{self, Problem};
use vtium_tools::profile::Profiles;
use vtium_tools::theme::Theme;
use vtium_tools::{art, copy, file, keys, terminal, words};

/// The largest file the reader opens.
const FILE_MAX: usize = 16 << 20;

fn main() -> ExitCode {
    let args: Vec<_> = std::env::args_os().collect();
    let called = args
        .first()
        .and_then(|a| Path::new(a).file_name()?.to_str());
    let args = args.get(1..).unwrap_or_default();
    if let Some(name) = called.filter(|n| copy::OLD_NAMES.contains(n)) {
        return copy::run_as(name, args);
    }
    let Some((tool, rest)) = args.split_first() else {
        terminal::print(words::TOOLS);
        return ExitCode::SUCCESS;
    };
    match (tool.to_str().unwrap_or(""), rest) {
        ("help" | "--help" | "-h", []) => terminal::print(words::TOOLS),
        ("help", [tool]) => match tool.to_str().unwrap_or("") {
            "edit" => terminal::print(words::EDIT),
            "art" => terminal::print(&art::help()),
            "copy" => terminal::print(&copy::help()),
            _ => {
                terminal::complain("vt", &words::no_tool(&tool.to_string_lossy()));
                return ExitCode::from(2);
            }
        },
        ("--version" | "-V", []) => {
            terminal::print(concat!("vtium-tools ", env!("CARGO_PKG_VERSION"), "\n"));
        }
        ("edit", rest) => return edit(rest),
        ("art", rest) => return art::run(rest),
        ("copy", rest) => return copy::run(rest),
        _ => {
            eprint!("{}", words::TOOLS);
            return ExitCode::from(2);
        }
    }
    ExitCode::SUCCESS
}

fn edit(args: &[OsString]) -> ExitCode {
    let words: Vec<_> = args.iter().map(|a| a.to_str().unwrap_or("")).collect();
    let (path, profile) = match words[..] {
        ["--help" | "-h"] => {
            terminal::print(words::EDIT);
            return ExitCode::SUCCESS;
        }
        [_] => (&args[0], None),
        ["--profile", name, _] => (&args[2], Some(name)),
        _ => {
            eprint!("{}", words::EDIT);
            return ExitCode::from(2);
        }
    };
    match show(Path::new(path), profile) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            terminal::complain("vt edit", &error.to_string());
            ExitCode::FAILURE
        }
    }
}

fn load(path: &Path) -> io::Result<String> {
    if !std::fs::metadata(path)?.is_file() {
        return Err(io::Error::other("not a regular file"));
    }
    let bytes = file::read(File::open(path)?, FILE_MAX)?
        .ok_or_else(|| io::Error::other("larger than 16 MiB"))?;
    String::from_utf8(bytes).map_err(|_| io::Error::other("not UTF-8 text"))
}

fn size(tty: &File) -> io::Result<Size> {
    let w = tcgetwinsize(tty)?;
    let (cols, rows) = (w.ws_col.max(1), w.ws_row.max(1));
    let cell = (u32::from(w.ws_xpixel / cols), u32::from(w.ws_ypixel / rows));
    Ok(Size {
        cols: cols.into(),
        rows: rows.into(),
        // A terminal that gives no size in pixels most likely has cells
        // twice as tall as they are wide.
        cell: if cell.0 == 0 || cell.1 == 0 {
            (8, 16)
        } else {
            cell
        },
    })
}

fn send(tty: &File, bytes: &[u8]) -> io::Result<()> {
    Timed::new(tty.as_fd(), deadline()).write_all(bytes)
}

/// Gives the person's screen back, however the reader ends.
struct Screen<'a>(&'a File);

impl Drop for Screen<'_> {
    fn drop(&mut self) {
        let _ = send(
            self.0,
            b"\x1b[?2026l\x1b[0m\x1b[?1007l\x1b[?7h\x1b[?25h\x1b[?1049l",
        );
    }
}

/// The person's profiles and colors, and what is wrong with their files, if
/// anything is.
fn look(profile: Option<&str>) -> io::Result<(Look, Option<String>)> {
    let (mut edit, mut theme) = (Vec::new(), Vec::new());
    let text = conf::load("edit.conf", &mut edit);
    let mut profiles = Profiles::read(&text, &mut edit);
    let text = conf::load("theme.conf", &mut theme);
    let theme_read = Theme::read(&text, &mut theme);
    if let Some(name) = profile
        && !profiles.choose(name)
    {
        let names = profiles.names();
        let error = format!("no profile is called {name}. There are {names}");
        return Err(io::Error::other(error));
    }
    let count = edit.len() + theme.len();
    let named = |file, problem: &Problem| match problem.line {
        0 => format!("{file}: {}", problem.what),
        line => format!("{file} line {line}: {}", problem.what),
    };
    let first = edit
        .first()
        .map(|p| named("edit.conf", p))
        .or_else(|| theme.first().map(|p| named("theme.conf", p)));
    let message = first.map(|first| match count - 1 {
        0 => first,
        more => format!("{first}, and {more} more"),
    });
    let look = Look {
        profiles,
        theme: theme_read,
    };
    Ok((look, message))
}

/// Shows the file until the person leaves it.
fn show(path: &Path, profile: Option<&str>) -> io::Result<()> {
    let shown = path.display();
    let source = load(path).map_err(|e| io::Error::other(format!("cannot read {shown}: {e}")))?;
    let (look, problem) = look(profile)?;
    let tty = terminal::open("/dev/tty")
        .map_err(|_| io::Error::other("there is no terminal to draw on"))?;
    let _raw = Raw::new(&tty)?;
    // Raw holds the signals that end a program, so they arrive here and the
    // screen is given back first.
    let mut mask = SigSet::empty();
    for signal in [
        Signal::SIGTERM,
        Signal::SIGHUP,
        Signal::SIGINT,
        Signal::SIGQUIT,
        Signal::SIGWINCH,
    ] {
        mask.add(signal);
    }
    mask.thread_block()?;
    let signals = SignalFd::new(&mask)?;
    let _screen = Screen(&tty);
    // 1007 makes the mouse wheel send the arrow keys, and leaves selecting
    // text with the mouse to the terminal.
    send(&tty, b"\x1b[?1049h\x1b[?7l\x1b[?1007h")?;
    let abilities = terminal::probe(&mut Timed::new(tty.as_fd(), deadline()))?;
    let name = path
        .file_name()
        .unwrap_or(path.as_os_str())
        .to_string_lossy()
        .into_owned();
    let folder = path.parent().unwrap_or(Path::new(""));
    let mut app = App::new(name, source, folder, size(&tty)?, abilities, look);
    if let Some(problem) = problem {
        app.say(&problem);
    }
    let end = run(&tty, &signals, &mut app);
    let _ = send(&tty, &app.forget());
    end
}

fn run(tty: &File, signals: &SignalFd, app: &mut App) -> io::Result<()> {
    let mut typed = Vec::new();
    let mut buf = [0; 4096];
    loop {
        send(tty, &app.frame())?;
        // Esc is a key by itself and also the start of others.
        let wait = Timespec {
            tv_sec: 0,
            tv_nsec: 50_000_000,
        };
        loop {
            let mut fds = [
                PollFd::new(tty, PollFlags::IN),
                PollFd::new(signals, PollFlags::IN),
            ];
            let ready = poll(&mut fds, (!typed.is_empty()).then_some(&wait))?;
            let (input, signal) = (!fds[0].revents().is_empty(), !fds[1].revents().is_empty());
            if signal {
                match signals.read_signal()? {
                    Some(s) if s.ssi_signo == Signal::SIGWINCH as u32 => app.resize(size(tty)?),
                    _ => return Ok(()),
                }
            }
            if input {
                match (&*tty).read(&mut buf) {
                    Ok(0) => return Ok(()),
                    Ok(n) => typed.extend_from_slice(&buf[..n]),
                    Err(e) if e.kind() == io::ErrorKind::WouldBlock => {}
                    Err(e) => return Err(e),
                }
            }
            // Every key that has arrived is acted on before the next frame,
            // so a held key never runs ahead of the screen.
            let mut acted = signal;
            while let Some(key) = keys::take(&mut typed, ready == 0) {
                acted = true;
                if app.key(key) {
                    return Ok(());
                }
            }
            if acted {
                break;
            }
        }
    }
}
