//! What `vt art --print` writes for a file.

use std::io::Write;
use std::process::{Command, Output};
use vtium_term::{Attrs, Color, Glyph, Rgb, Terminal};

fn run(bytes: &[u8], options: &[&str]) -> Output {
    let mut file = tempfile::NamedTempFile::new().unwrap();
    file.write_all(bytes).unwrap();
    Command::new(env!("CARGO_BIN_EXE_vtium-tools"))
        .args(["art", "--print"])
        .args(options)
        .arg(file.path())
        .output()
        .unwrap()
}

fn print(bytes: &[u8], width: &str) -> String {
    let out = run(bytes, &["--width", width]);
    assert!(out.status.success(), "{:?}", out.stderr);
    String::from_utf8(out.stdout).unwrap()
}

const GREY: &str = "\x1b[0;38;2;170;170;170;48;2;0;0;0m";
const END: &str = "\x1b[0m\r\n";

fn rows(bytes: &[u8], width: &str, expected: &[&str]) {
    let output = print(bytes, width);
    let wanted: String = expected
        .iter()
        .map(|row| format!("{GREY}{row}{END}"))
        .collect();
    assert_eq!(output, wanted);
}

#[test]
fn dos_wrap_and_line_feed() {
    rows(b"abc\r\nd", "3", &["abc", "   ", "d  "]);
    rows(b"a\nb", "3", &["a  ", " b "]);
    rows(b"abc\x1b[2JZ", "3", &["Z  "]);
    rows(b"\x1b[?7l1234", "3", &["124"]);
    rows(
        &[b'X'; 81],
        "80",
        &[&"X".repeat(80), &format!("X{}", " ".repeat(79))],
    );
}

#[test]
fn cursor_save_erase_and_move() {
    rows(
        b"ab\x1b[sCD\x1b[u!\x1b[K\x1b[2;2H?\x1b[A+",
        "5",
        &["ab+  ", " ?   "],
    );
    rows(b"abcde\x1b[2D\x1b[1K", "6", &["    e "]);
    rows(b"abcde\x1b[2D\x1b[1J", "6", &["    e "]);
    rows(b"\x1b[999999999999999999999C*", "4", &["   *"]);
}

#[test]
fn cp437_reaches_the_engine_as_text() {
    let output = print(b"\x01\x10\x7f\xb0\xb1\xb2\xc4\xdb\x82", "10");
    assert_eq!(output, format!("{GREY}☺►⌂░▒▓─█é {END}"));
    let mut terminal = Terminal::new(20, 3, 0);
    assert_eq!(terminal.input(output.as_bytes()), output.len());
    let line = terminal.screen().line(0).unwrap();
    assert!(matches!(line.glyph(line.cells()[7]), Glyph::Char('█')));
    assert!(terminal.replies().is_empty());
}

#[test]
fn bright_is_color_and_blink_is_optional() {
    for (n, rgb) in [
        "85;85;85",
        "255;85;85",
        "85;255;85",
        "255;255;85",
        "85;85;255",
        "255;85;255",
        "85;255;255",
        "255;255;255",
    ]
    .iter()
    .enumerate()
    {
        assert_eq!(
            print(format!("\x1b[1;3{n}mX").as_bytes(), "1"),
            format!("\x1b[0;38;2;{rgb};48;2;0;0;0mX{END}")
        );
    }
    let blink = b"\x1b[5;44mX";
    assert_eq!(
        print(blink, "1"),
        format!("\x1b[0;5;38;2;170;170;170;48;2;0;0;170mX{END}")
    );
    let ice = "\x1b[0;38;2;170;170;170;48;2;85;85;255mX";
    assert_eq!(
        run(blink, &["--ice", "--width", "1"]).stdout,
        format!("{ice}{END}").as_bytes()
    );
    assert_eq!(print(b"\x1b[?33h\x1b[5;44mX", "1"), format!("{ice}{END}"));
    assert_eq!(
        print(b"\x1b[1;12;34;56t\x1b[0;6;5;4tX", "1"),
        format!("\x1b[0;38;2;12;34;56;48;2;6;5;4mX{END}")
    );
}

