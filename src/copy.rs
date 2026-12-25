//! `vt copy` copies text to the terminal's clipboard, as `pbcopy` does on
//! macOS: `git rev-parse HEAD | vt copy`.
//!
//! It reads the text from a file or from its standard input, encodes it in
//! base64 and writes it to its own terminal as an OSC 52 sequence, the same
//! sequence that tmux and vim send to copy text. So a copy also works over
//! ssh and through a multiplexer that passes OSC 52 on. After the sequence
//! it asks the terminal who it is, and its exit status says whether vtium
//! answered. In a background job it cannot ask, and says so.
//!
//! The program was `vtium-clipboard`, and `vticlip` for short, before it was
//! a tool of `vt`. Started by either name it still takes the commands `copy`
//! and `paste`. It never reads the clipboard back: `paste` prints that paste
//! is not available and exits 2.
//!
//! References:
//! - vtium's ADR-1007: what a copy writes, the messages and the exit
//!   statuses, and paste left out while the decision on reading the
//!   clipboard is open.

mod tty;
mod words;

use crate::{file, terminal};
use base64::Engine;
use std::ffi::OsString;
use std::io::{self, Read};
use std::path::Path;
use std::process::ExitCode;
use std::time::Duration;

/// The names the program had. A package installs them as links.
pub const OLD_NAMES: [&str; 2] = ["vtium-clipboard", "vticlip"];

/// The most bytes that vtium's clipboard holds. It drops a larger copy
/// whole. The tests compare the number with vtium's own.
pub const CLIPBOARD_MAX: usize = 512 << 10;

/// How long the program waits for the terminal's replies. A terminal that
/// sends no reply within this time counts as not vtium.
///
/// References:
/// - vtium's ADR-1007 D2: the one-second wait.
pub const REPLY_WAIT: Duration = Duration::from_secs(1);

/// How long the program waits for the terminal to take another byte of
/// what it writes. A terminal that takes nothing for this long, as over a
/// stalled ssh connection or after Ctrl+S stopped its output, does not get
/// the copy, and the program gives up rather than hang.
pub const WRITE_STALL: Duration = Duration::from_secs(5);

/// The most reply bytes the program keeps while it waits. vtium's two
/// replies take under 40 bytes, so a terminal that sends more than this
/// is not answering as vtium, and the program stops reading.
pub const REPLIES_MAX: usize = 4096;

/// The two questions the program asks after the copy: XTVERSION,
/// `CSI > 0 q`, which vtium answers with its name, then DA1, `CSI c`,
/// which every terminal answers. A terminal answers in the order it reads,
/// so the DA1 reply marks the end of the replies.
///
/// References:
/// - vtium's ADR-1007 D2: the two questions and their order.
pub const QUERIES: &[u8] = b"\x1b[>0q\x1b[c";

/// The OSC 52 sequence that copies `text`: `ESC ] 52 ; c ; BASE64 ESC \`.
/// BASE64 is the text in standard base64 with padding. The target `c` is
/// the clipboard, which vtium takes into its one selection. The bytes go
/// as they are, whether or not they are valid UTF-8.
///
/// References:
/// - vtium's ADR-1007 D2: the sequence, its target and its terminator.
pub fn sequence(text: &[u8]) -> Vec<u8> {
    let text = base64::engine::general_purpose::STANDARD.encode(text);
    format!("\x1b]52;c;{text}\x1b\\").into_bytes()
}

/// The text to copy, as the program read it.
#[derive(Debug, PartialEq, Eq)]
pub enum Text {
    /// The text, which vtium keeps whole: at most [`CLIPBOARD_MAX`] bytes
    /// once vtium has replaced the bytes that are not valid UTF-8.
    Fits(Vec<u8>),
    /// The text is larger than [`CLIPBOARD_MAX`] bytes. vtium would drop
    /// it whole, so the program copies nothing.
    TooLarge,
    /// The text fits [`CLIPBOARD_MAX`] as it is, but not once vtium has
    /// replaced the bytes that are not valid UTF-8, when it takes `kept`
    /// bytes. vtium would drop it whole, so the program copies nothing.
    TooLargeReplaced {
        /// The text's length with the replacements, as [`kept_len`] counts
        /// it.
        kept: usize,
    },
}

/// Reads the text from `input` to its end, but never more than
/// [`CLIPBOARD_MAX`] bytes and one more, which is enough to tell that the
/// text is too large without reading all of it. Text that fits as it is
/// can still be too large once vtium has replaced its bytes that are not
/// valid UTF-8, so the program checks [`kept_len`] too.
pub fn read_text(input: impl Read) -> io::Result<Text> {
    let Some(text) = file::read(input, CLIPBOARD_MAX)? else {
        return Ok(Text::TooLarge);
    };
    let kept = kept_len(&text);
    Ok(if kept > CLIPBOARD_MAX {
        Text::TooLargeReplaced { kept }
    } else {
        Text::Fits(text)
    })
}

/// The length of a text as vtium keeps it in its clipboard. vtium puts
/// U+FFFD, which takes 3 bytes, in place of each part that is not valid
/// UTF-8, so a text that fits [`CLIPBOARD_MAX`] as it is may not fit once
/// replaced. vtium counts with the same few lines, and the tests compare the
/// two.
pub fn kept_len(text: &[u8]) -> usize {
    let kept = |c: std::str::Utf8Chunk| {
        let replaced = if c.invalid().is_empty() { 0 } else { 3 };
        c.valid().len() + replaced
    };
    text.utf8_chunks().map(kept).sum()
}

