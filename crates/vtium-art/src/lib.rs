//! A DOS text grid for BBS pictures. Only the grid reaches the output
//! routines. They construct every escape sequence the terminal receives.
//!
//! References:
//! - vtium's ADR-1010 D1–D4: file bounds, SAUCE, DOS cursor motion and
//!   colors.

mod color;
mod grid;
mod sauce;

use color::Ink;
use grid::Grid;
pub use sauce::Sauce;
use std::io::{self, Write};

/// Maximum size of one file, including metadata.
pub const FILE_MAX: usize = 4 * 1024 * 1024;
/// The widest picture accepted from either SAUCE or the command line.
pub const WIDTH_MAX: usize = 1000;

/// Result of playing a file. The terminal size affects the view alone.
pub struct Picture {
    grid: Grid,
    /// The supported record at the end of the file, if any.
    pub sauce: Option<Sauce>,
    /// First invalid field of a record the viewer discarded.
    pub malformed: Option<&'static str>,
}

impl Picture {
    /// A valid SAUCE record takes precedence over a caller's default width.
    pub fn parse(bytes: &[u8], width: usize, ice: bool) -> Option<Self> {
        if bytes.len() > FILE_MAX || !(1..=WIDTH_MAX).contains(&width) {
            return None;
        }
        let (art, record) = sauce::split(bytes);
        let (sauce, malformed) = match record {
            Ok(value) => (value, None),
            Err(field) => (None, Some(field)),
        };
        let width = sauce.as_ref().map_or(width, |s| s.width);
        let mut grid = Grid::new(
            width,
            ice || sauce.as_ref().is_some_and(|s| s.flags & 1 != 0),
        );
        grid.play(art);
        Some(Self {
            grid,
            sauce,
            malformed,
        })
    }

    /// Number of cells in a row, before clipping to a terminal.
    pub fn width(&self) -> usize {
        self.grid.width
    }
    /// Rows drawn or erased since the last screen clear.
    pub fn height(&self) -> usize {
        self.grid.lines.len()
    }
    /// Number of control sequences skipped, including tunes.
    pub fn dropped(&self) -> usize {
        self.grid.dropped
    }
    /// Whether the row or drawing limit stopped playback.
    pub fn truncated(&self) -> bool {
        self.grid.truncated
    }

    /// Write a slice of one row. Each run starts in a known style and
    /// the final reset also stops any blink before the next row.
    pub fn row(&self, out: &mut impl Write, y: usize, left: usize, cols: usize) -> io::Result<()> {
        let Some(line) = self.grid.lines.get(y) else {
            return Ok(());
        };
        let mut previous = None;
        for cell in line.iter().skip(left).take(cols) {
            if previous != Some(cell.ink) {
                cell.ink.write(out)?;
                previous = Some(cell.ink);
            }
            write!(out, "{}", character(cell.byte))?;
        }
        out.write_all(b"\x1b[0m")
    }
}

// The PC text ROM supplies glyphs at control positions. The player
// consumes DOS controls before looking up the glyph for a cell.
// https://www.unicode.org/Public/MAPPINGS/VENDORS/MICSFT/PC/CP437.TXT
const LOW: &str = " ☺☻♥♦♣♠•◘○◙♂♀♪♫☼►◄↕‼¶§▬↨↑↓→←∟↔▲▼";
const HIGH: [&str; 8] = [
    "ÇüéâäàåçêëèïîìÄÅ",
    "ÉæÆôöòûùÿÖÜ¢£¥₧ƒ",
    "áíóúñÑªº¿⌐¬½¼¡«»",
    "░▒▓│┤╡╢╖╕╣║╗╝╜╛┐",
    "└┴┬├─┼╞╟╚╔╩╦╠═╬╧",
    "╨╤╥╙╘╒╓╫╪┘┌█▄▌▐▀",
    "αßΓπΣσµτΦΘΩδ∞φε∩",
    "≡±≥≤⌠⌡÷≈°∙·√ⁿ²■\u{a0}",
];

fn character(byte: u8) -> char {
    match byte {
        32..=126 => char::from(byte),
        127 => '⌂',
        0..=31 => LOW.chars().nth(usize::from(byte)).unwrap_or(' '),
        _ => HIGH[usize::from(byte - 128) / 16]
            .chars()
            .nth(usize::from(byte % 16))
            .unwrap_or(' '),
    }
}

#[cfg(test)]
mod tests {
    // PC ROM glyph order. The player interprets control bytes before
    // conversion. Test their glyph positions here, below that layer.
    #[test]
    fn code_page_437() {
        let expected = include_str!("cp437.txt");
        let rows: Vec<_> = expected.lines().collect();
        assert_eq!(rows.len(), 16);
        for (r, row) in rows.iter().enumerate() {
            assert_eq!(row.chars().count(), 16);
            for (c, glyph) in row.chars().enumerate() {
                let byte = (r * 16 + c) as u8;
                assert_eq!(super::character(byte), glyph, "byte {byte:02x}");
            }
        }
    }
}
