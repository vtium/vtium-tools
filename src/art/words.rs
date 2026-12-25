//! Help, input errors and diagnostics for the ANSI viewer.

/// Usage shown for a request for help or invalid arguments.
pub const USAGE: &str =
    "Usage: vt art [--print] [--ice] [--width N] [--font NAME] [--verbose] FILE...";
/// The full-screen viewer cannot wait for a pipe while it holds the terminal.
pub const REGULAR_FILE: &str = "The viewer needs a regular file. For a pipe, use --print.";
/// The picture and metadata exceed the input bound.
pub const TOO_LARGE: &str = "The file exceeds 4 MiB.";
/// The viewer stops before drawing an unbounded picture.
pub const LIMIT: &str = "The picture reached the row or drawing limit.";
/// The record cannot supply the layout.
pub fn malformed(field: &str) -> String {
    format!("Ignoring a damaged SAUCE record ({field}).")
}
/// A font the picture asks for has no matching set.
pub fn unknown(font: &str) -> String {
    format!("Unknown font {font:?}. Using IBM VGA.")
}
/// Details of how the viewer interpreted the picture.
pub fn details(picture: &vtium_art::Picture) -> String {
    let width = picture.width();
    let height = picture.height();
    let dropped = picture.dropped();
    let mut result = format!("{width} columns, {height} rows. Skipped {dropped} sequences.");
    if let Some(s) = &picture.sauce {
        let rows = s.height;
        let flags = s.flags;
        let aspect = (flags >> 3) & 3;
        let font = &s.font;
        result.push_str(&format!(
            " SAUCE reports {rows} rows, flags {flags}, aspect {aspect}, font {font:?}."
        ));
    }
    result
}
/// Full-screen mode needs one interactive terminal.
pub const TERMINAL: &str = "Run the viewer in a terminal or use --print.";
/// Entering an active alternate screen would erase the caller's work.
pub const ALTERNATE: &str = "The alternate screen is in use. Leave it before opening a picture.";
/// The terminal stops accepting commands before cleanup finishes.
pub fn cannot_restore(error: &std::io::Error) -> String {
    format!("Cannot restore the screen. {error}")
}
/// The next picture cannot be opened.
pub fn cannot_read(path: &std::path::Path, error: &std::io::Error) -> String {
    format!("Cannot read {path:?}. {error}")
}

/// Actions available in the alternate screen.
pub const HELP: &[&str] = &[
    "Use the arrows, Page Up, Page Down, Home and End to scroll.",
    "Press n or p to change files and q or Esc to leave.",
    "--print        Write the picture to standard output.",
    "--ice          Use bright backgrounds for blinking text.",
    "--width N      Use 1 to 1000 columns without SAUCE. The default is 80.",
    "--font NAME    Ask vtium for this font set while viewing.",
    "--verbose      Report picture dimensions, SAUCE fields and skipped commands.",
];
