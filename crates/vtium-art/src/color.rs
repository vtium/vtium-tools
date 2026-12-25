//! Convert intensity into VGA colors before emission. Only a real blink
//! survives as a terminal attribute.

use std::io::{self, Write};

#[derive(Clone, Copy)]
enum Color {
    Index(u8),
    Direct([u8; 3]),
}
impl Color {
    fn rgb(self, bright: bool) -> [u8; 3] {
        match self {
            Self::Direct(rgb) => rgb,
            Self::Index(3) if !bright => [170, 85, 0],
            Self::Index(index) => {
                let base = if bright || index >= 8 { 85 } else { 0 };
                [1, 2, 4].map(|bit| base + if index & bit == 0 { 0 } else { 170 })
            }
        }
    }
}

#[derive(Clone, Copy)]
pub(super) struct Pen {
    fg: Color,
    bg: Color,
    bright: bool,
    blink: bool,
    inverse: bool,
    hidden: bool,
}
impl Default for Pen {
    fn default() -> Self {
        Self {
            fg: Color::Index(7),
            bg: Color::Index(0),
            bright: false,
            blink: false,
            inverse: false,
            hidden: false,
        }
    }
}
impl Pen {
    pub fn apply(&mut self, values: &[usize]) {
        let mut params = values.iter().copied();
        while let Some(code) = params.next() {
            match code {
                0 => *self = Self::default(),
                1 | 22 => self.bright = code == 1,
                5 | 25 => self.blink = code == 5,
                7 | 27 => self.inverse = code == 7,
                8 | 28 => self.hidden = code == 8,
                30..=37 => self.fg = Color::Index((code - 30) as u8),
                40..=47 => self.bg = Color::Index((code - 40) as u8),
                39 => self.fg = Color::Index(7),
                49 => self.bg = Color::Index(0),
                90..=97 => self.fg = Color::Index((code - 90 + 8) as u8),
                100..=107 => self.bg = Color::Index((code - 100 + 8) as u8),
                38 | 48 => {
                    if params.next() != Some(2) {
                        break;
                    }
                    let (Some(r), Some(g), Some(b)) = (params.next(), params.next(), params.next())
                    else {
                        break;
                    };
                    self.direct(code == 38, r, g, b);
                }
                _ => {}
            }
        }
    }
    pub fn direct(&mut self, foreground: bool, r: usize, g: usize, b: usize) {
        if let (Ok(r), Ok(g), Ok(b)) = (r.try_into(), g.try_into(), b.try_into()) {
            let color = Color::Direct([r, g, b]);
            if foreground {
                self.fg = color;
            } else {
                self.bg = color;
            }
        }
    }
    pub fn ink(self, ice: bool) -> Ink {
        let mut fg = self.fg.rgb(self.bright);
        let mut bg = self.bg.rgb(self.blink && ice);
        if self.inverse {
            std::mem::swap(&mut fg, &mut bg);
        }
        if self.hidden {
            fg = bg;
        }
        Ink {
            fg,
            bg,
            blink: self.blink && !ice,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) struct Ink {
    fg: [u8; 3],
    bg: [u8; 3],
    blink: bool,
}
impl Ink {
    pub fn write(self, out: &mut impl Write) -> io::Result<()> {
        let [r, g, b] = self.fg;
        let [x, y, z] = self.bg;
        let blink = if self.blink { ";5" } else { "" };
        write!(out, "\x1b[0{blink};38;2;{r};{g};{b};48;2;{x};{y};{z}m")
    }
}
