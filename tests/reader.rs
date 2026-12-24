//! What the reader draws, read back from vtium's own terminal engine.

use std::path::Path;
use vtium_term::{Glyph, LineSize, Terminal};
use vtium_tools::app::{App, Look, Size};
use vtium_tools::conf::Problem;
use vtium_tools::keys::{self, Key};
use vtium_tools::profile::Profiles;
use vtium_tools::terminal::{Abilities, Headings, abilities};
use vtium_tools::theme::Theme;

const COLS: usize = 40;
const ROWS: usize = 8;

struct Reader {
    app: App,
    screen: Terminal,
}

impl Reader {
    fn new(source: &str, headings: Headings) -> Reader {
        Reader::with(
            source,
            Path::new(""),
            Abilities {
                headings,
                pictures: false,
            },
        )
    }

    fn with(source: &str, folder: &Path, abilities: Abilities) -> Reader {
        Reader::look(source, folder, abilities, Look::default())
    }

    /// A page in the profile that `conf` describes, on a vtium console.
    fn profile(source: &str, conf: &str) -> Reader {
        let mut problems = Vec::new();
        let look = Look {
            profiles: Profiles::read(conf, &mut problems),
            ..Look::default()
        };
        assert_eq!(problems, []);
        let abilities = Abilities {
            headings: Headings::Dec,
            pictures: true,
        };
        let folder = Path::new(env!("CARGO_TARGET_TMPDIR"));
        Reader::look(source, folder, abilities, look)
    }

    fn look(source: &str, folder: &Path, abilities: Abilities, look: Look) -> Reader {
        let size = Size {
            cols: COLS,
            rows: ROWS,
            cell: (10, 20),
        };
        let app = App::new("a.md".into(), source.into(), folder, size, abilities, look);
        let mut reader = Reader {
            app,
            screen: Terminal::new(COLS, ROWS, 0),
        };
        reader.draw();
        reader
    }

    fn draw(&mut self) -> String {
        let bytes = self.app.frame();
        assert_eq!(self.screen.input(&bytes), bytes.len());
        String::from_utf8(bytes).unwrap()
    }

    fn keys(&mut self, typed: &str) {
        let mut bytes = typed.as_bytes().to_vec();
        while let Some(key) = keys::take(&mut bytes, true) {
            assert!(!self.app.key(key), "{typed:?} ended the reader");
        }
        self.draw();
    }

    fn row(&self, y: usize) -> String {
        let line = self.screen.screen().line(y).unwrap();
        let text: String = line
            .cells()
            .iter()
            .map(|&cell| match line.glyph(cell) {
                Glyph::Char(c) => c.to_string(),
                Glyph::Cluster(s) => s.to_string(),
                Glyph::Empty => " ".into(),
            })
            .collect();
        text.trim_end().into()
    }

    fn rows(&self) -> Vec<String> {
        (0..ROWS - 1).map(|y| self.row(y)).collect()
    }

    fn size(&self, y: usize) -> LineSize {
        self.screen.screen().line(y).unwrap().flags().size()
    }
}

const PAGE: &str =
    "# Glass\n\nSand and *heat*.\n\n### Colors\n\n- cobalt\n- gold\n\none\n\ntwo\n\nthree\n";

#[test]
fn headings_are_double_height_and_double_width_lines() {
    let r = Reader::new(PAGE, Headings::Dec);
    assert_eq!(
        r.rows(),
        ["Glass", "Glass", "", "Sand and heat.", "", "Colors", ""]
    );
    let sizes: Vec<_> = (0..6).map(|y| r.size(y)).collect();
    use LineSize::*;
    assert_eq!(
        sizes,
        [
            DoubleHeightTop,
            DoubleHeightBottom,
            Single,
            Single,
            Single,
            DoubleWidth
        ]
    );
}

