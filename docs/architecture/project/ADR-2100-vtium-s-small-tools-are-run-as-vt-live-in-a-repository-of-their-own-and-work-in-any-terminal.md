---
contract: adr/v1
kind: decision
verb: add
capability: command
basis:
  - operator: aaronsb
    level: directed
    said: 'this is a seperate binary from vtium-config, and probably a seperate repository.'
    via: "in conversation with the drafting session, 2026-12-24"
  - operator: aaronsb
    level: directed
    said: 'vt is great.'
    via: "in conversation with the drafting session, 2026-12-24"
  - operator: aaronsb
    level: directed
    said: 'or maye vtium-tools'
    via: "in conversation with the drafting session, 2026-12-24"
  - operator: aaronsb
    level: directed
    said: 'to stay consistent'
    via: "in conversation with the drafting session, 2026-12-24"
  - operator: aaronsb
    level: directed
    said: "we'd need to come up with our own name for them though"
    via: "in conversation with the drafting session, 2026-12-24"
  - evidence: "Checked on 2026-12-24: no package named vt is in Arch, the AUR or Homebrew. VirusTotal's command-line tool installs a command named vt; the AUR carries it as vt-cli, with 9 votes."
agent:
  name: Claude
  model: claude-opus-5-6
considered:
  - operator: aaronsb
    said: "I agree with your leans [merge the reader, whose pull request holds this record]"
    via: session chat, 2026-12-24, answering the steering session's table of leans
observable:
  - "Typing vt lists the tools, each with one line that says what it does."
  - "A tool runs in another terminal and draws nothing that terminal does not understand."
status: accepted
date: 2026-12-24
deciders:
  - aaronsb
related: []
---

# ADR-2100: vtium's small tools are run as vt, live in a repository of their own, and work in any terminal

## Summary

- **Decided:** vtium's small tools are one program, `vtium-tools`, that a person runs as `vt TOOL`, such as `vt edit notes.md`. Each tool is named for what it does. The tools have a repository and releases of their own, and each one works in any terminal.
- **Trades away:** `vt` is hard to search for, and vtium's documentation already uses "VT" for a Linux virtual terminal. A person who has VirusTotal's `vt` cannot have both links.
- **One-way?** No while nobody has installed the tools. The command's name becomes expensive to change with the first release, because scripts and habits hold it.
- **Probes:**
  - *Confident (what belongs):* a tool belongs here when it is useful in someone else's terminal. The ANSI art viewer and the clipboard tool pass. `vtium config` does not, because it writes `vtium.conf` and has to match the console's version. Is that the right line?
  - *Not confident (the link's package):* the `vt` link would come in a small package of its own, so a person with VirusTotal's `vt` can leave it out and type `vtium-tools`. Is that worth a second package?
- **Inversion:** Between a themed name for every tool and no family at all. One short word names the family, and plain words name the tools.

## Context

kitty gives its helper programs one family name, kittens, and plain names for each, such as `kitten diff` and `kitten themes`. A person has one name to remember, and the program lists the rest. vtium has several such helpers built or planned, and each one that needs its own name is one more to learn.

## Decision

### D1: one command, plain names

`vt` alone lists the tools. `vt TOOL` runs one. A tool's name is a verb or a common noun that says what it does. The first is `vt edit` (ADR-2000). Candidates after it are `vt art` for ANSI art, `vt copy` for the clipboard, and `vt term` for fonts, colors and what the terminal supports.

### D2: the program is vtium-tools, and vt is a link to it

The installed program is `vtium-tools`, named as vtium's other repositories are. `vt` is a link that a package can leave out.

### D3: what belongs here

A tool belongs when it is useful in a terminal that is not vtium. It asks the terminal what it can do, uses what vtium adds when it is there, and falls back to plain text when it is not. A tool that manages the console itself stays in vtium's repository.

### D4: sharing with vtium

The tools depend on vtium's crates at a released tag. vtium depends on nothing here. The menus, key handling and drawing that `vtium config` uses can be shared once they no longer carry that program's own screens and keys. Until then they stay in vtium.

## Consequences

### Positive

- A new tool needs a plain name and nothing else to be found.
- The tools release on their own schedule, and a change here never delays the console.

### Negative

- A change to a shared crate reaches the tools only with vtium's next release.
- The documentation has to keep `vt` the command apart from "VT" the virtual terminal.

## Alternatives considered

- **A subcommand of the console, `vtium edit`.** Rejected: the tools would need the console installed, and they are for any terminal.
- **A name for each tool.** Rejected: the maintainer found the themed names too literal or hard to remember.
- **`glass` as the family name.** It has fewer clashes, and `vt` is quicker to type and closer to vtium's own name.
