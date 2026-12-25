//! What the terminal can do, by asking it.

use std::io::{self, Read, Write};
use std::time::{Duration, Instant};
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

/// How long the terminal has to answer.
const WAIT: Duration = Duration::from_millis(1000);

/// Asks the terminal what it can do. The questions move the cursor, so ask
/// on a screen that is about to be drawn over.
///
/// Text sizing has no question of its own. A terminal that knows it moves
/// the cursor by two cells for a character sent at double size, and by none
/// otherwise. DA1 comes last: every terminal answers it, so its answer
/// means that the rest have been answered or never will be.
pub fn probe(tty: &mut (impl Read + Write)) -> io::Result<Abilities> {
    let mut ask = b"\x1b[H\x1b[6n\x1b]66;s=2; \x1b\\\x1b[6n".to_vec();
    ask.extend_from_slice(query::XTVERSION);
    ask.extend(query::graphics(1));
    ask.extend_from_slice(query::DA1);
    tty.write_all(&ask)?;
    let (mut heard, mut buf) = (Vec::new(), [0; 512]);
    let start = Instant::now();
    while start.elapsed() < WAIT && heard.len() < 8192 && !answered(&heard) {
        match tty.read(&mut buf)? {
            0 => break,
            n => heard.extend_from_slice(&buf[..n]),
        }
    }
    Ok(abilities(&heard))
}

/// Whether DA1's answer, `CSI ? ... c`, is in `heard`.
fn answered(heard: &[u8]) -> bool {
    let text = String::from_utf8_lossy(heard);
    text.match_indices("\x1b[?").any(|(at, _)| {
        text[at + 3..]
            .trim_start_matches(|c: char| c.is_ascii_digit() || c == ';')
            .starts_with('c')
    })
}

pub fn abilities(heard: &[u8]) -> Abilities {
    let text = String::from_utf8_lossy(heard);
    let version = text
        .split_once("\x1bP>|")
        .and_then(|(_, rest)| rest.split('\x1b').next());
    let columns: Vec<u32> = text
        .split("\x1b[")
        .filter_map(|s| s.split_once('R')?.0.split_once(';')?.1.parse().ok())
        .collect();
    let headings = if version.is_some_and(reply::is_vtium) {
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
