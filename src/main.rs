#![cfg_attr(windows, windows_subsystem = "windows")]

#[cfg(windows)]
use std::io::{self, Write};

#[cfg(any(windows, test))]
mod config;
#[cfg(any(windows, test))]
mod matching;
#[cfg(windows)]
mod platform;
#[cfg(windows)]
mod stdin;

#[cfg(windows)]
fn main() {
    let (config, prompt, input_separator, escape_newlines, initial_text, reverse) =
        match config::Config::load_from_command_line() {
            Ok(options) => options,
            Err(error) => {
                eprintln!("fwmenu: {error}");
                std::process::exit(2);
            }
        };

    match platform::run(
        config,
        prompt,
        input_separator,
        escape_newlines,
        initial_text,
        reverse,
    ) {
        Ok(Some(selection)) => {
            let mut stdout = io::stdout().lock();
            if writeln!(stdout, "{selection}")
                .and_then(|()| stdout.flush())
                .is_err()
            {
                std::process::exit(1);
            }
        }
        Ok(None) => std::process::exit(1),
        Err(error) => {
            eprintln!("fwmenu: {error}");
            std::process::exit(1);
        }
    }
}

#[cfg(not(windows))]
fn main() {}
