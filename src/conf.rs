//! The configuration files of the tools, one for each tool and person, in
//! the shape of vtium.conf: `key = value` lines, `[kind name]` sections and
//! `#` comments.
//!
//! A line that makes no sense is reported and left out, and the rest of the
//! file still counts. So a file written for a newer tool, or one with a
//! mistake in it, never keeps a tool from starting.

use std::io::Read;
use std::path::PathBuf;

/// The most of a configuration file that a tool reads.
const FILE_MAX: u64 = 1 << 20;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    pub line: usize,
    pub key: String,
    pub value: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Section {
    pub line: usize,
    /// The words between the brackets, such as `profile` and `book`. The
    /// lines before the first section have none.
    pub kind: String,
    pub name: String,
    pub entries: Vec<Entry>,
}

/// Something wrong with one line of a file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Problem {
    pub line: usize,
    pub what: String,
}

pub fn parse(text: &str, problems: &mut Vec<Problem>) -> Vec<Section> {
    let section = |line, kind: &str, name: &str| Section {
        line,
        kind: kind.into(),
        name: name.into(),
        entries: Vec::new(),
    };
    let mut sections = vec![section(1, "", "")];
    for (line, text) in (1..).zip(text.lines().map(str::trim)) {
        if text.is_empty() || text.starts_with('#') {
        } else if let Some(head) = text.strip_prefix('[').and_then(|t| t.strip_suffix(']')) {
            let (kind, name) = head.trim().split_once(' ').unwrap_or((head.trim(), ""));
            sections.push(section(line, kind, name.trim()));
        } else if let Some((key, value)) = text.split_once('=') {
            let entry = Entry {
                line,
                key: key.trim().into(),
                value: value.trim().into(),
            };
            sections
                .last_mut()
                .expect("one is always there")
                .entries
                .push(entry);
        } else {
            problems.push(Problem {
                line,
                what: "expected key = value".into(),
            });
        }
    }
    sections
}

/// The person's folder for the tools' files.
fn folder() -> Option<PathBuf> {
    let absolute = |name| {
        std::env::var_os(name)
            .map(PathBuf::from)
            .filter(|p| p.is_absolute())
    };
    let config = absolute("XDG_CONFIG_HOME").or_else(|| Some(absolute("HOME")?.join(".config")));
    Some(config?.join("vt"))
}

/// The text of the person's file `name`, or nothing where there is none.
pub fn load(name: &str, problems: &mut Vec<Problem>) -> String {
    let Some(path) = folder().map(|f| f.join(name)) else {
        return String::new();
    };
    let mut text = String::new();
    let read = std::fs::metadata(&path).and_then(|m| {
        if !m.is_file() {
            return Err(std::io::Error::other("not a regular file"));
        }
        std::fs::File::open(&path)?
            .take(FILE_MAX)
            .read_to_string(&mut text)
    });
    match read {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
            problems.push(Problem {
                line: 0,
                what: format!("cannot read it: {e}"),
            });
            String::new()
        }
        _ => text,
    }
}
