use std::io::{self, IsTerminal, Read};

use crate::matching::{Candidate, parse_candidate_bytes};

pub(crate) fn read_candidates(
    separator: char,
    escape_newlines: bool,
) -> io::Result<Vec<Candidate>> {
    let mut stdin = io::stdin();
    if stdin.is_terminal() {
        return Ok(Vec::new());
    }

    let mut input = Vec::new();
    if let Err(error) = stdin.read_to_end(&mut input) {
        if error.raw_os_error() == Some(windows_sys::Win32::Foundation::ERROR_INVALID_HANDLE as i32)
        {
            return Ok(Vec::new());
        }
        return Err(error);
    }
    Ok(parse_candidate_bytes(&input, separator, escape_newlines))
}
