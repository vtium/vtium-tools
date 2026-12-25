//! Markdown to rows.

use crate::page::{Cell, Kind, Page, Picture, Style};
use pulldown_cmark::{Alignment, CodeBlockKind, Event, HeadingLevel, Options, Parser, Tag, TagEnd};
use std::io::Read;
use std::ops::Range;
use std::path::Path;
use unicode_segmentation::UnicodeSegmentation;
use unicode_width::UnicodeWidthStr;

/// The widest a line of prose gets, however wide the screen is.
const PROSE_MAX: usize = 100;
/// The narrowest a table's column gets.
const COLUMN_MIN: usize = 4;

const CODE: u8 = 36;
const MARK: u8 = 33;
const HEADING: u8 = 96;

/// What the layout has to know of the screen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Room {
    pub cols: usize,
    pub rows: usize,
    /// A cell's size in pixels.
    pub cell: (u32, u32),
    /// Headings can be twice as tall and wide.
    pub tall: bool,
    /// Headings can be twice as wide alone.
    pub wide: bool,
    pub pictures: bool,
}

/// What a container writes before each row in it: a list item's bullet on
/// its first row and blanks after it, or a quotation's bar on every row.
struct Prefix {
    first: Option<String>,
    rest: String,
    style: Style,
}

struct Layout<'a> {
    page: Page,
    room: Room,
    folder: &'a Path,
    prefixes: Vec<Prefix>,
    styles: Vec<Style>,
    inline: Vec<Cell>,
    /// Each open list's next number, or `None` for bullets.
    lists: Vec<Option<u64>>,
    /// A container just opened, so its first block needs no blank row.
    fresh: bool,
    /// The picture being read: its path, and where its alternative text
    /// starts in `inline`.
    picture: Option<(String, usize)>,
    table: Option<Table>,
    at: usize,
}

#[derive(Default)]
struct Table {
    align: Vec<Alignment>,
    rows: Vec<Vec<Vec<Cell>>>,
}

pub fn layout(source: &str, folder: &Path, room: Room) -> Page {
    let mut l = Layout {
        page: Page::new(source),
        room,
        folder,
        prefixes: Vec::new(),
        styles: vec![Style::default()],
        inline: Vec::new(),
        lists: Vec::new(),
        fresh: true,
        picture: None,
        table: None,
        at: 0,
    };
    let options = Options::ENABLE_TABLES
        | Options::ENABLE_STRIKETHROUGH
        | Options::ENABLE_TASKLISTS
        | Options::ENABLE_YAML_STYLE_METADATA_BLOCKS;
    let mut skip = None;
    for (event, range) in Parser::new_ext(source, options).into_offset_iter() {
        l.at = range.start;
        match (&skip, &event) {
            (None, Event::Start(Tag::MetadataBlock(_))) => skip = Some(()),
            (Some(()), Event::End(TagEnd::MetadataBlock(_))) => skip = None,
            (Some(()), _) => {}
            _ => l.event(event, range),
        }
    }
    l.flush();
    l.page
}

