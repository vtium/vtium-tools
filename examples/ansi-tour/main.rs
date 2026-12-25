//! Make a pair of original demo pictures or open a local selection in
//! the regular viewer. Archive files stay outside the demo directory.
//!
//! References:
//! - vtium's ADR-1010 D3: the viewer interprets the file in its own grid.
//! - vtium's ADR-1010 D7: archived art stays outside the project.

mod scenes;
#[cfg(test)]
mod tests;
mod words;

use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::{fs, io};

const PICKS: &[&str] = &[
    "1990/1990/raw/ABYSS.ANS",
    "2014/blocktronics_wtf4/raw/Blocktronics-WTF4_Megajoint.ans",
    "2026/laz21/raw/ra-goopz.ans",
    "2026/mist0826/raw/DAROKIN-PRETTYEYES.ANS",
];

fn select(root: &Path) -> io::Result<Vec<PathBuf>> {
    let root = root.canonicalize()?;
    let mut paths = Vec::new();
    for pick in PICKS {
        let path = match root.join(pick).canonicalize() {
            Ok(path) => path,
            Err(e) if e.kind() == io::ErrorKind::NotFound => continue,
            Err(e) => return Err(e),
        };
        if !path.starts_with(&root) || !path.is_file() {
            return Err(io::Error::other(words::INVALID));
        }
        paths.push(path);
    }
    if paths.is_empty() {
        return Err(io::Error::other(words::EMPTY));
    }
    Ok(paths)
}

fn write_demo(dir: &Path) -> io::Result<()> {
    fs::create_dir(dir)?;
    scenes::draw(&dir.join("01-beacon.ans"), 80, scenes::beacon)?;
    scenes::draw(&dir.join("02-skyline.ans"), 144, scenes::skyline)
}

fn main() -> io::Result<()> {
    let mut args = std::env::args_os().skip(1);
    match (args.next().as_deref(), args.next(), args.next()) {
        (Some(mode), Some(path), None) if mode == "write" => write_demo(Path::new(&path)),
        (Some(mode), Some(path), None) if mode == "archive" => {
            let files = select(Path::new(&path))?;
            let error = Command::new("vtium-tools")
                .args(["art", "--"])
                .args(files)
                .exec();
            Err(io::Error::other(words::viewer(error)))
        }
        (Some(mode), None, None) if mode == "--help" => {
            println!("{}", words::USAGE);
            Ok(())
        }
        _ => Err(io::Error::other(words::USAGE)),
    }
}
