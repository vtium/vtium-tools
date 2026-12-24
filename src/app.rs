//! The reader: what it shows, what each key does, and the bytes it draws.

use crate::keys::Key;
use crate::layout::{Room, layout};
use crate::page::{Kind, Page, Style};
use crate::profile::Profiles;
use crate::terminal::{Abilities, Headings, clean};
use crate::theme::Theme;
use base64::Engine;
use std::fmt::Write as _;
use std::io::Read;
use std::path::{Path, PathBuf};
use unicode_width::{UnicodeWidthChar, UnicodeWidthStr};

/// The largest picture file the reader sends to the terminal.
const PICTURE_MAX: u64 = 32 << 20;
/// kitty graphics takes a picture in parts of at most this many bytes.
const PART: usize = 4096;

const HELP: &str = include_str!("help.md");

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Size {
    pub cols: usize,
    pub rows: usize,
    /// A cell's size in pixels.
    pub cell: (u32, u32),
}

/// How the person likes pages to look.
#[derive(Default)]
pub struct Look {
    pub profiles: Profiles,
    pub theme: Theme,
}

struct Document {
    source: String,
    folder: PathBuf,
    page: Page,
    top: usize,
    /// The byte of the file that the reader is at, and the row that the
    /// last layout put it on. While `top` is still that row, a new layout
    /// starts from the same byte, so changing the look back and forth
    /// never moves the page.
    place: u32,
    laid: usize,
    /// For each picture, whether the terminal has it yet.
    sent: Vec<bool>,
}

pub struct App {
    document: Document,
    /// The document, while the help is on the screen.
    under: Option<Document>,
    name: String,
    size: Size,
    abilities: Abilities,
    look: Look,
    bar: bool,
    /// The line being typed after `:` or `/`.
    prompt: Option<(char, String)>,
    needle: String,
    message: String,
    /// A `g`, waiting for the second.
    g: bool,
    /// The first of the numbers the terminal knows the pictures by.
    ids: u32,
    /// The pictures on the screen now.
    placed: Vec<u32>,
}

impl App {
    pub fn new(
        name: String,
        source: String,
        folder: &Path,
        size: Size,
        abilities: Abilities,
        look: Look,
    ) -> App {
        let mut app = App {
            document: Document {
                source,
                folder: folder.into(),
                page: Page::default(),
                top: 0,
                place: 0,
                laid: 0,
                sent: Vec::new(),
            },
            under: None,
            name: clean(&name),
            size,
            abilities,
            look,
            bar: true,
            prompt: None,
            needle: String::new(),
            message: String::new(),
            g: false,
            ids: (std::process::id() << 12) | 1,
            placed: Vec::new(),
        };
        app.lay_out();
        app
    }

    /// Shows `message` on the last row until the next key.
    pub fn say(&mut self, message: &str) {
        self.message = clean(message);
    }

    /// Lays the document out again for the screen, and keeps the reader's
    /// place in it.
    fn lay_out(&mut self) {
        let room = Room {
            cols: self.size.cols,
            rows: self.size.rows,
            cell: self.size.cell,
            tall: self.abilities.headings != Headings::Bold,
            wide: self.abilities.headings == Headings::Dec,
            pictures: self.abilities.pictures,
        };
        let document = &mut self.document;
        if document.top != document.laid
            && let Some(row) = document.page.rows.get(document.top)
        {
            document.place = row.source;
        }
        document.page = layout(
            &document.source,
            &document.folder,
            room,
            self.look.profiles.current(),
            self.look.theme,
        );
        document.sent = vec![false; document.page.pictures.len()];
        document.top = document.page.row_of(document.place);
        self.clamp();
        self.document.laid = self.document.top;
    }

    pub fn resize(&mut self, size: Size) {
        if size != self.size {
            self.size = size;
            self.lay_out();
        }
    }

    /// The rows left for the document.
    fn height(&self) -> usize {
        self.size
            .rows
            .saturating_sub(usize::from(self.bar || self.prompt.is_some()))
            .max(1)
    }

    fn clamp(&mut self) {
        let last = self.document.page.rows.len().saturating_sub(self.height());
        self.document.top = self.document.top.min(last);
    }

    fn scroll(&mut self, rows: isize) {
        self.document.top = self.document.top.saturating_add_signed(rows);
        self.clamp();
    }

