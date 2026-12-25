//! How `vt edit` lays a page out, from `edit.conf`.
//!
//! A profile says how a person likes to read. The file says what things
//! are, and the terminal limits how far a profile can go, so a tall heading
//! is bold where the terminal has no large text.

use crate::conf::{self, Entry, Problem};
use unicode_width::UnicodeWidthStr;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum HeadingSize {
    #[default]
    Normal,
    /// Twice as wide.
    Wide,
    /// Twice as wide and as tall.
    Tall,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Heading {
    pub size: HeadingSize,
    pub center: bool,
    pub underline: bool,
    /// A line across the column under the heading.
    pub rule: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Profile {
    pub name: String,
    /// The widest a line gets, however wide the screen is.
    pub width: usize,
    pub justify: bool,
    /// The column of text stands in the middle of the screen.
    pub center: bool,
    /// A paragraph after another starts with an indent, not a blank row.
    pub indent: bool,
    pub headings: [Heading; 6],
    /// Code stands between two lines, with its language on the first.
    pub code_box: bool,
    pub center_pictures: bool,
    /// The bullet for each depth of list. Deeper lists repeat the last.
    pub bullets: Vec<String>,
}

pub struct Profiles {
    list: Vec<Profile>,
    pub current: usize,
}

const BUILT_IN: [(&str, &str); 3] = [
    ("plain", include_str!("profiles/plain.conf")),
    ("book", include_str!("profiles/book.conf")),
    ("notes", include_str!("profiles/notes.conf")),
];

/// The profile a page has until the person picks another.
const FIRST: &str = "notes";

impl Default for Profiles {
    fn default() -> Profiles {
        Profiles::read("", &mut Vec::new())
    }
}

impl Profiles {
    /// The profiles built in, then those of the person's `edit.conf`. A
    /// section with a built-in's name changes that profile, and any other
    /// starts from `plain` or from the one its `base` names.
    pub fn read(text: &str, problems: &mut Vec<Problem>) -> Profiles {
        let mut profiles = Profiles {
            list: Vec::new(),
            current: 0,
        };
        for (name, text) in BUILT_IN {
            let mut profile = Profile::empty(name);
            for section in conf::parse(text, problems) {
                profile.set(&section.entries, problems);
            }
            profiles.list.push(profile);
        }
        profiles.choose(FIRST);
        let mut chosen = None;
        for section in conf::parse(text, problems) {
            match section.kind.as_str() {
                "" => {
                    for entry in section.entries {
                        if entry.key == "profile" {
                            chosen = Some(entry);
                        } else {
                            problems.push(unknown(&entry));
                        }
                    }
                }
                "profile" if !section.name.is_empty() => profiles.add(&section, problems),
                kind => {
                    let what = format!("no section is called {kind}");
                    problems.push(Problem {
                        line: section.line,
                        what,
                    });
                }
            }
        }
        if let Some(entry) = chosen
            && !profiles.choose(&entry.value)
        {
            let what = format!("no profile is called {}", entry.value);
            problems.push(Problem {
                line: entry.line,
                what,
            });
        }
        profiles
    }

    fn add(&mut self, section: &conf::Section, problems: &mut Vec<Problem>) {
        let mut entries = section.entries.clone();
        let base = entries
            .iter()
            .position(|e| e.key == "base")
            .map(|at| entries.remove(at));
        let find = |name: &str| self.list.iter().position(|p| p.name == name);
        let from = match &base {
            Some(entry) => find(&entry.value).unwrap_or_else(|| {
                let what = format!("no profile above is called {}", entry.value);
                problems.push(Problem {
                    line: entry.line,
                    what,
                });
                0
            }),
            None => find(&section.name).unwrap_or(0),
        };
        let mut profile = Profile {
            name: section.name.clone(),
            ..self.list[from].clone()
        };
        profile.set(&entries, problems);
        match find(&section.name) {
            Some(at) => self.list[at] = profile,
            None => self.list.push(profile),
        }
    }

    pub fn choose(&mut self, name: &str) -> bool {
        let at = self.list.iter().position(|p| p.name == name);
        self.current = at.unwrap_or(self.current);
        at.is_some()
    }

    pub fn current(&self) -> &Profile {
        &self.list[self.current]
    }

    pub fn names(&self) -> String {
        self.list
            .iter()
            .map(|p| p.name.as_str())
            .collect::<Vec<_>>()
            .join(", ")
    }
}

fn unknown(entry: &Entry) -> Problem {
    Problem {
        line: entry.line,
        what: format!("no key is called {}", entry.key),
    }
}

impl Profile {
    fn empty(name: &str) -> Profile {
        Profile {
            name: name.into(),
            width: 100,
            justify: false,
            center: false,
            indent: false,
            headings: [Heading::default(); 6],
            code_box: false,
            center_pictures: false,
            bullets: vec!["•".into()],
        }
    }

    fn set(&mut self, entries: &[Entry], problems: &mut Vec<Problem>) {
        for entry in entries {
            let value = entry.value.as_str();
            let one_of = |off: &str, on: &str| {
                (value == on)
                    .then_some(true)
                    .or((value == off).then_some(false))
            };
            let done = match entry.key.as_str() {
                "width" => value
                    .parse()
                    .ok()
                    .filter(|w| (20..=500).contains(w))
                    .map(|w| self.width = w),
                "align" => one_of("left", "justify").map(|on| self.justify = on),
                "column" => one_of("left", "center").map(|on| self.center = on),
                "paragraph" => one_of("space", "indent").map(|on| self.indent = on),
                "code" => one_of("bar", "box").map(|on| self.code_box = on),
                "picture" => one_of("left", "center").map(|on| self.center_pictures = on),
                "bullets" => bullets(value).map(|b| self.bullets = b),
                key => match key
                    .strip_prefix("heading-")
                    .and_then(|n| n.parse::<usize>().ok())
                {
                    Some(level @ 1..=6) => heading(value).map(|h| self.headings[level - 1] = h),
                    _ => {
                        problems.push(unknown(entry));
                        continue;
                    }
                },
            };
            if done.is_none() {
                let what = format!("{} cannot be {value}", entry.key);
                problems.push(Problem {
                    line: entry.line,
                    what,
                });
            }
        }
    }
}

fn heading(value: &str) -> Option<Heading> {
    let mut heading = Heading::default();
    for word in value.split_whitespace() {
        match word {
            "normal" => heading.size = HeadingSize::Normal,
            "wide" => heading.size = HeadingSize::Wide,
            "tall" => heading.size = HeadingSize::Tall,
            "left" => heading.center = false,
            "center" => heading.center = true,
            "underline" => heading.underline = true,
            "rule" => heading.rule = true,
            _ => return None,
        }
    }
    Some(heading)
}

fn bullets(value: &str) -> Option<Vec<String>> {
    let bullets: Vec<String> = value.split_whitespace().map(String::from).collect();
    let fits = |b: &String| (1..=4).contains(&b.width()) && !b.contains(char::is_control);
    (!bullets.is_empty() && bullets.iter().all(fits)).then_some(bullets)
}
