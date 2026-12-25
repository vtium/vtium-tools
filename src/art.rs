//! `vt art` shows BBS ANSI art, in a view that scrolls or as text on
//! standard output.
//!
//! It reads one picture at a time, and vtium-art turns the picture into
//! rows. A file never supplies terminal commands.
//!
//! References:
//! - vtium's ADR-1010: the viewer, its options, its limits and its font
//!   sets.

mod view;
mod words;

use crate::{file, terminal};
use std::ffi::OsString;
use std::io::{self, Write};
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use vtium_art::{FILE_MAX, Picture, WIDTH_MAX};

#[derive(Default)]
struct Options {
    print: bool,
    ice: bool,
    verbose: bool,
    width: usize,
    font: Option<String>,
    files: Vec<PathBuf>,
}

impl Options {
    fn parse(args: &[OsString]) -> Option<Self> {
        let mut opts = Self {
            width: 80,
            ..Self::default()
        };
        let mut args = args.iter();
        while let Some(arg) = args.next() {
            match arg.to_str() {
                Some("--print") => opts.print = true,
                Some("--ice") => opts.ice = true,
                Some("--verbose") => opts.verbose = true,
                Some("--width") => {
                    opts.width = args.next()?.to_str()?.parse().ok()?;
                    if !(1..=WIDTH_MAX).contains(&opts.width) {
                        return None;
                    }
                }
                Some("--font") => {
                    let name = args.next()?.to_str()?;
                    if !valid_name(name) {
                        return None;
                    }
                    opts.font = Some(name.into());
                }
                Some("--") => {
                    opts.files.extend(args.map(PathBuf::from));
                    break;
                }
                Some(s) if s.starts_with('-') => return None,
                _ => opts.files.push(arg.into()),
            }
        }
        (!opts.files.is_empty()).then_some(opts)
    }

    fn read(&self, path: &Path) -> io::Result<Picture> {
        // During navigation the terminal is raw and signals wait for the
        // key loop. Opening a pipe must not wait for a writer here.
        let mut options = std::fs::File::options();
        if !self.print {
            let flags = rustix::fs::OFlags::NONBLOCK | rustix::fs::OFlags::NOCTTY;
            options.custom_flags(flags.bits() as i32);
        }
        let file = options.read(true).open(path)?;
        if !self.print && !file.metadata()?.is_file() {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                words::REGULAR_FILE,
            ));
        }
        file::read(file, FILE_MAX)?
            .and_then(|bytes| Picture::parse(&bytes, self.width, self.ice))
            .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, words::TOO_LARGE))
    }

    fn describe(&self, picture: &Picture) -> io::Result<()> {
        let mut err = io::stderr().lock();
        if let Some(field) = picture.malformed {
            writeln!(err, "{}", words::malformed(field))?;
        }
        if picture.truncated() {
            writeln!(err, "{}", words::LIMIT)?;
        }
        if let Some(s) = &picture.sauce
            && self.font.is_none()
            && s.font_set().is_none()
        {
            writeln!(err, "{}", words::unknown(&s.font))?;
        }
        if self.verbose {
            writeln!(err, "{}", words::details(picture))?;
        }
        Ok(())
    }

    fn run(&self) -> io::Result<()> {
        if !self.print {
            return view::run(self);
        }
        let mut out = io::stdout().lock();
        let width = rustix::termios::tcgetwinsize(&out)
            .ok()
            .map(|s| usize::from(s.ws_col))
            .filter(|&n| n > 0)
            .unwrap_or(WIDTH_MAX);
        for path in &self.files {
            let picture = self
                .read(path)
                .map_err(|e| io::Error::new(e.kind(), words::cannot_read(path, &e)))?;
            self.describe(&picture)?;
            for y in 0..picture.height() {
                picture.row(&mut out, y, 0, width)?;
                out.write_all(b"\r\n")?;
            }
        }
        out.flush()
    }
}

fn valid_name(name: &str) -> bool {
    (1..=64).contains(&name.len())
        && !name.starts_with('.')
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"._+-".contains(&b))
}

/// `vt art --help`.
pub fn help() -> String {
    let lines = [words::USAGE].iter().chain(words::HELP);
    lines.map(|line| format!("{line}\n")).collect()
}

/// `vt art ARGS`.
pub fn run(args: &[OsString]) -> ExitCode {
    if args.first().is_some_and(|s| s == "--help" || s == "-h") {
        terminal::print(&help());
        return ExitCode::SUCCESS;
    }
    let Some(opts) = Options::parse(args) else {
        eprintln!("{}", words::USAGE);
        return ExitCode::from(2);
    };
    if let Err(err) = opts.run() {
        // A timed-out terminal may also be the destination for errors.
        if err.kind() != io::ErrorKind::TimedOut || !rustix::termios::isatty(io::stderr()) {
            terminal::complain("vt art", &err.to_string());
        }
        return ExitCode::FAILURE;
    }
    ExitCode::SUCCESS
}
