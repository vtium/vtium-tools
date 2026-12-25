//! The list of the tools and `vt edit`'s help. `vt art` and `vt copy` hold
//! their own words beside their code.

/// What `vt` alone prints.
pub const TOOLS: &str = "\
Usage: vt TOOL [ARGUMENT]...

  vt edit FILE      read a markdown file, with large headings and pictures
  vt art FILE...    look at BBS ANSI art
  vt copy [FILE]    copy text to the clipboard

Run vt help TOOL for more about a tool. vt works in any terminal, and looks
its best in vtium.
";

/// `vt edit --help`.
pub const EDIT: &str = "\
Usage: vt edit [--profile NAME] FILE

Read a markdown file, with large headings and pictures. Press q to leave.

--profile NAME says how the page looks: notes, book, plain, or a profile of
your own from ~/.config/vt/edit.conf. Without it, the page opens in the
profile that edit.conf picks, or in notes.
";

/// `vt help` with a name that no tool has.
pub fn no_tool(name: &str) -> String {
    format!("There is no tool called {name}. Run vt to see the tools.")
}
