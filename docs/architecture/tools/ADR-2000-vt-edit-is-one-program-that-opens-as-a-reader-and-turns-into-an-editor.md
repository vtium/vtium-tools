---
contract: adr/v1
kind: decision
verb: add
capability: edit
basis:
  - operator: aaronsb
    level: directed
    said: "I'd stick with a vim-like controls on the bottom, but take some liberty where we provide a minimal user interface status bar or something (line x of y, basic controls help, togglable off and on with the : vim-like prompt)"
    via: "in conversation with the drafting session, 2026-12-24"
  - operator: aaronsb
    level: directed
    said: "I kinda sorta really like the idea of a basic editor that would offer a persistent ui 'drawer' or CUA model that could be a text editor, allowing the user to use the mouse in terminal, and apply formatting etc."
    via: "in conversation with the drafting session, 2026-12-24"
  - operator: aaronsb
    level: directed
    said: "this is where having a mode that just acts like a typical vim editor, allowing scrolling line by line (or hopefully, vtium's smooth scrolling pixel by pixel) shines"
    via: "in conversation with the drafting session, 2026-12-24"
  - evidence: "Seen on a vtium 0.1.0-alpha.18 console on 2026-12-24, through a KVM on the display cable: DEC double-height lines draw an outline font at its true size, and each half draws alone. The same heading through kitty's text sizing shows enlarged pixels."
  - evidence: "vtium's ADR-1308 D5: a scroll region that cuts a run of kitty's sized text erases the whole run."
  - evidence: "glow 3.1.0, run on 2026-12-24: it draws pictures when it prints a page, and only their captions in its pager."
  - standard: "DEC VT100 User Guide, DECDHL and DECDWL: a double-height line is two lines, one for each half of the characters."
  - standard: "kitty's text sizing protocol and graphics protocol, sw.kovidgoyal.net/kitty"
agent:
  name: Claude
  model: claude-opus-5-6
considered:
  - operator: aaronsb
    said: "I agree with your leans [the paragraph being edited shows its markdown; editing has the common keys first, and vim's can come later; merge the reader]"
    via: session chat, 2026-12-24, answering the steering session's table of leans
    covers: [what editing shows, keys while editing]
observable:
  - "On vtium, a heading at the edge of the screen shows its top or bottom half alone, and scrolling a row at a time never makes it jump."
  - "A picture at the edge shows the part that is on the screen."
  - "Opening a file, changing one word and saving changes only that word in the file."
status: accepted
date: 2026-12-24
deciders:
  - aaronsb
related: []
---

# ADR-2000: vt edit is one program that opens as a reader and turns into an editor

## Summary

- **Decided:** `vt edit FILE` opens a markdown or plain text file as a reader, with large headings, pictures and vim's keys. Pressing `e` turns it into an editor with the menus, mouse and keys that most programs share: a menu bar, a drawer at the side, Shift with the arrows to select, Ctrl+S to save. The file stays plain markdown, and a save leaves every byte that the person did not change.
- **Trades away:** it is not a programmer's editor. It has no plugins and no language support, and it shows other markup as plain text.
- **One-way?** No. The format on disk is the person's own file, so nothing is locked in. The two sets of keys become a habit, and expensive to change, once people use them.
- **Probes:**
  - *Confident (what editing shows):* the paragraph being edited shows its markdown, such as the `**` around bold text, and everything else stays formatted. Is that how you want to see what you change?
  - *Not confident (keys while editing):* editing uses the common keys only, so a person who knows vim gets vim's keys for reading and not for editing. Should the editor also offer vim's?
- **Inversion:** Between a pager that cannot change anything and a word processor that hides the file. The page is formatted, and the file under it is always the plain text it was.

## Context

Terminal markdown viewers either print a page once or scroll it as text. A page that scrolls with its large headings and pictures in place needs a program that draws every screen itself. Such a program already knows where each word came from, which is most of what an editor needs. The two are cheaper and more useful as one program than apart.

## Decision

### D1: two modes in one program

- **Reading** comes first, and nothing in it can change the file. `j` and `k` scroll by a line, `d` and `u` by half a screen, `gg` and `G` go to the ends, `/` searches, and `:` takes a command. A bar on the last row shows the file's name, which lines are on the screen, and the main keys. `:bar` hides it and brings it back.
- **Editing** starts with `e`. A menu bar and a drawer appear. The drawer holds the document's outline, where a click goes to a heading, and buttons that apply formatting to the selection. Esc closes what is open, and goes back to reading when nothing is.

### D2: the file is the document

The program keeps the file's text and lays it out for the screen. It never writes the file from the layout. Each cell on the screen knows the byte it came from, so a click, a selection or a formatting button becomes an edit of the text at those bytes. Applying bold puts `**` around the selection. A save writes the text, with the parts nobody touched byte for byte as they were.

### D3: a page is a list of rows

Every row of the page stands on its own, and a screen is any run of them. A heading twice as tall is two rows, one for each half. A picture is one row for each row of cells it covers. So a heading or a picture leaves the screen a row at a time, and no part of the program treats the edge of the screen as a special case.

### D4: large headings use what the terminal has

| Terminal | First and second level | Third level |
|---|---|---|
| vtium | DEC double-height lines, a half on each row | DEC double-width lines |
| One that knows kitty's text sizing | Text at twice the size, and bold while the edge of the screen cuts it | Bold |
| Any other | Bold | Bold |

The program finds out by asking the terminal, and never goes by the terminal's name in the environment. DEC lines come first on vtium because each half can stand alone.

### D5: pictures use kitty graphics

The program sends a picture once. Each screen then places the part that shows, so scrolling sends no picture data. sixel has no such step, and every scroll would send the picture again. Where the terminal has no kitty graphics, the picture's alternative text takes its place. PNG files come first, because the protocol takes them as they are.

### D6: a file is untrusted

A control character in a file reaches the screen as a mark and never as a command. Pictures come only from regular files on this machine, with a bound on their size. The program never fetches anything.

### D7: the order of the work

1. The reader.
2. The menus and the drawer with its outline, over the reader. This settles how a menu covers a picture or a tall heading.
3. Editing text, with undo and saving.
4. The formatting buttons.

Scrolling by pixels belongs to the terminal. vtium slides text only while the whole main screen scrolls. A change there to full-screen programs would give this one smooth scrolling, along with every other program that scrolls above a bar.

## Consequences

### Positive

- A person can read a page as it is meant to look, and fix a word in it without opening another program.
- The program is useful from its first step, before it can edit.

### Negative

- Two sets of keys in one program have to be learned, and the bar has to make clear which mode is on.
- DEC double-size lines stretch the whole row, so a heading inside a list or a quotation stays small.

## Alternatives considered

- **Use an existing viewer.** mdfried draws large headings and pictures. It is GPL-3.0, and it does not edit.
- **A reader and an editor as two programs.** Rejected: both need the same layout, and a person who spots a mistake while reading would have to find the place again.
- **Hide the markdown everywhere while editing.** Rejected: a person could not tell where bold text ends, and the program would have to guess what a keystroke at that edge means.