    /// Does what `key` asks. Returns `true` when the reader should end.
    pub fn key(&mut self, key: Key) -> bool {
        self.message.clear();
        if self.prompt.is_some() {
            return self.typed(key);
        }
        let g = std::mem::take(&mut self.g);
        let page = self.height() as isize;
        match key {
            Key::Char('j') | Key::Down | Key::Enter | Key::Ctrl('e' | 'n') => self.scroll(1),
            Key::Char('k') | Key::Up | Key::Ctrl('y' | 'p') => self.scroll(-1),
            Key::Char('d') | Key::Ctrl('d') => self.scroll(page / 2),
            Key::Char('u') | Key::Ctrl('u') => self.scroll(-page / 2),
            Key::Char(' ' | 'f') | Key::Ctrl('f') | Key::PageDown => self.scroll(page),
            Key::Char('b') | Key::Ctrl('b') | Key::PageUp => self.scroll(-page),
            Key::Char('g') if g => self.document.top = 0,
            Key::Char('g') => self.g = true,
            Key::Home => self.document.top = 0,
            Key::Char('G') | Key::End => self.scroll(isize::MAX),
            Key::Char(']') => self.heading(true),
            Key::Char('[') => self.heading(false),
            Key::Char('n') => self.find(true, false),
            Key::Char('N') => self.find(false, false),
            Key::Char(c @ (':' | '/')) => self.prompt = Some((c, String::new())),
            Key::Char('?') if self.under.is_none() => self.help(),
            Key::Char('e') => self.message = "Editing isn't built yet".into(),
            Key::Ctrl('c') => return true,
            Key::Char('q' | '?') | Key::Esc if self.under.is_some() => self.leave_help(),
            Key::Char('q') => return true,
            _ => {}
        }
        false
    }

    fn typed(&mut self, key: Key) -> bool {
        let Some((kind, text)) = &mut self.prompt else {
            return false;
        };
        match key {
            Key::Char(c) => text.push(c),
            Key::Backspace => {
                if text.pop().is_none() {
                    self.prompt = None;
                }
            }
            Key::Enter => {
                let (kind, text) = (*kind, std::mem::take(text));
                self.prompt = None;
                if kind == ':' {
                    return self.command(text.trim());
                }
                if !text.is_empty() {
                    self.needle = text.to_lowercase();
                }
                self.find(true, true);
            }
            Key::Esc | Key::Ctrl('c') => self.prompt = None,
            _ => {}
        }
        self.clamp();
        false
    }

    fn command(&mut self, command: &str) -> bool {
        match command {
            "" => {}
            "q" | "q!" | "quit" => return true,
            "help" | "h" if self.under.is_none() => self.help(),
            "bar" => self.bar = !self.bar,
            "set bar" => self.bar = true,
            "set nobar" => self.bar = false,
            "noh" | "nohlsearch" => self.needle.clear(),
            _ if command.split(' ').next() == Some("profile") => self.profile(command[7..].trim()),
            _ => match command.parse() {
                Ok(line) => self.document.top = self.document.page.row_of_line(line),
                Err(_) => {
                    let shown: String = command.chars().take(30).collect();
                    self.message = format!("No command is called {shown}. Press ? for help");
                }
            },
        }
        self.clamp();
        false
    }

    /// Changes how the page looks. The file has no say in it, and stays as
    /// it is.
    fn profile(&mut self, name: &str) {
        let profiles = &mut self.look.profiles;
        if name.is_empty() {
            let now = &profiles.current().name;
            let text = format!("{now} is on, out of {}", profiles.names());
            self.say(&text);
        } else if profiles.choose(name) {
            self.lay_out();
        } else {
            let shown: String = name.chars().take(30).collect();
            let text = format!(
                "No profile is called {shown}. There are {}",
                profiles.names()
            );
            self.say(&text);
        }
    }

    fn help(&mut self) {
        let document = Document {
            source: HELP.into(),
            folder: PathBuf::new(),
            page: Page::default(),
            top: 0,
            place: 0,
            laid: 0,
            sent: Vec::new(),
        };
        self.under = Some(std::mem::replace(&mut self.document, document));
        self.lay_out();
    }

    fn leave_help(&mut self) {
        if let Some(document) = self.under.take() {
            self.document = document;
            // The screen may have changed size meanwhile.
            self.lay_out();
        }
    }

    fn heading(&mut self, forward: bool) {
        let (top, headings) = (self.document.top, &self.document.page.headings);
        let next = if forward {
            headings.iter().find(|&&row| row > top)
        } else {
            headings.iter().rfind(|&&row| row < top)
        };
        if let Some(&row) = next {
            self.document.top = row;
            self.clamp();
        }
    }

    /// Goes to the next row that holds the search's text, or to the one
    /// before, and round the end of the document. With `here` the row at
    /// the top counts too.
    fn find(&mut self, forward: bool, here: bool) {
        if self.needle.is_empty() {
            return;
        }
        let Document { page, top, .. } = &self.document;
        let (top, count) = (*top, page.rows.len());
        let found = (usize::from(!here)..=count)
            .filter(|_| count > 0)
            .map(|n| {
                if forward {
                    (top + n) % count
                } else {
                    (top + count - n) % count
                }
            })
            .find(|&row| {
                let row = &page.rows[row];
                row.kind != (Kind::Tall { top: false }) && !page.find(row, &self.needle).is_empty()
            });
        match found {
            Some(row) => self.document.top = row,
            None => self.message = "Not found".into(),
        }
        self.clamp();
    }

