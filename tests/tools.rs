//! The list of the tools, and their help pages.

use std::process::{Command, Output};

fn vt(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_vtium-tools"))
        .args(args)
        .output()
        .unwrap()
}

/// What `args` print on standard output, with nothing on standard error.
fn page(args: &[&str]) -> String {
    let out = vt(args);
    assert_eq!(out.status.code(), Some(0), "{args:?}");
    assert_eq!(out.stderr, b"", "{args:?}");
    String::from_utf8(out.stdout).unwrap()
}

#[test]
fn vt_alone_lists_its_tools_on_a_short_screen() {
    let list = page(&[]);
    for tool in ["vt edit ", "vt art ", "vt copy "] {
        assert!(list.contains(tool), "{list}");
    }
    assert!(list.lines().count() <= 12, "{list}");
    assert!(list.lines().all(|l| l.len() < 80), "{list}");
    for args in [["help"], ["--help"], ["-h"]] {
        assert_eq!(page(&args), list);
    }
}

#[test]
fn each_way_to_ask_for_a_tools_help_gives_the_same_page() {
    for tool in ["edit", "art", "copy"] {
        let help = page(&["help", tool]);
        assert!(help.starts_with(&format!("Usage: vt {tool} ")), "{help}");
        assert_eq!(page(&[tool, "--help"]), help);
        assert_eq!(page(&[tool, "-h"]), help);
    }
}

#[test]
fn a_wrong_command_line_exits_2() {
    for args in [
        &["cut"][..],
        &["help", "cut"],
        &["help", "copy", "art"],
        &["edit"],
        &["edit", "a", "b"],
        &["art"],
        &["art", "--slow", "a.ans"],
        &["copy", "a", "b"],
        &["copy", "--help", "a"],
    ] {
        let out = vt(args);
        assert_eq!(out.status.code(), Some(2), "{args:?}");
        assert_eq!(out.stdout, b"", "{args:?}");
        assert!(!out.stderr.is_empty(), "{args:?}");
    }
}
