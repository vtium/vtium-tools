# vtium-tools

Small programs for people who live in a terminal, run as `vt TOOL`. They work in any terminal, and look their best in [vtium](https://github.com/vtium/vtium).

| Tool | What it does |
|---|---|
| `vt edit FILE` | opens a markdown file as a reader, with large headings and pictures. It will edit the file too. |
| `vt art FILE...` | shows BBS ANSI art, in a view that scrolls or as text |
| `vt copy [FILE]` | copies text from a script or a pipe to the terminal's clipboard |

`vt` alone lists the tools, and `vt help TOOL` says more about one.

## Copy from a script

```sh
git rev-parse HEAD | vt copy
```

`vt copy` sends the text to its own terminal as an OSC 52 sequence, so it also works over ssh. A copy holds up to 524,288 bytes, which is what vtium's clipboard takes. The exit status says what happened:

| Status | What happened |
|---|---|
| 0 | The copy was sent, and the terminal answered as vtium. |
| 1 | Nothing was copied: the text was too large, the file could not be read, there was no terminal, or the terminal did not take the copy. |
| 2 | The command line was wrong. |
| 3 | The copy was sent, but the terminal did not answer as vtium. Other terminals and tmux end here even when they took the copy, and so does a background job, which cannot ask. |

The tool was the program `vtium-clipboard`, or `vticlip` for short. Both names go on working where a package installs them, with their commands `copy` and `paste`: `git rev-parse HEAD | vticlip copy`.

## Look at ANSI art

`vt art picture.ans` opens a picture. The arrows, Page Up, Page Down, Home and End scroll it, `n` and `p` go to the next and the previous file, and `q` leaves. `vt art --print picture.ans` writes it to standard output instead, for a pipe or the scrollback. Here is a small picture to try, made with Bash:

```sh
printf '\033[1;31;44m\260\261\262\033[5m\333' > shades.ans
vt art --print --width 4 shades.ans
```

The shades are bright red on blue, and the solid block blinks. With `--ice` it stands still on a bright background.

The tool plays the file's code page 437 text, cursor movements and colors into a grid, and builds its own output from the grid. It never sends the file's own sequences to the terminal, and it skips music. A [SAUCE record](https://www.acid.org/info/sauce/sauce.htm) at the end of the file gives the width, the font and the choice between blinking text and bright backgrounds. Without one, the picture is 80 columns wide and `--width N` sets another width. A file can hold up to 4 MiB, and a picture 1,000 columns and 10,000 rows. The tool also stops after it has allocated or erased 67,108,864 cells, and then shows the picture so far.

In vtium the view asks for the font set that the picture names, and puts yours back when you leave. `--font NAME` asks for another. [Packaging](#packaging) says how the font sets are installed.

`cargo run --example ansi-tour -- write DIRECTORY` makes two larger pictures.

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

## Packaging

The program is `vtium-tools`, and its other names are links to it. It looks at the name it was started by, so a link is all that `vtium-clipboard` and `vticlip` need. `make install` makes the links, and installs `LICENSE` and `NOTICES`:

```sh
make build
make install DESTDIR="$DESTDIR" PREFIX=/usr
```

A package can leave out `vt`, which another program may use too. vtium's own packages still install `vtium-clipboard` and `vticlip`, so a package with these links conflicts with them.

`packaging/art` holds what `vt art` needs for its fonts on a vtium console. The tool works without them, in the font you have. `make install-art` puts the files below in their places. `PX437` names the folder with the three fonts, and `LICENSE_FILE` the text of the font pack's license:

```sh
make install-art DESTDIR="$DESTDIR" PX437="$PX437" LICENSE_FILE="$LICENSE_FILE"
```

| Files | Where they go |
|---|---|
| `*.vtfrit`, four font sets | `/etc/vtium/fonts/classic` |
| `vtium-ansi.conf`, which lets the font helper read the three fonts below | `/usr/share/vtium/batch.d` |
| `Px437_IBM_EGA_8x8.ttf`, `Px437_IBM_EGA_8x14.ttf` and `Px437_IBM_VGA_8x16.ttf` from the [Ultimate Oldschool PC Font Pack 2.2](https://int10h.org/oldschool-pc-fonts/), which `fonts.sha256` checks | `/usr/share/fonts/vtium` |
| `NOTICES.txt` and the font pack's license, CC BY-SA 4.0 | the package's license folder |

The font sets also need the console's Unifont layer, and the VGA 9×16 font from the `vtium-fonts` package.

[Releasing](docs/releasing.md) says how a release is made and how to check its files.

## Use the art reader in your own program

`crates/vtium-art` is the part of `vt art` that reads a file. It is a library with no dependencies: `Picture::parse` plays the file into a grid, and `Picture::row` writes one row as text and colors.

```toml
[dev-dependencies]
vtium-art = { git = "https://github.com/vtium/vtium-tools", rev = "..." }
```
