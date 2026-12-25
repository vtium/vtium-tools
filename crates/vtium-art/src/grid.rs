//! A picture grows downward. Moving the cursor alone does not allocate
//! intervening lines. Only a write or an erase can expose them.

use super::{Ink, color::Pen};
const ROWS_MAX: usize = 10_000;
const SEQUENCE_MAX: usize = 64;

#[derive(Clone, Copy)]
pub(super) struct Cell {
    pub byte: u8,
    pub ink: Ink,
}
impl Default for Cell {
    fn default() -> Self {
        Self {
            byte: b' ',
            ink: Pen::default().ink(false),
        }
    }
}

pub(super) struct Grid {
    pub lines: Vec<Vec<Cell>>,
    pub width: usize,
    pub dropped: usize,
    pub truncated: bool,
    x: usize,
    y: usize,
    saved: (usize, usize),
    wrap: bool,
    ice: bool,
    pen: Pen,
    // A tiny file can otherwise repaint ten million blanks with each ED.
    budget: usize,
}

impl Grid {
    pub fn new(width: usize, ice: bool) -> Self {
        Self {
            lines: Vec::new(),
            width,
            dropped: 0,
            truncated: false,
            x: 0,
            y: 0,
            saved: (0, 0),
            wrap: true,
            ice,
            pen: Pen::default(),
            budget: 64 * 1024 * 1024,
        }
    }

    fn charge(&mut self, count: usize) -> bool {
        if count > self.budget {
            self.truncated = true;
            return false;
        }
        self.budget -= count;
        true
    }

    // Check the whole erase before exposing any new rows.
    fn extend(&mut self, erased_rows: usize) -> bool {
        let n = (self.y + 1).saturating_sub(self.lines.len());
        if !self.charge((n + erased_rows) * self.width) {
            return false;
        }
        while self.lines.len() <= self.y {
            self.lines.push(vec![Cell::default(); self.width]);
        }
        true
    }

    fn write(&mut self, byte: u8) {
        if !self.extend(0) {
            return;
        }
        self.lines[self.y][self.x] = Cell {
            byte,
            ink: self.pen.ink(self.ice),
        };
        if self.x + 1 < self.width {
            self.x += 1;
        } else if self.wrap {
            self.x = 0;
            self.y += 1;
        }
    }

    fn erase(&mut self, display: bool, mode: usize) {
        if mode > 2 {
            self.dropped += 1;
            return;
        }
        if display && mode == 2 {
            self.lines.clear();
            self.x = 0;
            self.y = 0;
            return;
        }
        let first = if display && mode == 1 { 0 } else { self.y };
        let last = if display && mode == 0 {
            self.lines.len().saturating_sub(1).max(self.y)
        } else {
            self.y
        };
        if !self.extend(last - first + 1) {
            return;
        }
        let blank = Cell {
            byte: b' ',
            ink: self.pen.ink(self.ice),
        };
        for y in first..=last {
            let start = if y == self.y && mode == 0 { self.x } else { 0 };
            let end = if y == self.y && mode == 1 {
                self.x + 1
            } else {
                self.width
            };
            self.lines[y][start..end].fill(blank);
        }
    }

    pub fn play(&mut self, mut input: &[u8]) {
        while let Some((&byte, rest)) = input.split_first() {
            if self.truncated || self.y >= ROWS_MAX {
                self.truncated = true;
                break;
            }
            input = rest;
            match byte {
                7 => {}
                8 => self.x = self.x.saturating_sub(1),
                9 => self.x = ((self.x / 8 + 1) * 8).min(self.width - 1),
                10 => self.y += 1,
                13 => self.x = 0,
                27 => input = self.escape(input),
                _ => self.write(byte),
            }
        }
    }

