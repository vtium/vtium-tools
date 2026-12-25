//! Instructions and errors for the ANSI tour example.

/// The two ways to start the tour.
pub const USAGE: &str = "Use ansi-tour write NEW_DIRECTORY or ansi-tour archive MIRROR.";

/// A partial mirror can omit pictures, but it must contain at least one.
pub const EMPTY: &str =
    "No tour pictures found. Choose the directory that contains the year folders.";

/// A selected path must resolve to a regular file inside the collection.
pub const INVALID: &str = "Each tour picture must be a regular file inside the mirror.";

/// The archive needs the interactive viewer on the command search path.
pub fn viewer(error: std::io::Error) -> String {
    format!("Cannot start vtium-tools. Check your PATH. {error}")
}
