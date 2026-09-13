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