    fn escape<'a>(&mut self, bytes: &'a [u8]) -> &'a [u8] {
        let Some((&kind, rest)) = bytes.split_first() else {
            self.dropped += 1;
            return &[];
        };
        match kind {
            b'[' => {}
            b']' | b'P' | b'_' | b'^' | b'X' => {
                self.dropped += 1;
                for (i, &b) in rest.iter().enumerate() {
                    if kind == b']' && b == 7 {
                        return &rest[i + 1..];
                    }
                    if b == 27 && rest.get(i + 1) == Some(&b'\\') {
                        return &rest[i + 2..];
                    }
                }
                return &[];
            }
            0x20..=0x2f => {
                self.dropped += 1;
                let mut tail = rest;
                while let Some((&b, next)) = tail.split_first() {
                    match b {
                        0x20..=0x2f => tail = next,
                        0x30..=0x7e => return next,
                        _ => break,
                    }
                }
                return tail;
            }
            _ => {
                self.dropped += 1;
                return rest;
            }
        }
        let Some(i) = rest.iter().position(|b| !(0x20..=0x3f).contains(b)) else {
            self.dropped += 1;
            return &[];
        };
        let command = rest[i];
        let tail = &rest[i + 1..];
        if i + 3 > SEQUENCE_MAX || !(0x40..=0x7e).contains(&command) {
            self.dropped += 1;
            return tail;
        }
        if i == 0 && matches!(command, b'M' | b'N' | b'|') {
            self.dropped += 1;
            return tail
                .iter()
                .position(|&b| b == 14)
                .map_or(&[], |n| &tail[n + 1..]);
        }
        if !self.csi(&rest[..i], command) {
            self.dropped += 1;
        }
        tail
    }

    fn csi(&mut self, params: &[u8], command: u8) -> bool {
        if let Some(mode) = params.strip_prefix(b"?") {
            if !matches!(command, b'h' | b'l') {
                return false;
            }
            match mode {
                b"7" => self.wrap = command == b'h',
                b"33" => self.ice = command == b'h',
                _ => return false,
            }
            return true;
        }
        // Even an all-semicolon sequence fits the fixed array. Clamp
        // oversized numbers before applying a cursor displacement.
        let mut args = [0usize; SEQUENCE_MAX];
        let mut index = 0;
        for &b in params {
            match b {
                b';' => index += 1,
                b'0'..=b'9' => args[index] = (args[index] * 10 + usize::from(b - b'0')).min(65535),
                _ => return false,
            }
        }
        let n = args[0].max(1);
        match command {
            b'A' => self.y = self.y.saturating_sub(n),
            b'B' => self.y = (self.y + n).min(ROWS_MAX),
            b'C' => self.x = (self.x + n).min(self.width - 1),
            b'D' => self.x = self.x.saturating_sub(n),
            b'H' | b'f' => {
                self.y = (n - 1).min(ROWS_MAX);
                self.x = (args[1].max(1) - 1).min(self.width - 1);
            }
            b'J' | b'K' => self.erase(command == b'J', args[0]),
            b's' => self.saved = (self.x, self.y),
            b'u' => (self.x, self.y) = self.saved,
            b'm' => self.pen.apply(&args[..=index]),
            b't' if index == 3 && args[0] < 2 => {
                self.pen.direct(args[0] == 1, args[1], args[2], args[3])
            }
            _ => return false,
        }
        true
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn an_erase_that_exceeds_the_budget_preserves_the_picture_height() {
        let mut grid = super::Grid::new(4, false);
        grid.budget = 12;
        grid.play(b"A\x1b[3;1H\x1b[1J");
        assert!(grid.truncated);
        assert_eq!(grid.lines.len(), 1);
        assert_eq!(grid.lines[0][0].byte, b'A');
    }

    #[test]
    fn stop_before_erasing_a_row_past_the_work_limit() {
        let mut grid = super::Grid::new(4, false);
        grid.budget = 12;
        grid.play(b"A\r\nB\x1b[2KX\x1b[1J");
        assert!(grid.truncated);
        assert_eq!(grid.lines[0][0].byte, b'A');
        assert_eq!(grid.lines[1][0].byte, b' ');
        assert_eq!(grid.lines[1][1].byte, b'X');
    }
}
