//! A document laid out as screen rows.
//!
//! Every row stands on its own: a heading twice as tall is two rows, its top
//! half and its bottom half, and a picture is one row for each row of cells
//! it covers. A screen is then any run of rows, so a heading or a picture
//! can leave the screen one row at a time.
//!
//! Every cell knows the byte of the file it came from. Editing needs that,
//! and the reader uses it to keep its place when the screen changes size.

use std::ops::Range;

/// How a cell looks. Colors are the terminal's own sixteen, so they follow
/// the person's color scheme.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Style {
    pub bold: bool,
    pub dim: bool,
    pub italic: bool,
    pub underline: bool,
    pub strike: bool,
    /// An SGR foreground: 30 to 37, 90 to 97, or 0 for the default.
    pub color: u8,
    /// One more than the link's place in [`Page::links`], or 0.
    pub link: u32,
}

/// One grapheme cluster on a row.
#[derive(Clone, Copy, Debug)]
pub struct Cell {
    text: u32,
    len: u16,
    pub width: u8,
    pub style: Style,
    /// A blank that justifying leaves alone, as in code.
    pub fixed: bool,
    /// The byte of the file this came from.
    pub source: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Line,
    /// A heading line twice as wide.
    Wide,
    /// The top or the bottom half of a heading twice as wide and as tall.
    Tall {
        top: bool,
    },
    /// Row `row` of the picture `picture`.
    Picture {
        picture: usize,
        row: u16,
    },
}

#[derive(Clone, Copy, Debug)]
pub struct Row {
    pub kind: Kind,
    /// The columns of the screen left empty before the row.
    pub left: usize,
    start: u32,
    end: u32,
    /// The byte of the file where the row begins.
    pub source: u32,
}

/// A picture and the box of cells it fills.
#[derive(Clone, Debug)]
pub struct Picture {
    pub path: std::path::PathBuf,
    pub width: u32,
    pub height: u32,
    pub cols: u16,
    pub rows: u16,
}

#[derive(Debug, Default)]
pub struct Page {
    text: String,
    cells: Vec<Cell>,
    pub rows: Vec<Row>,
    pub links: Vec<String>,
    pub pictures: Vec<Picture>,
    /// Where each line of the file begins.
    lines: Vec<u32>,
    /// The rows that begin a heading.
    pub headings: Vec<usize>,
}

impl Page {
    pub fn new(source: &str) -> Page {
        let ends = source
            .bytes()
            .enumerate()
            .filter(|&(i, b)| b == b'\n' && i + 1 < source.len());
        Page {
            lines: std::iter::once(0)
                .chain(ends.map(|(i, _)| i as u32 + 1))
                .collect(),
            ..Page::default()
        }
    }

    /// How many lines the file has.
    pub fn line_count(&self) -> usize {
        self.lines.len()
    }

    /// The file's line, from 1, that the byte `source` is on.
    pub fn line_of(&self, source: u32) -> usize {
        self.lines.partition_point(|&start| start <= source).max(1)
    }

    /// The first row at or after the file's line `line`.
    pub fn row_of_line(&self, line: usize) -> usize {
        let start = self
            .lines
            .get(line.saturating_sub(1))
            .copied()
            .unwrap_or(u32::MAX);
        let row = self.rows.partition_point(|r| r.source < start);
        row.min(self.rows.len().saturating_sub(1))
    }

    /// The row that holds the byte `source`, or the first of them.
    pub fn row_of(&self, source: u32) -> usize {
        let after = self.rows.partition_point(|r| r.source <= source);
        let Some(row) = after.checked_sub(1).and_then(|n| self.rows.get(n)) else {
            return 0;
        };
        self.rows.partition_point(|r| r.source < row.source)
    }

    pub fn cells(&self, row: &Row) -> &[Cell] {
        &self.cells[row.start as usize..row.end as usize]
    }

    pub fn str(&self, cell: &Cell) -> &str {
        &self.text[cell.text as usize..cell.text as usize + usize::from(cell.len)]
    }

    pub fn text(&self, row: &Row) -> String {
        self.cells(row).iter().map(|c| self.str(c)).collect()
    }

    /// Makes the cell for one grapheme cluster.
    pub fn cell(&mut self, cluster: &str, width: u8, style: Style, source: usize) -> Cell {
        let text = self.text.len() as u32;
        self.text.push_str(cluster);
        Cell {
            text,
            len: cluster.len() as u16,
            width,
            style,
            fixed: false,
            source: source as u32,
        }
    }

    /// Makes a blank that only the layout put there, so it has no text for
    /// a search to trip over.
    pub fn pad(style: Style, source: u32) -> Cell {
        Cell {
            text: 0,
            len: 0,
            width: 1,
            style,
            fixed: true,
            source,
        }
    }

    pub fn push(
        &mut self,
        kind: Kind,
        left: usize,
        cells: impl IntoIterator<Item = Cell>,
        source: usize,
    ) {
        // The rows follow the file, so a place in it is found by halving.
        let source = self.rows.last().map_or(0, |r| r.source).max(source as u32);
        let start = self.cells.len() as u32;
        self.cells.extend(cells);
        self.rows.push(Row {
            kind,
            left,
            start,
            end: self.cells.len() as u32,
            source,
        });
    }

    /// Adds the bottom half of the tall row just added, with the same cells.
    pub fn push_bottom(&mut self) {
        if let Some(&top) = self.rows.last() {
            self.rows.push(Row {
                kind: Kind::Tall { top: false },
                ..top
            });
        }
    }

    /// The cells of `row` that match `needle`, already in lower case.
    pub fn find(&self, row: &Row, needle: &str) -> Vec<Range<usize>> {
        let cells = self.cells(row);
        let mut lower = String::new();
        let mut starts = Vec::with_capacity(cells.len());
        for cell in cells {
            starts.push(lower.len());
            lower.extend(self.str(cell).chars().flat_map(char::to_lowercase));
        }
        lower
            .match_indices(needle)
            .filter(|(_, m)| !m.is_empty())
            .map(|(at, m)| {
                let first = starts.partition_point(|&s| s <= at) - 1;
                first..starts.partition_point(|&s| s < at + m.len())
            })
            .collect()
    }
}