#[test]
fn a_heading_leaves_the_screen_one_half_at_a_time() {
    let mut r = Reader::new(PAGE, Headings::Dec);
    r.keys("j");
    assert_eq!(
        (r.row(0).as_str(), r.size(0)),
        ("Glass", LineSize::DoubleHeightBottom)
    );
    r.keys("j");
    assert_eq!((r.row(0).as_str(), r.size(0)), ("", LineSize::Single));
    // Down past the end stops at the end, and up shows what was there.
    r.keys("GGjjjj");
    assert_eq!(r.row(6), "three");
    r.keys("gg");
    assert_eq!(
        (r.row(0).as_str(), r.size(0)),
        ("Glass", LineSize::DoubleHeightTop)
    );
}

#[test]
fn a_heading_cut_by_the_edge_is_small_text_with_kittys_method() {
    let mut r = Reader::new(PAGE, Headings::Kitty);
    assert!(r.draw().contains("\x1b]66;s=2;Glass\x1b\\"));
    assert!(!r.draw().contains("\x1b#"));
    r.keys("j");
    assert!(!r.draw().contains("\x1b]66"));
    assert_eq!(r.row(0), "Glass");
}

#[test]
fn a_plain_terminal_gets_no_sequence_it_does_not_know() {
    let mut r = Reader::new(PAGE, Headings::Bold);
    let drawn = r.draw();
    assert!(!drawn.contains("\x1b#") && !drawn.contains("\x1b]66") && !drawn.contains("\x1b_G"));
    assert_eq!(r.rows()[..3], ["Glass", "", "Sand and heat."]);
}

#[test]
fn a_file_cannot_send_the_terminal_commands() {
    let evil = "a\x1b[31mb\u{9b}2Jc\x07 [x](<http://a/\x1b]0;t>) [y](http://b/&#27;]0;u)\n\n`\x1b]52;c;AA`\n";
    let mut r = Reader::new(evil, Headings::Dec);
    let drawn = r.draw();
    for bad in ["\x1b[31m", "\u{9b}", "\x07", "\x1b]0;", "\x1b]52"] {
        assert!(!drawn.contains(bad), "{bad:?}");
    }
    assert!(r.row(0).starts_with("a\u{fffd}[31mb"), "{:?}", r.row(0));
    // The links themselves are still there, without the commands in them.
    assert!(
        drawn.contains("\x1b]8;;http://a/]0;t\x1b\\")
            && drawn.contains("\x1b]8;;http://b/]0;u\x1b\\")
    );
}

#[test]
fn lists_quotations_code_and_tables_keep_their_shape() {
    let source =
        "1. first item that is long enough to wrap around\n2. second\n   - inner\n\n> quoted\n";
    let r = Reader::new(source, Headings::Dec);
    assert_eq!(
        r.rows(),
        [
            "1. first item that is long enough to",
            "   wrap around",
            "2. second",
            "   • inner",
            "",
            "│ quoted",
            ""
        ]
    );
    let r = Reader::new(
        "```sh\nls  -l\n```\n\n| a | bb |\n|--:|---|\n| 1 | x |\n| 22 | y |\n",
        Headings::Dec,
    );
    assert_eq!(
        r.rows(),
        [
            "sh",
            "▏ ls  -l",
            "",
            " a │ bb",
            "───┼───",
            " 1 │ x",
            "22 │ y"
        ]
    );
}

#[test]
fn search_goes_to_the_match_and_marks_it() {
    let mut r = Reader::new(PAGE, Headings::Dec);
    r.keys("/GOLD\r");
    assert_eq!(r.row(0), "• gold");
    let line = r.screen.screen().line(0).unwrap();
    let marked: Vec<bool> = line.cells()[..6]
        .iter()
        .map(|&c| line.style(c).attrs.contains(vtium_term::Attrs::INVERSE))
        .collect();
    assert_eq!(marked, [false, false, true, true, true, true]);
    r.keys("/nowhere\r");
    assert!(r.row(ROWS - 1).contains("Not found"));
    assert_eq!(r.row(0), "• gold");
}