    /// The bytes that draw the whole screen. The terminal shows them all at
    /// once, so a scroll never shows half a change.
    pub fn frame(&mut self) -> Vec<u8> {
        let height = self.height();
        let mut out = String::from("\x1b[?2026h\x1b[?25l\x1b[0m");
        let Document { page, top, .. } = &self.document;
        let rows = &page.rows[*top..page.rows.len().min(top + height)];
        // Every row is empty and at its own size before any text goes in,
        // because kitty's large text reaches into the row below.
        for y in 0..self.size.rows {
            let size = match rows.get(y).map(|r| r.kind) {
                _ if self.abilities.headings != Headings::Dec => "",
                Some(Kind::Tall { top: true }) => "\x1b#3",
                Some(Kind::Tall { top: false }) => "\x1b#4",
                Some(Kind::Wide) => "\x1b#6",
                _ => "\x1b#5",
            };
            let _ = write!(out, "\x1b[{};1H{size}\x1b[2K", y + 1);
        }
        for (y, row) in rows.iter().enumerate() {
            let kitty = self.abilities.headings == Headings::Kitty;
            let whole = match row.kind {
                Kind::Tall { top: true } if kitty => y + 1 < rows.len(),
                // The row above drew this half already.
                Kind::Tall { top: false } if kitty && y > 0 => continue,
                _ => false,
            };
            // A double-size line counts its columns in double cells.
            let double = matches!(row.kind, Kind::Tall { .. } | Kind::Wide)
                && self.abilities.headings == Headings::Dec;
            let left = if double { row.left / 2 } else { row.left };
            let _ = write!(out, "\x1b[{};{}H", y + 1, left + 1);
            self.row(&mut out, row, whole);
        }
        let mut out = out.into_bytes();
        self.pictures(&mut out, height);
        self.last_row(&mut out);
        out.extend_from_slice(b"\x1b[?2026l");
        out
    }

    /// Draws one row's text at the cursor, with what the search found in
    /// reverse. With `large` it goes through kitty's text sizing.
    fn row(&self, out: &mut String, row: &crate::page::Row, large: bool) {
        let page = &self.document.page;
        let found = page.find(row, &self.needle);
        let mut now = (Style::default(), false);
        let mut run = String::new();
        let flush = |out: &mut String, run: &mut String| {
            if large && !run.is_empty() {
                let _ = write!(out, "\x1b]66;s=2;{run}\x1b\\");
            } else {
                out.push_str(run);
            }
            run.clear();
        };
        for (i, cell) in page.cells(row).iter().enumerate() {
            let next = (cell.style, found.iter().any(|r| r.contains(&i)));
            if next != now {
                flush(out, &mut run);
                if next.0.link != now.0.link {
                    let link = (next.0.link as usize)
                        .checked_sub(1)
                        .and_then(|n| page.links.get(n));
                    let _ = write!(out, "\x1b]8;;{}\x1b\\", link.map_or("", String::as_str));
                }
                sgr(out, next.0, next.1);
                now = next;
            }
            match page.str(cell) {
                "" => run.push(' '),
                text => run.push_str(text),
            }
        }
        flush(out, &mut run);
        if now.0.link != 0 {
            out.push_str("\x1b]8;;\x1b\\");
        }
        out.push_str("\x1b[0m");
    }

    /// Places the part of each picture that the screen shows, and takes off
    /// the pictures that have left it.
    fn pictures(&mut self, out: &mut Vec<u8>, height: usize) {
        let base = self.ids + if self.under.is_some() { 1 << 11 } else { 0 };
        let mut placed = Vec::new();
        let Document {
            page, top, sent, ..
        } = &mut self.document;
        let mut y = 0;
        while let Some(row) = page.rows.get(*top + y).filter(|_| y < height) {
            let Kind::Picture {
                picture,
                row: first,
            } = row.kind
            else {
                y += 1;
                continue;
            };
            let shape = &page.pictures[picture];
            let rows = usize::from(shape.rows - first).min(height - y);
            let id = base + picture as u32;
            if !std::mem::replace(&mut sent[picture], true) {
                send(out, id, &shape.path);
            }
            let line = |row: usize| shape.height as usize * row / usize::from(shape.rows);
            let (from, to) = (line(usize::from(first)), line(usize::from(first) + rows));
            let used: usize = page.cells(row).iter().map(|c| usize::from(c.width)).sum();
            let left = row.left + used;
            out.extend_from_slice(
                format!(
                    "\x1b[{};{}H\x1b_Ga=p,q=2,C=1,i={id},p=1,c={},r={rows},x=0,y={from},w={},h={}\x1b\\",
                    y + 1,
                    left + 1,
                    shape.cols,
                    shape.width,
                    (to - from).max(1),
                )
                .as_bytes(),
            );
            placed.push(id);
            y += rows;
        }
        for id in self.placed.iter().filter(|id| !placed.contains(id)) {
            out.extend_from_slice(format!("\x1b_Ga=d,d=i,q=2,i={id},p=1\x1b\\").as_bytes());
        }
        self.placed = placed;
    }

