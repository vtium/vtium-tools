//! The configuration files of the tools, one for each tool and person, in
//! the shape of vtium.conf: `key = value` lines, `[kind name]` sections and
//! `#` comments.
//!
//! A line that makes no sense is reported and left out, and the rest of the
//! file still counts. So a file written for a newer tool, or one with a
//! mistake in it, never keeps a tool from starting.

use std::io::Read;
use std::path::{Path, PathBuf};

/// The largest configuration file that a tool reads.
const FILE_MAX: u64 = 64 << 10;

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
    match read(&path) {
        Ok(text) => text,
        Err(e) => {
            if e.kind() != std::io::ErrorKind::NotFound {
                let what = format!("cannot read it: {e}");
                problems.push(Problem { line: 0, what });
            }
            String::new()
        }
    }
}

/// The text of a configuration file, whole or not at all.
pub fn read(path: &Path) -> std::io::Result<String> {
    let wrong = |what| Err(std::io::Error::other(what));
    if !std::fs::metadata(path)?.is_file() {
        return wrong("not a regular file");
    }
    let mut bytes = Vec::new();
    std::fs::File::open(path)?
        .take(FILE_MAX + 1)
        .read_to_end(&mut bytes)?;
    if bytes.len() as u64 > FILE_MAX {
        return wrong("larger than 64 KiB");
    }
    String::from_utf8(bytes).or_else(|_| wrong("not UTF-8 text"))
}