#[test]
fn the_bar_counts_the_files_lines_and_can_be_hidden() {
    let mut r = Reader::new(PAGE, Headings::Dec);
    assert_eq!(r.row(ROWS - 1), " a.md   Lines 1 to 6 of 14");
    r.keys(":bar\r");
    assert_eq!(r.row(ROWS - 1), "• cobalt");
    r.keys(":set bar\r:14\r");
    assert!(
        r.row(ROWS - 1).contains("to 14 of 14"),
        "{}",
        r.row(ROWS - 1)
    );
    r.keys(":what\r");
    assert!(r.row(ROWS - 1).contains("No command is called what"));
}

#[test]
fn help_opens_over_the_file_and_closes_to_the_same_place() {
    let mut r = Reader::new(PAGE, Headings::Dec);
    r.keys("jj");
    let before = r.rows();
    r.keys("?");
    assert_eq!(r.row(0), "Reading");
    r.keys("q");
    assert_eq!(r.rows(), before);
    assert!(r.app.key(Key::Char('q')));
}

#[test]
fn a_new_size_keeps_the_place_in_the_file() {
    let source = format!("{}\n\nHERE\n\n{}", "word ".repeat(60), "tail ".repeat(200));
    let mut r = Reader::new(&source, Headings::Dec);
    r.keys("/here\r");
    r.app.resize(Size {
        cols: 20,
        rows: ROWS,
        cell: (10, 20),
    });
    r.draw();
    assert_eq!(r.row(0), "HERE");
}