#[test]
fn sauce_hides_comments_and_overrides_width_and_blink() {
    let mut data = b"\x1b[5;44mABCCOMNT".to_vec();
    data.extend([b'#'; 64]);
    let mut sauce = [0; 128];
    sauce[..7].copy_from_slice(b"SAUCE00");
    sauce[94..98].copy_from_slice(&[1, 1, 2, 0]);
    sauce[104..106].copy_from_slice(&[1, 5]);
    sauce[106..113].copy_from_slice(b"IBM VGA");
    data.extend(sauce);
    let ice = "\x1b[0;38;2;170;170;170;48;2;85;85;255m";
    assert_eq!(print(&data, "5"), format!("{ice}AB{END}{ice}C{GREY} {END}"));
    rows(b"AB\x1aBAD", "2", &["AB"]);
    let bad = run(&data[4..], &["--verbose"]);
    assert!(!bad.stderr.is_empty());
}

#[test]
fn file_commands_cannot_reach_the_host() {
    rows(
        b"A\x1b]52;c;bad\x07B\x1bPbad\x1b\\C\x1b[6nD\x1b[MX\x0eE\x1b[NY\x0eF\x1b[|Z\x0eG\x1b[3MH",
        "8",
        &["ABCDEFGH"],
    );
    rows(b"A\x1b]50;bad", "1", &["A"]);
    let out = run(b"\x1b[6n*", &["--verbose", "--width", "1"]);
    assert!(String::from_utf8_lossy(&out.stderr).contains('1'));
}

#[test]
fn limits_and_usage() {
    for args in [
        &["--width", "0"],
        &["--width", "1001"],
        &["--font", "bad\x1b"],
    ] {
        assert!(!run(b"hi", args).status.success());
    }
    let mut file = vec![0x1a; 4 * 1024 * 1024];
    assert!(run(&file, &[]).status.success());
    file.push(0);
    let out = run(&file, &[]);
    assert!(!out.status.success());
    assert!(out.stdout.is_empty());
    let out = run(b"\x1b[65535;9HX", &["--width", "2"]);
    assert!(out.stdout.len() < 500_000);
    assert!(!out.stderr.is_empty());
}

#[test]
fn help_needs_no_file_or_terminal() {
    let out = Command::new(env!("CARGO_BIN_EXE_vtium-tools"))
        .args(["art", "--help"])
        .output()
        .unwrap();
    assert!(out.status.success());
    assert!(String::from_utf8_lossy(&out.stdout).contains("--print"));
}

#[test]
fn comment_count_and_reserved_flags_cannot_select_a_font() {
    let mut bytes = b"X\x1a".to_vec();
    let mut sauce = [0; 128];
    sauce[..7].copy_from_slice(b"SAUCE00");
    sauce[94..98].copy_from_slice(&[1, 1, 3, 0]);
    sauce[104] = 1;
    bytes.extend(sauce);
    let out = run(&bytes, &["--width", "1"]);
    assert_eq!(out.stdout, format!("{GREY}X{END}").as_bytes());
    assert!(String::from_utf8_lossy(&out.stderr).contains("COMNT"));
    bytes[106] = 0;
    bytes[107] = 128;
    let out = run(&bytes, &["--width", "1"]);
    assert!(String::from_utf8_lossy(&out.stderr).contains("TFlags"));
    assert_eq!(out.stdout, format!("{GREY}X{END}").as_bytes());
}

// The same row as in view-ansi-print, a scenario of vtium's conformance
// tests, which also gives what vtium shows for it.
#[test]
fn shades_then_a_blinking_block() {
    let input = b"\x1b[1;31;44m\xb0\xb1\xb2\x1b[5m\xdb";
    let output = print(input, "4");
    assert_eq!(
        output,
        "\x1b[0;38;2;255;85;85;48;2;0;0;170m░▒▓\x1b[0;5;38;2;255;85;85;48;2;0;0;170m█\x1b[0m\r\n"
    );
    let mut terminal = Terminal::new(4, 2, 0);
    terminal.input(output.as_bytes());
    let line = terminal.screen().line(0).unwrap();
    for (cell, (char, blinks)) in
        (line.cells().iter()).zip([('░', false), ('▒', false), ('▓', false), ('█', true)])
    {
        let style = line.style(*cell);
        assert!(matches!(line.glyph(*cell), Glyph::Char(c) if c == char));
        assert_eq!(style.fg, Color::Rgb(Rgb::new(255, 85, 85)));
        assert_eq!(style.bg, Color::Rgb(Rgb::new(0, 0, 170)));
        assert_eq!(style.attrs.contains(Attrs::BLINK), blinks);
    }
    assert_eq!(terminal.screen().cursor(), (0, 1));
}

#[test]
fn unsupported_escapes_consume_intermediate_bytes_and_the_final_byte() {
    rows(b"A\x1b(BZ\x1b$(BY", "3", &["AZY"]);
}
