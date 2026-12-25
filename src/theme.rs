//! The colors every tool shares, from `theme.conf`.
//!
//! A color is one of the terminal's own sixteen, so the tools follow the
//! person's color scheme.

use crate::conf::{self, Problem};

/// The SGR foreground of each role, or 0 for the terminal's default.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Theme {
    pub heading: u8,
    pub code: u8,
    pub link: u8,
    /// Bullets, numbers and quotation bars.
    pub mark: u8,
    pub note: u8,
    pub tip: u8,
    pub important: u8,
    pub warning: u8,
    pub caution: u8,
}

impl Default for Theme {
    fn default() -> Theme {
        Theme {
            heading: 96,
            code: 36,
            link: 0,
            mark: 33,
            note: 96,
            tip: 92,
            important: 95,
            warning: 93,
            caution: 91,
        }
    }
}

const NAMES: [&str; 8] = [
    "black", "red", "green", "yellow", "blue", "magenta", "cyan", "white",
];

fn color(name: &str) -> Option<u8> {
    let (name, base) = name.strip_prefix("bright-").map_or((name, 30), |n| (n, 90));
    if name == "default" && base == 30 {
        return Some(0);
    }
    NAMES
        .iter()
        .position(|n| *n == name)
        .map(|n| base + n as u8)
}

impl Theme {
    pub fn read(text: &str, problems: &mut Vec<Problem>) -> Theme {
        let mut theme = Theme::default();
        for section in conf::parse(text, problems) {
            if !section.kind.is_empty() {
                let what = format!("no section is called {}", section.kind);
                problems.push(Problem {
                    line: section.line,
                    what,
                });
                continue;
            }
            for entry in section.entries {
                let role = match entry.key.as_str() {
                    "heading" => &mut theme.heading,
                    "code" => &mut theme.code,
                    "link" => &mut theme.link,
                    "mark" => &mut theme.mark,
                    "note" => &mut theme.note,
                    "tip" => &mut theme.tip,
                    "important" => &mut theme.important,
                    "warning" => &mut theme.warning,
                    "caution" => &mut theme.caution,
                    key => {
                        problems.push(Problem {
                            line: entry.line,
                            what: format!("no color is called {key}"),
                        });
                        continue;
                    }
                };
                match color(&entry.value) {
                    Some(value) => *role = value,
                    None => problems.push(Problem {
                        line: entry.line,
                        what: format!("{} is not a color", entry.value),
                    }),
                }
            }
        }
        theme
    }
}