#[test]
fn a_picture_leaves_the_screen_a_row_at_a_time() {
    let folder = std::env::temp_dir().join(format!("vt-edit-test-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    // A PNG header is all the layout reads: 100 by 80 pixels, so 10 by 4 cells.
    let mut png = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR".to_vec();
    png.extend([0, 0, 0, 100, 0, 0, 0, 80]);
    std::fs::write(folder.join("p.png"), &png).unwrap();
    let abilities = Abilities {
        headings: Headings::Dec,
        pictures: true,
    };
    let mut r = Reader::with("![alt](p.png)\n\nend\n\na\n\nb\n\nc\n", &folder, abilities);
    let first = r.app.frame();
    std::fs::remove_dir_all(&folder).unwrap();
    let first = String::from_utf8(first).unwrap();
    assert!(!first.contains("a=t"), "sent twice");
    assert!(
        first.contains("c=10,r=4,x=0,y=0,w=100,h=80\x1b\\"),
        "{first:?}"
    );
    r.app.key(Key::Char('j'));
    assert!(
        r.draw().contains("\x1b[1;1H\x1b_Ga=p,q=2,C=1")
            && r.draw().contains("r=3,x=0,y=20,w=100,h=60")
    );
    r.keys("jjj");
    r.app.key(Key::Char('k'));
    assert!(r.draw().contains("r=1,x=0,y=60,w=100,h=20"));
    r.app.key(Key::Char('j'));
    assert!(r.draw().contains("a=d,d=i"));
    assert!(!r.draw().contains("\x1b_G"));
}

#[test]
fn answers_say_what_the_terminal_can_do() {
    let vtium =
        b"\x1b[1;1R\x1b[1;3R\x1bP>|vtium(0.1.0-alpha.18)\x1b\\\x1b_Gi=1;OK\x1b\\\x1b[?62;4c";
    let kitty = b"\x1b[1;1R\x1b[1;3R\x1bP>|kitty(0.51.1)\x1b\\\x1b_Gi=1;OK\x1b\\\x1b[?62;c";
    let other = b"\x1b[1;1R\x1b[1;1R\x1b[?6c";
    assert_eq!(
        abilities(vtium),
        Abilities {
            headings: Headings::Dec,
            pictures: true
        }
    );
    assert_eq!(
        abilities(kitty),
        Abilities {
            headings: Headings::Kitty,
            pictures: true
        }
    );
    assert_eq!(abilities(other), Abilities::default());
}

#[test]
fn a_key_split_across_reads_waits_for_its_end() {
    let mut bytes = b"\x1b[".to_vec();
    assert_eq!(keys::take(&mut bytes, false), None);
    bytes.push(b'B');
    assert_eq!(keys::take(&mut bytes, false), Some(Key::Down));
    let mut esc = b"\x1b".to_vec();
    assert_eq!(keys::take(&mut esc, false), None);
    assert_eq!(keys::take(&mut esc, true), Some(Key::Esc));
    let mut e = "é".as_bytes().to_vec();
    assert_eq!(keys::take(&mut e, false), Some(Key::Char('é')));
    assert!(e.is_empty());
}

const NARROW: &str = "profile = mine\n[profile mine]\nbase = book\nwidth = 20\n";

#[test]
fn a_book_page_is_a_justified_column_in_the_middle() {
    let source = "Sand, soda and lime melt into glass.\n\nIt cools slowly.\n";
    let r = Reader::profile(source, NARROW);
    // 10 columns stay empty on each side. The lines that go on fill the
    // column, the last one does not, and an indent starts the next
    // paragraph.
    assert_eq!(
        r.rows()[..4],
        [
            "          Sand, soda  and lime",
            "          melt into glass.",
            "            It cools slowly.",
            "",
        ]
    );
}

#[test]
fn a_centered_heading_is_in_the_middle_at_its_own_size() {
    let r = Reader::profile("# Glass\n\nSand.\n", NARROW);
    // A double-size row is 20 cells wide, so 5 letters start after 7.
    assert_eq!(
        (r.row(0), r.size(0)),
        ("       Glass".into(), LineSize::DoubleHeightTop)
    );
    assert_eq!(r.row(1), "       Glass");
    // The heading's line is as wide as the column.
    assert_eq!(r.row(2), format!("{}{}", " ".repeat(10), "─".repeat(20)));
}

#[test]
fn search_finds_words_that_justifying_moved_apart() {
    let mut r = Reader::profile("one\n\nSand, soda and lime melt into glass.\n", NARROW);
    r.keys("/soda and\r");
    assert!(r.draw().contains("\x1b[0;7msoda   and"));
}

#[test]
fn code_stands_between_two_lines_in_a_box() {
    let r = Reader::profile("```sh\nmake  all\n```\n\nend\n", NARROW);
    let inside = |y: usize| r.row(y).trim_start().to_string();
    assert_eq!(inside(0), format!("─ sh {}", "─".repeat(15)));
    assert_eq!(inside(1), "make  all");
    assert_eq!(inside(2), "─".repeat(20));
    // The bar counts lines of the file, so the box's end is the code's line.
    assert_eq!(inside(4), "end");
}

#[test]
fn each_depth_of_a_list_has_its_bullet_and_the_last_repeats() {
    let conf = "profile = mine\n[profile mine]\nbullets = * +\n";
    let r = Reader::profile("- a\n  - b\n    - c\n\n1. d\n", conf);
    assert_eq!(r.rows()[..5], ["* a", "  + b", "    + c", "", "1. d"]);
}

#[test]
fn a_callout_has_its_title_and_color() {
    let source = "> [!WARNING]\n> Hot glass.\n\n> plain\n";
    let mut r = Reader::new(source, Headings::Dec);
    assert_eq!(r.rows()[..4], ["│ Warning", "│ Hot glass.", "", "│ plain"]);
    let drawn = r.draw();
    assert!(drawn.contains("\x1b[0;1;93mWarning"), "{drawn:?}");
    // Its bar has the color too, and a plain quotation keeps its own.
    assert_eq!(drawn.matches("\x1b[0;93m│ ").count(), 2, "{drawn:?}");
    assert!(drawn.contains("\x1b[0;33m│ "), "{drawn:?}");
}

#[test]
fn a_centered_picture_is_placed_in_the_middle() {
    let mut png = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR".to_vec();
    png.extend_from_slice(&100u32.to_be_bytes());
    png.extend_from_slice(&40u32.to_be_bytes());
    let folder = Path::new(env!("CARGO_TARGET_TMPDIR"));
    std::fs::write(folder.join("middle.png"), png).unwrap();
    // 100 pixels are 10 cells, in a column of 20 that starts after 10.
    let mut r = Reader::profile("![](middle.png)\n", NARROW);
    assert!(r.draw().contains("\x1b[1;16H\x1b_Ga=p"));
}

#[test]
fn a_command_changes_the_profile_and_says_what_there_is() {
    let mut r = Reader::new("Sand.\n\nSoda.\n", Headings::Dec);
    assert_eq!(r.rows()[..3], ["Sand.", "", "Soda."]);
    r.keys(":profile book\r");
    assert_eq!(r.rows()[..3], ["Sand.", "  Soda.", ""]);
    r.keys(":profile\r");
    assert_eq!(r.row(ROWS - 1), " book is on, out of plain, book, notes");
    r.keys(":profile lamp\r");
    assert!(r.row(ROWS - 1).starts_with(" No profile is called lamp."));
    assert_eq!(r.row(1), "  Soda.", "a wrong name changes nothing");
    // The name has to stand alone.
    r.keys(":profiles\r");
    assert!(r.row(ROWS - 1).starts_with(" No command is called"));
}

#[test]
fn a_file_cannot_choose_its_own_profile() {
    let source = "---\nprofile: book\n---\n\nSand.\n\nSoda.\n";
    let r = Reader::new(source, Headings::Dec);
    assert_eq!(r.rows()[..3], ["Sand.", "", "Soda."]);
}

#[test]
fn a_wrong_line_is_reported_and_the_others_count() {
    let conf = "profile = mine\ncolour = red\n[profile mine]\nwidth = 5\nalign = justify\nnonsense\n[page x]\n";
    let mut problems = Vec::new();
    let profiles = Profiles::read(conf, &mut problems);
    let current = profiles.current();
    assert_eq!(
        (current.name.as_str(), current.width, current.justify),
        ("mine", 100, true)
    );
    problems.sort_by_key(|p| p.line);
    let said: Vec<_> = problems.iter().map(|p| (p.line, p.what.as_str())).collect();
    assert_eq!(
        said,
        [
            (2, "no key is called colour"),
            (4, "width cannot be 5"),
            (6, "expected key = value"),
            (7, "no section is called page"),
        ]
    );
}

#[test]
fn the_theme_takes_the_terminals_colors_by_name() {
    let mut problems = Vec::new();
    let theme = Theme::read(
        "heading = red\nlink = bright-blue\ncode = default\nmark = pink\n",
        &mut problems,
    );
    assert_eq!((theme.heading, theme.link, theme.code), (31, 94, 0));
    assert_eq!(theme.mark, Theme::default().mark);
    assert_eq!(
        problems,
        [Problem {
            line: 4,
            what: "pink is not a color".into()
        }]
    );
}

#[test]
fn a_message_cannot_send_the_terminal_commands() {
    let mut r = Reader::new("a\n", Headings::Dec);
    r.app.say("no key is called \x1b[2J");
    assert!(!r.draw().contains("\x1b[2J"));
}

#[test]
fn a_large_heading_starts_where_the_text_does() {
    // 22 of 40 columns would leave 9 on each side, and a double-size line
    // can only start after an even number.
    let conf = "profile = mine\n[profile mine]\nbase = notes\nwidth = 22\nheading-1 = tall\n";
    let r = Reader::profile("# Glass\n\nSand.\n", conf);
    assert_eq!(
        (r.row(0), r.row(3)),
        ("    Glass".into(), "        Sand.".into())
    );
}
