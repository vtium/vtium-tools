//! What the terminal can do, by asking it.

use rustix::fs::{Mode, OFlags};
use std::fs::File;
use std::io::{self, Read, Write};
use vtium_config_terminal::{query, reply};

/// How a large heading is drawn.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Headings {
    /// In bold, at the normal size.
    #[default]
    Bold,
    /// With DEC's double-height lines. Each half of a heading is a line of
    /// its own, so half a heading can stand at the edge of the screen.
    Dec,
    /// With kitty's text sizing, which draws both rows of a heading at once
    /// or none of it.
    Kitty,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Abilities {
    pub headings: Headings,
    pub pictures: bool,
}

/// Opens the terminal at `path`. Reads and writes return at once, so nothing
/// waits on it without a limit, and it does not become the program's own
/// terminal by being opened.
pub fn open(path: &str) -> io::Result<File> {
    let flags = OFlags::RDWR | OFlags::NONBLOCK | OFlags::NOCTTY | OFlags::CLOEXEC;
    Ok(File::from(rustix::fs::open(path, flags, Mode::empty())?))
}

/// What the terminal has said so far.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Answers {
    /// The text of XTVERSION's answer, `DCS > | text ST`, once all of it has
    /// come.
    pub version: Option<Vec<u8>>,
    /// Whether DA1's answer, `CSI ? Ps ; ... c`, has come. Every terminal
    /// answers DA1, and answers in the order it is asked, so a tool asks it
    /// last and stops waiting once it is here.
    pub da1: bool,
}

/// Finds the answers in `heard`. Anything else, such as keys typed
/// meanwhile, is skipped.
pub fn answers(heard: &[u8]) -> Answers {
    let version = past(heard, b"\x1bP>|").and_then(|text| {
        let end = text.windows(2).position(|w| w == b"\x1b\\")?;
        Some(text[..end].to_vec())
    });
    let mut rest = heard;
    let mut da1 = false;
    while let Some(after) = past(rest, b"\x1b[?") {
        rest = after;
        let end = rest.iter().find(|b| !matches!(b, b'0'..=b'9' | b';'));
        if end == Some(&b'c') {
            da1 = true;
            break;
        }
    }
    Answers { version, da1 }
}

/// The bytes of `text` after the first `mark` in it.
fn past<'a>(text: &'a [u8], mark: &[u8]) -> Option<&'a [u8]> {
    let at = text.windows(mark.len()).position(|w| w == mark)?;
    Some(&text[at + mark.len()..])
}

/// Adds what the terminal says to `heard` until DA1's answer has come,
/// `max` bytes have, or `tty` reads nothing more, as `Timed` does once its
/// deadline has passed.
pub fn hear(tty: &mut impl Read, max: usize, heard: &mut Vec<u8>) -> io::Result<()> {
    let mut buf = [0; 512];
    while heard.len() < max && !answers(heard).da1 {
        match tty.read(&mut buf)? {
            0 => break,
            n => heard.extend_from_slice(&buf[..n]),
        }
    }
    Ok(())
}

/// Asks the terminal what it can do. The questions move the cursor, so ask
/// on a screen that is about to be drawn over.
///
/// Text sizing has no question of its own. A terminal that knows it moves
/// the cursor by two cells for a character sent at double size, and by none
/// otherwise.
pub fn probe(tty: &mut (impl Read + Write)) -> io::Result<Abilities> {
    let mut ask = b"\x1b[H\x1b[6n\x1b]66;s=2; \x1b\\\x1b[6n".to_vec();
    ask.extend_from_slice(query::XTVERSION);
    ask.extend(query::graphics(1));
    ask.extend_from_slice(query::DA1);
    tty.write_all(&ask)?;
    let mut heard = Vec::new();
    hear(tty, 8192, &mut heard)?;
    Ok(abilities(&heard))
}

pub fn abilities(heard: &[u8]) -> Abilities {
    let text = String::from_utf8_lossy(heard);
    let version = answers(heard).version.unwrap_or_default();
    let columns: Vec<u32> = text
        .split("\x1b[")
        .filter_map(|s| s.split_once('R')?.0.split_once(';')?.1.parse().ok())
        .collect();
    let headings = if reply::is_vtium(&String::from_utf8_lossy(&version)) {
        Headings::Dec
    } else if matches!(columns[..], [before, after] if after == before + 2) {
        Headings::Kitty
    } else {
        Headings::Bold
    };
    let pictures = text
        .split("\x1b_G")
        .skip(1)
        .any(|s| s.split('\x1b').next().is_some_and(|s| s.ends_with(";OK")));
    Abilities { headings, pictures }
}

/// `text` with a mark for each control character, which the terminal would
/// take as a command.
pub fn clean(text: &str) -> String {
    text.chars()
        .map(|c| if c.is_control() { '\u{fffd}' } else { c })
        .collect()
}

/// Tells the person what went wrong, on standard error, after the name of
/// the tool.
pub fn complain(tool: &str, message: &str) {
    let _ = writeln!(io::stderr(), "{tool}: {}", clean(message));
}

/// Prints a help page. A reader that closes early, as `head` does, is no
/// error.
pub fn print(text: &str) {
    let _ = io::stdout().write_all(text.as_bytes());
}
