# fwmenu: fuzzy dmenu for windows

`fwmenu` is a small, native Win32 fuzzy menu inspired by `dmenu` and `rofi`.
It reads a list of candidates from standard input,
opens a GUI window for interactively filtering and selecting a candidate,
and output the selected candidate to standard output.

Feature highlight:

- extremely fast startup speed (~30ms from process startup to first frame)
- fuzzy matching support with human-friendly scoring based on [skim](https://github.com/skim-rs/skim) plus extra heuristic for multiple pattern
- transparent background support

Screenshot:

![](./screenshot/screenshot.png)

## Disclaimer
This program is mostly AI generated, and developed for personal use.
I am sharing it in case other people need a `dmenu`/`rofi` alternative for Windows as well.
Do not expect active new feature development (but I'll do basic maintainence and bug fix).

## Build

Pre-compiled binary is available in GitHub release.

Build from source on Windows:

```text
cargo build --release
```

Or cross-compile from Linux when MinGW is installed:

```text
cargo build --release --target x86_64-pc-windows-gnu
```

The executable will be at
`target/x86_64-pc-windows-gnu/release/fwmenu.exe`.

## Use

Like `dmenu`, `fwmenu` is a extremely flexible tool.
You can use `fwmenu` to add interactive selection feature for various other applications,
such as selecting file interactively in a command line text editor (in combination with `find` etc.).

`fwmenu` support the following key bindings:

- up/down/Tab/Shift+Tab: cycle through candidates
- PgUp/PgDown: scroll through candidates by page
- Enter: exit and output currently selected candidate to standard output
- Esc: exit without selecting a candidate, nothing will be written to standard output

Candidates can be filtered by typing.
Only candidates matching typed pattern (in a fuzzy manner) will be visible.
Remaining candidates will be sorted by how "good" they matches the pattern.
Users can also filter with multiple space-separated patterns,
in this case only candidates matching all patterns will remain.

When `fwmenu` loses focus, it will exit automatically without selecting anything.

`fwmenu` also support the following command line arguments:

- `--prompt TEXT`, `-p TEXT`, or `--prompt=TEXT`:
  display a label on the left side of the input bar
- `--initial-text TEXT` or `--initial-text=TEXT`:
  initialize the input bar and filter candidates using `TEXT`
- `--reverse`: display candidates in reverse input order when unfiltered. When
  filtering, fuzzy-match ranking takes precedence and reverse input order is
  used only to break otherwise equal matches
- `--input-separator CHAR`, `--separator CHAR`, or `-s CHAR`:
  split candidates using `CHAR` instead of newline from standard input.
  Currently only single unicode character separator is supported.
- `--escape-newlines`: with the default newline separator, treat a backslash
  immediately before a newline as an escape marker. The backslash is removed
  and the newline becomes part of the candidate instead of separating it.
- `--config PATH`, `-c PATH`, or `--config=PATH`:
  specify a custom config file path instead of the default one

For example, with `--escape-newlines`, this input contains two candidates; the
first candidate is displayed on two lines:

```text
first line\
second line
another candidate
```

## Configuration

By default, `fwmenu` reads `%USERPROFILE%/.config/fwmenu.config.json`. A missing
default file is allowed. Specify another file with `--config PATH`, `-c PATH`, or
`--config=PATH`; an explicitly specified file must exist and be valid.

All fields are optional, so a configuration can override only what it needs:

```json
{
  "background": "#1E1E22C0",
  "foreground": "#EEEEF2",
  "border": "#46464E",
  "border_weight": 1,
  "prompt": {
    "background": "#2A2A30",
    "foreground": "#EEEEF2",
    "border": "#52525C",
    "padding": { "left": 10, "right": 10, "bottom": 10 }
  },
  "candidate": {
    "padding": 8
  },
  "selected": {
    "background": "#353D4FC0",
    "foreground": "#6897FF"
  },
  "non_selected": {
    "background": "#1E1E22C0",
    "foreground": "#EEEEF2",
    "secondary": {
      "background": "#242429C0",
      "foreground": "#EEEEF2"
    }
  },
  "font": "Segoe UI",
  "font_size": 19,
  "window_width": 720,
  "candidate_count": 10
}
```

Foreground and border colors use `#RRGGBB`. Background colors accept either `#RRGGBB` or `#RRGGBBAA`.
The input area does not support transparency currently,
and the alpha value of `prompt.background` will be ignored.
Top-level `background` and `foreground` color the general window surface and provide fallbacks for omitted
components in `prompt`, `selected`, and `non_selected`.
The top-level `border` controls the window border,
while `prompt.border` controls the input border.
`border_weight` sets both border widths in pixels from 0 through 32;
zero disables both borders.

`prompt.padding` controls spacing inside the input bar, and
`candidate.padding` controls spacing inside each candidate row. Padding shares
the background of its input bar or candidate. A single number applies to all
four directions. An object can contain `left`, `right`, `top`, and `bottom`;
each omitted key defaults to zero. If the complete setting is omitted, fwmenu
defaults all four sides to zero. Padding values may range from 0 through 4096.

The optional `non_selected.secondary` style applies to the 2nd, 4th, and
subsequent even rows in the filtered list. Its omitted fields inherit from the
resolved `non_selected` colors, and omitting `secondary` entirely disables
alternating styles.

Font size and window width are measured in pixels. `window_width` may be
between 200 and 16384. `candidate_count`, which may be between 1 and 100,
controls the maximum number of candidate text lines displayed at once. A
multi-line candidate consumes one slot for each displayed line.


## Recipes

### Interactive file selector
```bash
fd --type f -g '*' . | /path/to/fwmenu.exe -p 'open file'
```

### Shell history completion (Zsh)
```bash
function interactive-history-selection {
  selected=$(
    cat ~/.histfile \
    | /path/to/fwmenu.exe --escape-newlines --initial-text "$BUFFER" --reverse
  )
  if [ -n "$selected" ]; then
    BUFFER="$selected"
  fi
}

zle -N interactive-history-selection interactive-history-selection

# Bind `ctrl+h` to interactive history selection.
# Current input become initial filter for history entries.
# Multi-line entries are supported via `--escape-newlines`
bindkey -v '^h' interactive-history-selection
```
