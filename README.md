# vtium-tools

Small programs for people who live in a terminal, run as `vt TOOL`. They work in any terminal, and look their best in [vtium](https://github.com/vtium/vtium).

The first tool, `vt edit`, is being built. It opens a markdown file as a reader with large headings and pictures, and will edit it too.

## How a page looks

`vt edit --profile book FILE` sets a page like a printed one, with a justified column in the middle of the screen. `notes`, the look you start with, leaves room for lists and callouts, and `plain` is the page from the left edge. `:profile NAME` changes it while you read.

`~/.config/vt/edit.conf` picks your own and holds the profiles you make:

```
profile = desk

[profile desk]
base = notes
width = 80
heading-1 = tall center rule
bullets = • ◦ ▪
```

[The built-in profiles](src/profiles) use every setting there is, and [ADR-2001](docs/architecture/tools/ADR-2001-a-profile-sets-how-a-page-looks-and-only-the-person-picks-it.md) lists their values.

`~/.config/vt/theme.conf` sets the colors for all the tools, from your terminal's own sixteen: `heading`, `code`, `link`, `mark`, `note`, `tip`, `important`, `warning` and `caution`.

```
heading = bright-green
link = default
```
