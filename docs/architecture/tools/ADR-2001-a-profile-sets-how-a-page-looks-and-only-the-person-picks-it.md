---
contract: adr/v1
kind: decision
verb: add
capability: edit
basis:
  - operator: aaronsb
    level: directed
    said: "can we create a 'rendering profile' as a seperate concern that edit has? these could be re-used as a pattern for vt tools in general (each gets a conf or something, probably per-user)"
    via: "in conversation with the drafting session, 2026-12-24"
  - operator: aaronsb
    level: directed
    said: "this way things like ansi could get a default terminal width or color profile"
    via: "in conversation with the drafting session, 2026-12-24"
  - evidence: "Seen on a vtium 0.1.0-alpha.18 console on 2026-12-24, through a KVM on the display cable: the three built-in profiles and one from a person's own edit.conf, with a wrong line reported on the bar and the other lines in force."
agent:
  name: Claude
  model: claude-opus-5-6
considered:
  - operator: aaronsb
    said: "I agree with your leans [pages open in notes; merge the profiles after trying them] … vt edit is great!"
    via: session chat, 2026-12-24, after the maintainer tried vt edit on the test laptop
    covers: [the default]
observable:
  - "Changing the profile never changes the file."
  - "A search finds a phrase whose words justifying moved apart."
  - "A wrong line in edit.conf is named on the bar, and the other lines still count."
status: accepted
date: 2026-12-24
deciders:
  - aaronsb
related:
  - ADR-2000
  - ADR-2100
---

# ADR-2001: A profile sets how a page looks, and only the person picks it

## Summary

- **Decided:** how `vt edit` lays a page out is a named profile, apart from the file and from the program's keys. `plain`, `book` and `notes` are built in, and a person adds or changes profiles in `~/.config/vt/edit.conf`. Colors are in `~/.config/vt/theme.conf`, which every `vt` tool shares.
- **Trades away:** a file cannot ask for the look its author had in mind, and there is no style sheet language, only a fixed list of settings.
- **One-way?** Mostly no. The names of the settings become hard to change once people have written their own files.
- **Probes:**
  - *Confident (who picks):* the person picks the profile, and a file never does. A page someone else wrote then opens the way you read.
  - *Not confident (the default):* should a page open in `notes`, with a column in the middle, or in `plain`, with the text at the left edge? A wide screen makes long lines hard to read.
- **Inversion:** Between one fixed look and a style sheet for each document. The settings are the ones that change how a page reads, and each has a handful of values.

## Context

Programs that show markdown with a browser engine offer justified text, centered headings and callouts, through style sheets. A terminal has fewer means, and people differ in which of them they like. The other `vt` tools will have choices of their own, such as the width that ANSI art is drawn for.

## Decision

### D1: one file for each tool, and one for the colors

Each tool reads `~/.config/vt/TOOL.conf`, or the same name under `XDG_CONFIG_HOME`. The files have the shape of vtium.conf: `key = value` lines, `[kind name]` sections and `#` comments. `theme.conf` gives each role a color out of the terminal's own sixteen, so the tools follow the person's color scheme.

### D2: what a profile sets

| Setting | Values |
|---|---|
| `width` | The widest a line gets, 20 to 500 |
| `align` | `left` or `justify` |
| `column` | `left` or `center`, where the column of text stands |
| `paragraph` | `space` for a blank row between paragraphs, or `indent` |
| `heading-1` to `heading-6` | `normal`, `wide` or `tall`, with `center`, `underline` and `rule` |
| `code` | `bar` or `box` |
| `picture` | `left` or `center` |
| `bullets` | One for each depth of list, and the last repeats |

A section named after a built-in profile changes that one. Any other starts from `plain`, or from the profile its `base` names.

### D3: the person picks

A page opens in `notes` until the person picks another. `profile = NAME` in `edit.conf` sets the first look, `vt edit --profile NAME` sets it for one run, and `:profile NAME` changes it while reading. Nothing in a markdown file picks a profile.

### D4: a profile changes only what is shown

The blanks that justifying, indenting and centering add belong to the screen. A search passes over them, and a save never writes them. Where the terminal has no large text, a tall heading is bold.

### D5: a wrong line never keeps a tool from starting

A line that a tool does not understand is left out and named on the bar, and the rest of the file counts. A file written for a newer version therefore still works. A wrong name after `--profile` is an error, because the person has just typed it.

## Consequences

### Positive

- A new tool gets its configuration file and its colors without a design of its own.
- The layout takes the profile as data, so a new look needs no code.

### Negative

- Justified text in a terminal can only add whole blanks. A line that would need more than two for each gap stays as it is.

## Alternatives considered

- **Style sheets.** Rejected: most of what they can say has no meaning in a grid of cells.
- **A profile named in the file's front matter.** Rejected: opening someone else's page would change how the program looks.
- **One file for all the tools.** Rejected: a tool would have to report settings it does not know as another tool's, and could not name a mistake.
