# fwmenu

`fwmenu` is a small, native Win32 fuzzy menu inspired by `dmenu`. It reads one
candidate per line from standard input, filters the list as you type using
skim's fuzzy matcher, and writes the selected candidate to standard output.
Space-separated search terms are matched independently, and every term must
match the candidate.

## Build

From Windows with the GNU Rust toolchain:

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

PowerShell:

```powershell
Get-ChildItem | ForEach-Object Name | fwmenu.exe --prompt "Open"
```

Command Prompt:

```bat
(echo Firefox& echo Notepad& echo Terminal) | fwmenu.exe
```

Type to filter; use Up/Down, Tab/Shift+Tab, or Page Up/Page Down to navigate;
press Enter to choose and Escape to cancel. Clicking and double-clicking rows
also works. Launching without piped input opens an empty menu immediately.
Pressing Escape or switching focus to another window cancels the menu.
Cancellation produces no output and exits with status 1.

Use `--prompt TEXT`, `-p TEXT`, or `--prompt=TEXT` to display a label on the
left side of the input bar. A non-empty label is displayed with `: ` appended.

Use `--input-separator CHAR`, `--separator CHAR`, or `-s CHAR` to split input
with a custom separator. The value must be exactly one Unicode character; the
default is newline. When a custom separator is used, newline characters are
preserved as candidate content.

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

Foreground and border colors use `#RRGGBB`. Background colors accept either
`#RRGGBB` or `#RRGGBBAA`; the latter supplies per-pixel alpha for the layered
candidate window. The input area and its native edit control remain opaque, so
alpha on `prompt.background` is ignored. Top-level `background` and
`foreground` color the general window surface and provide fallbacks for omitted
components in `prompt`, `selected`, and `non_selected`. The top-level `border`
controls the window border, while `prompt.border` controls the input border.
`border_weight` sets both border widths in pixels from 0 through 32; zero
disables both borders.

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
between 200 and 16384. The window height is derived automatically from
`candidate_count`, which may be between 1 and 100.