/// Whether an XTVERSION text is vtium's: its name, the text before the
/// first `(` or space, is `vtium`. vtium answers `vtium(VERSION)`.
pub fn names_vtium(version: &[u8]) -> bool {
    let name = version
        .split(|b| *b == b'(' || *b == b' ')
        .next()
        .unwrap_or(version);
    name == b"vtium"
}

/// How the program ends, as its exit status.
///
/// References:
/// - vtium's ADR-1007 D3: what each status means.
#[derive(Clone, Copy)]
#[repr(u8)]
enum Exit {
    /// The program did what it was asked: it wrote the copy and the
    /// terminal answered as vtium, or it printed its help or its version.
    Done = 0,
    /// Nothing was copied: the text was too large, the file could not be
    /// read, there was no terminal, or the terminal did not take the copy.
    NothingCopied = 1,
    /// The command line was wrong, or the command was `paste`.
    Usage = 2,
    /// The copy was written, but the terminal did not answer as vtium, or
    /// the program ran in a background job and could not ask.
    Unconfirmed = 3,
}

/// How the person started the program, for its help and its messages.
#[derive(Clone, Copy)]
enum Called<'a> {
    /// `vt copy`.
    Tool,
    /// One of [`OLD_NAMES`], which take the commands `copy` and `paste`.
    Old(&'a str),
}

impl Called<'_> {
    /// The program's name.
    fn name(&self) -> &str {
        match self {
            Called::Tool => "vt copy",
            Called::Old(name) => name,
        }
    }

    /// What a person types to copy.
    fn command(&self) -> String {
        match self {
            Called::Tool => "vt copy".into(),
            Called::Old(name) => format!("{name} copy"),
        }
    }

    fn say(&self, message: &str) {
        terminal::complain(self.name(), message);
    }

    fn wrong(&self, message: &str) -> Exit {
        self.say(message);
        Exit::Usage
    }

    /// `--help` and `--version`, or `None` when `args` ask for neither.
    fn about(&self, args: &[OsString]) -> Option<Exit> {
        let option = args.first()?.to_str()?;
        if !matches!(option, "--help" | "-h" | "--version") {
            return None;
        }
        if args.len() > 1 {
            return Some(self.wrong(&words::takes_nothing_more(option, self.name())));
        }
        if option == "--version" {
            let name = self.name();
            terminal::print(&format!("{name} {}\n", env!("CARGO_PKG_VERSION")));
        } else {
            terminal::print(&words::help(self));
        }
        Some(Exit::Done)
    }
}

/// `vt copy --help`.
pub fn help() -> String {
    words::help(&Called::Tool)
}

/// `vt copy ARGS`.
pub fn run(args: &[OsString]) -> ExitCode {
    let called = Called::Tool;
    let exit = called.about(args).unwrap_or_else(|| copy(called, args));
    ExitCode::from(exit as u8)
}

/// The program started as `name`, one of [`OLD_NAMES`].
pub fn run_as(name: &str, args: &[OsString]) -> ExitCode {
    let called = Called::Old(name);
    let exit = called.about(args).unwrap_or_else(|| {
        let Some((command, rest)) = args.split_first() else {
            return called.wrong(&words::no_command(name));
        };
        match command.to_str() {
            Some("copy") => copy(called, rest),
            Some("paste") => called.wrong(words::PASTE),
            _ => called.wrong(&words::unknown_command(&command.to_string_lossy(), name)),
        }
    });
    ExitCode::from(exit as u8)
}

/// Copies the file in `args`, or standard input: reads the text, checks its
/// size, writes the sequence and the two questions to the terminal, and
/// reads who answered. In a background job it writes the sequence alone.
///
/// References:
/// - vtium's ADR-1007 D2: the steps of a copy and their order.
fn copy(called: Called, args: &[OsString]) -> Exit {
    let name = called.name();
    let refuse = |message: &str| {
        called.say(message);
        Exit::NothingCopied
    };
    let read = match args {
        [] => read_text(io::stdin().lock()).map_err(|e| words::stdin_unreadable(&e.to_string())),
        [path] => std::fs::File::open(path).and_then(read_text).map_err(|e| {
            words::file_unreadable(&Path::new(path).display().to_string(), &e.to_string())
        }),
        _ => return called.wrong(&words::copy_takes_one_file(&called.command())),
    };
    let text = match read {
        Ok(Text::Fits(text)) => text,
        Ok(Text::TooLarge) => return refuse(&words::too_large(CLIPBOARD_MAX)),
        Ok(Text::TooLargeReplaced { kept }) => {
            return refuse(&words::too_large_replaced(kept, CLIPBOARD_MAX));
        }
        Err(message) => return refuse(&message),
    };
    let sent = match tty::exchange(&sequence(&text), QUERIES, REPLY_WAIT, WRITE_STALL) {
        Ok(sent) => sent,
        Err(tty::Failed::Open(e)) => return refuse(&words::no_terminal(name, &e.to_string())),
        Err(tty::Failed::Write(e)) => return refuse(&words::write_failed(name, &e.to_string())),
        Err(tty::Failed::Stalled) => {
            return refuse(&words::stalled(name, WRITE_STALL.as_secs()));
        }
    };
    if std::str::from_utf8(&text).is_err() {
        called.say(words::NOT_UTF8);
    }
    match sent {
        tty::Sent::Replies(replies)
            if terminal::answers(&replies)
                .version
                .is_some_and(|v| names_vtium(&v)) =>
        {
            return Exit::Done;
        }
        tty::Sent::Replies(_) => called.say(words::UNCONFIRMED),
        tty::Sent::Background => called.say(&words::background(name)),
    }
    Exit::Unconfirmed
}
