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
Get-ChildItem | ForEach-Object Name | fwmenu.exe
```

Command Prompt:

```bat
(echo Firefox& echo Notepad& echo Terminal) | fwmenu.exe
```

Type to filter; use Up/Down, Tab/Shift+Tab, or Page Up/Page Down to navigate;
press Enter to choose and Escape to cancel. Clicking and double-clicking rows
also works. Launching without piped input opens an empty menu immediately.
Cancellation produces no output and exits with status 1.

## Configuration

By default, `fwmenu` reads `%USERPROFILE%/.config/fwmenu.config.json`. A missing
default file is allowed. Specify another file with `--config PATH`, `-c PATH`, or
`--config=PATH`; an explicitly specified file must exist and be valid.

All fields are optional, so a configuration can override only what it needs:

```json
{
  "prompt": {
    "background": "#2A2A30",
    "foreground": "#EEEEF2"
  },
  "selected": {
    "background": "#353D4F",
    "foreground": "#6897FF"
  },
  "non_selected": {
    "background": "#1E1E22",
    "foreground": "#EEEEF2"
  },
  "font": "Segoe UI",
  "font_size": 19,
  "window_width": 720,
  "candidate_count": 10
}
```

Colors use `#RRGGBB`. Font size and window width are measured in pixels.
`window_width` may be between 200 and 16384. The window height is derived
automatically from `candidate_count`, which may be between 1 and 100.