impl Layout<'_> {
    fn event(&mut self, event: Event<'_>, range: Range<usize>) {
        match event {
            Event::Start(tag) => self.start(tag),
            Event::End(tag) => self.end(tag),
            Event::Text(text) => self.write(&text, self.style(), range.start),
            Event::Code(text) => {
                let style = Style {
                    color: CODE,
                    ..self.style()
                };
                // The range holds the backticks too.
                let fence = (range.len().saturating_sub(text.len())) / 2;
                self.write(&text, style, range.start + fence);
            }
            Event::SoftBreak => self.write(" ", self.style(), range.start),
            Event::HardBreak => self.write("\n", self.style(), range.start),
            Event::Rule => {
                self.gap();
                let line = "─".repeat(self.width());
                let cells = self.make(
                    &line,
                    Style {
                        dim: true,
                        ..Style::default()
                    },
                    range.start,
                );
                self.emit(Kind::Line, cells);
            }
            Event::TaskListMarker(done) => {
                let mark = if done { "[x] " } else { "[ ] " };
                self.write(
                    mark,
                    Style {
                        color: MARK,
                        ..self.style()
                    },
                    range.start,
                );
            }
            Event::Html(_)
            | Event::InlineHtml(_)
            | Event::InlineMath(_)
            | Event::DisplayMath(_)
            | Event::FootnoteReference(_) => {}
        }
    }

    fn start(&mut self, tag: Tag<'_>) {
        let style = self.style();
        match tag {
            Tag::Paragraph => self.gap(),
            Tag::Heading { level, .. } => {
                self.flush();
                self.gap();
                self.styles.push(Style {
                    bold: true,
                    underline: level >= HeadingLevel::H4,
                    color: if level <= HeadingLevel::H3 {
                        HEADING
                    } else {
                        0
                    },
                    ..Style::default()
                });
            }
            Tag::BlockQuote(_) => {
                self.flush();
                self.gap();
                self.prefixes.push(Prefix {
                    first: None,
                    rest: "│ ".into(),
                    style: Style {
                        color: MARK,
                        ..Style::default()
                    },
                });
                self.fresh = true;
            }
            Tag::CodeBlock(kind) => {
                self.flush();
                self.gap();
                if let CodeBlockKind::Fenced(language) = kind
                    && !language.is_empty()
                {
                    let cells = self.make(
                        &language,
                        Style {
                            dim: true,
                            ..Style::default()
                        },
                        self.at,
                    );
                    self.emit(Kind::Line, cells);
                }
                self.styles.push(Style {
                    color: CODE,
                    ..Style::default()
                });
            }
            Tag::List(first) => {
                self.flush();
                if self.lists.is_empty() {
                    self.gap();
                }
                self.lists.push(first);
            }
            Tag::Item => {
                self.flush();
                let mark = match self.lists.last_mut() {
                    Some(Some(n)) => {
                        let mark = format!("{n}. ");
                        *n += 1;
                        mark
                    }
                    _ => "• ".into(),
                };
                self.prefixes.push(Prefix {
                    rest: " ".repeat(mark.width()),
                    first: Some(mark),
                    style: Style {
                        color: MARK,
                        ..Style::default()
                    },
                });
                self.fresh = true;
            }
            Tag::Table(align) => {
                self.flush();
                self.gap();
                self.table = Some(Table {
                    align,
                    rows: Vec::new(),
                });
            }
            Tag::TableHead | Tag::TableRow => {
                if let Some(table) = &mut self.table {
                    table.rows.push(Vec::new());
                }
            }
            Tag::Emphasis => self.styles.push(Style {
                italic: true,
                ..style
            }),
            Tag::Strong => self.styles.push(Style {
                bold: true,
                ..style
            }),
            Tag::Strikethrough => self.styles.push(Style {
                strike: true,
                ..style
            }),
            Tag::Link { dest_url, .. } => {
                self.page
                    .links
                    .push(dest_url.chars().filter(|c| !c.is_control()).collect());
                let link = self.page.links.len() as u32;
                self.styles.push(Style {
                    underline: true,
                    link,
                    ..style
                });
            }
            Tag::Image { dest_url, .. } => {
                self.picture = Some((dest_url.to_string(), self.inline.len()));
                self.styles.push(Style {
                    dim: true,
                    italic: true,
                    ..style
                });
            }
            _ => {}
        }
    }

    fn end(&mut self, tag: TagEnd) {
        match tag {
            TagEnd::Paragraph => self.flush(),
            TagEnd::Heading(level) => {
                self.heading(level);
                self.styles.pop();
            }
            TagEnd::BlockQuote(_) => {
                self.flush();
                self.prefixes.pop();
                self.fresh = false;
            }
            TagEnd::CodeBlock => {
                self.code();
                self.styles.pop();
            }
            TagEnd::List(_) => {
                self.lists.pop();
            }
            TagEnd::Item => {
                self.flush();
                // An empty item still shows its mark.
                if self.prefixes.last().is_some_and(|p| p.first.is_some()) {
                    self.emit(Kind::Line, Vec::new());
                }
                self.prefixes.pop();
                self.fresh = false;
            }
            TagEnd::TableCell => {
                let cell = std::mem::take(&mut self.inline);
                if let Some(row) = self.table.as_mut().and_then(|t| t.rows.last_mut()) {
                    row.push(cell);
                }
            }
            TagEnd::Table => self.table(),
            TagEnd::Emphasis | TagEnd::Strong | TagEnd::Strikethrough | TagEnd::Link => {
                self.styles.pop();
            }
            TagEnd::Image => {
                self.styles.pop();
                self.picture();
            }
            _ => {}
        }
    }

    fn style(&self) -> Style {
        self.styles.last().copied().unwrap_or_default()
    }

    fn write(&mut self, text: &str, style: Style, source: usize) {
        let cells = self.make(text, style, source);
        self.inline.extend(cells);
    }

    /// The cells of `text`. A newline stays, with no width, for the caller
    /// to break at. Any other control character would reach the terminal as
    /// a command, so it is shown as a mark.
    fn make(&mut self, text: &str, style: Style, source: usize) -> Vec<Cell> {
        let mut cells = Vec::with_capacity(text.len());
        for (at, cluster) in text.grapheme_indices(true) {
            let source = source + at;
            match cluster {
                "\n" | "\r\n" => cells.push(self.page.cell("\n", 0, style, source)),
                "\t" => {
                    for _ in 0..4 {
                        cells.push(self.page.cell(" ", 1, style, source));
                    }
                }
                c if c.contains(char::is_control) => {
                    cells.push(self.page.cell("\u{fffd}", 1, style, source));
                }
                c if c.width() == 0 => {}
                c => cells.push(self.page.cell(c, c.width().min(2) as u8, style, source)),
            }
        }
        cells
    }

    /// The columns left for text inside the open containers.
    fn width(&self) -> usize {
        let used: usize = self.prefixes.iter().map(|p| p.rest.width()).sum();
        self.room.cols.min(PROSE_MAX).saturating_sub(used).max(8)
    }

    /// A blank row between two blocks. It belongs to the end of the block
    /// before, so that the next block's place in the file is its own row.
    fn gap(&mut self) {
        if !std::mem::take(&mut self.fresh) && !self.page.rows.is_empty() {
            let next = self.at;
            self.at = next.saturating_sub(1);
            self.emit(Kind::Line, Vec::new());
            self.at = next;
        }
    }

    fn emit(&mut self, kind: Kind, cells: Vec<Cell>) {
        let source = cells.first().map_or(self.at, |c| c.source as usize);
        let mut row = Vec::with_capacity(cells.len() + 4);
        for i in 0..self.prefixes.len() {
            let prefix = &mut self.prefixes[i];
            let text = prefix.first.take().unwrap_or_else(|| prefix.rest.clone());
            let style = prefix.style;
            row.extend(self.make(&text, style, source));
        }
        row.extend(cells);
        self.page.push(kind, row, source);
    }

    /// Ends the paragraph being read.
    fn flush(&mut self) {
        if self.table.is_some() || self.inline.is_empty() {
            return;
        }
        let cells = std::mem::take(&mut self.inline);
        for line in self.wrap(&cells, self.width()) {
            self.emit(Kind::Line, line);
        }
        self.fresh = false;
    }

    fn wrap(&self, cells: &[Cell], width: usize) -> Vec<Vec<Cell>> {
        let mut lines = Vec::new();
        for part in cells.split(|c| self.page.str(c) == "\n") {
            let mut rest = part;
            loop {
                let mut used = 0;
                let fits = rest
                    .iter()
                    .take_while(|c| {
                        used += usize::from(c.width);
                        used <= width
                    })
                    .count();
                if fits == rest.len() {
                    lines.push(rest.to_vec());
                    break;
                }
                let space = |c: &Cell| self.page.str(c) == " ";
                // Break at the last blank that leaves the line within the
                // width, or in the middle of a word longer than the line.
                let cut = rest[..=fits]
                    .iter()
                    .rposition(space)
                    .filter(|&n| n > 0)
                    .unwrap_or(fits.max(1));
                lines.push(rest[..cut].to_vec());
                let blanks = rest[cut..].iter().take_while(|c| space(c)).count();
                rest = &rest[cut + blanks..];
            }
        }
        lines
    }

    fn heading(&mut self, level: HeadingLevel) {
        let cells = std::mem::take(&mut self.inline);
        let kind = match level {
            HeadingLevel::H1 | HeadingLevel::H2 if self.room.tall => Kind::Tall { top: true },
            HeadingLevel::H3 if self.room.wide => Kind::Wide,
            _ => Kind::Line,
        };
        // A double-size line stretches its prefix too, so a heading inside
        // a list or a quotation stays small.
        let kind = if self.prefixes.is_empty() {
            kind
        } else {
            Kind::Line
        };
        let width = if kind == Kind::Line {
            self.width()
        } else {
            self.width().min(self.room.cols / 2)
        };
        self.page.headings.push(self.page.rows.len());
        for line in self.wrap(&cells, width) {
            self.emit(kind, line);
            if kind == (Kind::Tall { top: true }) {
                self.page.push_bottom();
            }
        }
        self.fresh = false;
    }

    fn code(&mut self) {
        let mut cells = std::mem::take(&mut self.inline);
        if cells.last().is_some_and(|c| self.page.str(c) == "\n") {
            cells.pop();
        }
        let width = self.width() - 2;
        self.prefixes.push(Prefix {
            first: None,
            rest: "▏ ".into(),
            style: Style {
                dim: true,
                ..Style::default()
            },
        });
        let lines: Vec<Vec<Cell>> = cells
            .split(|c| self.page.str(c) == "\n")
            .map(<[Cell]>::to_vec)
            .collect();
        for line in lines {
            // Code breaks anywhere, and keeps every blank.
            let (mut row, mut used) = (Vec::new(), 0);
            for cell in line {
                if used + usize::from(cell.width) > width {
                    self.emit(Kind::Line, std::mem::take(&mut row));
                    used = 0;
                }
                used += usize::from(cell.width);
                row.push(cell);
            }
            self.emit(Kind::Line, row);
        }
        self.prefixes.pop();
        self.fresh = false;
    }

    fn picture(&mut self) {
        let Some((path, text)) = self.picture.take() else {
            return;
        };
        let path = self.folder.join(path);
        let size = (self.room.pictures && self.table.is_none())
            .then(|| png_size(&path))
            .flatten();
        let Some((width, height)) = size else {
            if self.inline.len() == text {
                self.write(
                    "[picture]",
                    Style {
                        dim: true,
                        ..self.style()
                    },
                    self.at,
                );
            }
            return;
        };
        self.inline.truncate(text);
        self.flush();
        let (cell_w, cell_h) = self.room.cell;
        let most_rows = (self.room.rows * 3 / 4).max(1) as f64;
        let natural = (f64::from(width) / f64::from(cell_w))
            .ceil()
            .min(self.width() as f64);
        let shape = f64::from(height) * f64::from(cell_w) / (f64::from(width) * f64::from(cell_h));
        let (cols, rows) = match natural * shape {
            tall if tall > most_rows => (most_rows / shape, most_rows),
            fits => (natural, fits),
        };
        let (cols, rows) = (cols.round().max(1.0) as u16, rows.ceil().max(1.0) as u16);
        let picture = self.page.pictures.len();
        self.page.pictures.push(Picture {
            path,
            width,
            height,
            cols,
            rows,
        });
        for row in 0..rows {
            self.emit(Kind::Picture { picture, row }, Vec::new());
        }
        self.fresh = false;
    }

    fn table(&mut self) {
        let Some(table) = self.table.take() else {
            return;
        };
        let columns = table.rows.iter().map(Vec::len).max().unwrap_or(0);
        if columns == 0 {
            return;
        }
        let measure = |cells: &[Cell]| cells.iter().map(|c| usize::from(c.width)).sum::<usize>();
        let mut widths: Vec<usize> = (0..columns)
            .map(|i| {
                table
                    .rows
                    .iter()
                    .filter_map(|r| r.get(i))
                    .map(|c| measure(c))
                    .max()
                    .unwrap_or(0)
                    .max(1)
            })
            .collect();
        let room = self.width().saturating_sub(3 * (columns - 1));
        while widths.iter().sum::<usize>() > room {
            match widths.iter_mut().max() {
                Some(w) if *w > COLUMN_MIN => *w -= 1,
                _ => break,
            }
        }
        let dim = Style {
            dim: true,
            ..Style::default()
        };
        for (number, row) in table.rows.iter().enumerate() {
            let cells: Vec<Vec<Vec<Cell>>> = (0..columns)
                .map(|i| self.wrap(row.get(i).map_or(&[], Vec::as_slice), widths[i]))
                .collect();
            for line in 0..cells.iter().map(Vec::len).max().unwrap_or(1) {
                let mut out = Vec::new();
                for (i, cell) in cells.iter().enumerate() {
                    if i > 0 {
                        out.extend(self.make(" │ ", dim, self.at));
                    }
                    let text = cell.get(line).map_or(&[][..], Vec::as_slice);
                    let free = widths[i].saturating_sub(measure(text));
                    let before = match table.align.get(i) {
                        Some(Alignment::Right) => free,
                        Some(Alignment::Center) => free / 2,
                        _ => 0,
                    };
                    out.extend(self.make(&" ".repeat(before), Style::default(), self.at));
                    out.extend(text.iter().map(|&(mut c)| {
                        c.style.bold |= number == 0;
                        c
                    }));
                    if i + 1 < columns {
                        out.extend(self.make(
                            &" ".repeat(free - before),
                            Style::default(),
                            self.at,
                        ));
                    }
                }
                self.emit(Kind::Line, out);
            }
            if number == 0 {
                let rule: Vec<String> = widths.iter().map(|&w| "─".repeat(w)).collect();
                let cells = self.make(&rule.join("─┼─"), dim, self.at);
                self.emit(Kind::Line, cells);
            }
        }
        self.fresh = false;
    }
}

/// The width and height in a PNG file's header, or `None` for anything
/// else, a device or a pipe among them.
fn png_size(path: &Path) -> Option<(u32, u32)> {
    if !std::fs::metadata(path).ok()?.is_file() {
        return None;
    }
    let mut head = [0; 24];
    std::fs::File::open(path).ok()?.read_exact(&mut head).ok()?;
    let number = |at: usize| Some(u32::from_be_bytes(head.get(at..at + 4)?.try_into().ok()?));
    let (width, height) = (number(16)?, number(20)?);
    (head.starts_with(b"\x89PNG\r\n\x1a\n") && width > 0 && height > 0).then_some((width, height))
}