    fn last_row(&self, out: &mut Vec<u8>) {
        let (cols, y) = (self.size.cols, self.size.rows);
        let text = if let Some((kind, text)) = &self.prompt {
            // The end of a long line, where the person is typing.
            let mut room = cols.saturating_sub(2);
            let tail = text.char_indices().rev().find(|(_, c)| {
                let width = c.width().unwrap_or(0);
                let full = width > room;
                room = room.saturating_sub(width);
                full
            });
            let shown = tail.map_or(&text[..], |(at, c)| &text[at + c.len_utf8()..]);
            format!("\x1b[{y};1H{kind}{shown}\x1b[?25h")
        } else if self.bar {
            format!("\x1b[{y};1H\x1b[7m{}\x1b[0m", self.bar_text())
        } else if !self.message.is_empty() {
            format!("\x1b[{y};1H\x1b[7m{}\x1b[0m", cut(&self.message, cols))
        } else {
            return;
        };
        out.extend_from_slice(text.as_bytes());
    }

    fn bar_text(&self) -> String {
        let cols = self.size.cols;
        let Document { page, top, .. } = &self.document;
        let shown = &page.rows[*top..page.rows.len().min(top + self.height())];
        let line = |row: Option<&crate::page::Row>| row.map_or(1, |r| page.line_of(r.source));
        let place = format!(
            "Lines {} to {} of {}",
            line(shown.first()),
            line(shown.last()),
            page.line_count()
        );
        let name = if self.under.is_some() {
            "Help"
        } else {
            &self.name
        };
        let keys = if self.under.is_some() {
            "q Close"
        } else {
            "? Help   / Search   : Command   q Quit"
        };
        let left = if self.message.is_empty() {
            format!(" {}   {place}", cut(name, 40))
        } else {
            format!(" {}", self.message)
        };
        let free = cols.saturating_sub(left.width() + keys.width() + 1);
        if free < 2 {
            let left = cut(&left, cols);
            return format!("{left}{}", " ".repeat(cols.saturating_sub(left.width())));
        }
        format!("{left}{}{keys} ", " ".repeat(free))
    }

    /// The bytes that take the reader's pictures out of the terminal.
    pub fn forget(&self) -> Vec<u8> {
        let count = self.under.as_ref().unwrap_or(&self.document).sent.len() as u32;
        (0..count)
            .flat_map(|n| format!("\x1b_Ga=d,d=I,q=2,i={}\x1b\\", self.ids + n).into_bytes())
            .collect()
    }
}

fn cut(text: &str, cols: usize) -> String {
    if text.width() <= cols {
        return text.into();
    }
    let mut used = 1;
    let kept = text.chars().take_while(|c| {
        used += c.width().unwrap_or(0);
        used <= cols
    });
    kept.chain(['…']).collect()
}

fn sgr(out: &mut String, style: Style, reverse: bool) {
    out.push_str("\x1b[0");
    let set = [
        (style.bold, ";1"),
        (style.dim, ";2"),
        (style.italic, ";3"),
        (style.underline, ";4"),
        (reverse, ";7"),
        (style.strike, ";9"),
    ];
    set.iter()
        .filter(|(on, _)| *on)
        .for_each(|(_, code)| out.push_str(code));
    if style.color != 0 {
        let _ = write!(out, ";{}", style.color);
    }
    out.push('m');
}

/// Sends a PNG file to the terminal, to be placed later. A file that has
/// gone or grown past the bound since the layout leaves its box empty.
fn send(out: &mut Vec<u8>, id: u32, path: &Path) {
    let mut bytes = Vec::new();
    let read =
        std::fs::File::open(path).and_then(|f| f.take(PICTURE_MAX + 1).read_to_end(&mut bytes));
    if read.is_err() || bytes.len() as u64 > PICTURE_MAX {
        return;
    }
    let data = base64::engine::general_purpose::STANDARD.encode(bytes);
    let mut parts = data.as_bytes().chunks(PART).peekable();
    let mut keys = format!("a=t,f=100,t=d,q=2,i={id},");
    while let Some(part) = parts.next() {
        let more = u8::from(parts.peek().is_some());
        out.extend_from_slice(format!("\x1b_G{keys}m={more};").as_bytes());
        out.extend_from_slice(part);
        out.extend_from_slice(b"\x1b\\");
        keys = "q=2,".into();
    }
}
