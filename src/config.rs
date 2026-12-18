//! Persistent acceptance flag for the extended editor's first-entry disclaimer.
//!
//! The flag lives in the game-root `Config.ini` brace block as
//! `EXTENDED_EDITOR_ACCEPTED=1`. Reads and writes operate on raw bytes so every other line and
//! the file's own line endings survive untouched; any file error is logged and treated as "not
//! accepted" / "write failed" instead of crashing the editor.

use std::fs;
use std::io::ErrorKind;

const CONFIG_FILE: &str = "Config.ini";
const ACCEPT_KEY: &[u8] = b"EXTENDED_EDITOR_ACCEPTED";
const ACCEPT_LINE: &[u8] = b"EXTENDED_EDITOR_ACCEPTED=1";

struct Line<'a> {
    content: &'a [u8],
    ending: &'a [u8],
}

fn trim_ascii(mut bytes: &[u8]) -> &[u8] {
    while let Some((first, rest)) = bytes.split_first() {
        if first.is_ascii_whitespace() {
            bytes = rest;
        } else {
            break;
        }
    }
    while let Some((last, rest)) = bytes.split_last() {
        if last.is_ascii_whitespace() {
            bytes = rest;
        } else {
            break;
        }
    }
    bytes
}

fn split_lines(bytes: &[u8]) -> Vec<Line<'_>> {
    let mut lines = Vec::new();
    let mut start = 0;
    while start < bytes.len() {
        let mut end = start;
        while end < bytes.len() && bytes[end] != b'\n' {
            end += 1;
        }
        let (content_end, next) = if end < bytes.len() {
            if end > start && bytes[end - 1] == b'\r' {
                (end - 1, end + 1)
            } else {
                (end, end + 1)
            }
        } else {
            (end, end)
        };
        lines.push(Line {
            content: &bytes[start..content_end],
            ending: &bytes[content_end..next],
        });
        start = next;
    }
    lines
}

fn key_value(content: &[u8]) -> Option<(&[u8], &[u8])> {
    let trimmed = trim_ascii(content);
    if trimmed.is_empty() || trimmed[0] == b'#' || trimmed[0] == b';' {
        return None;
    }
    let equals = trimmed.iter().position(|&byte| byte == b'=')?;
    Some((
        trim_ascii(&trimmed[..equals]),
        trim_ascii(&trimmed[equals + 1..]),
    ))
}

fn is_accept_key(key: &[u8]) -> bool {
    key.eq_ignore_ascii_case(ACCEPT_KEY)
}

/// Whether the raw `Config.ini` bytes contain `EXTENDED_EDITOR_ACCEPTED=1`.
pub(crate) fn is_accepted_in(bytes: &[u8]) -> bool {
    split_lines(bytes).iter().any(|line| {
        key_value(line.content).is_some_and(|(key, value)| is_accept_key(key) && value == b"1")
    })
}

/// Returns `Config.ini` bytes with `EXTENDED_EDITOR_ACCEPTED=1` added or updated in place,
/// preserving every other line and its line ending.
pub(crate) fn set_accepted_in(bytes: &[u8]) -> Vec<u8> {
    let lines = split_lines(bytes);
    if lines.is_empty() {
        return b"{\r\nEXTENDED_EDITOR_ACCEPTED=1\r\n}\r\n".to_vec();
    }

    let mut replaced = false;
    let mut output = Vec::with_capacity(bytes.len() + 40);
    for line in &lines {
        if key_value(line.content).is_some_and(|(key, _)| is_accept_key(key)) {
            output.extend_from_slice(ACCEPT_LINE);
            output.extend_from_slice(line.ending);
            replaced = true;
        } else {
            output.extend_from_slice(line.content);
            output.extend_from_slice(line.ending);
        }
    }
    if replaced {
        return output;
    }

    let default_ending: &[u8] = lines
        .iter()
        .map(|line| line.ending)
        .find(|ending| !ending.is_empty())
        .unwrap_or(b"\r\n");
    if let Some(index) = lines
        .iter()
        .rposition(|line| trim_ascii(line.content) == b"}")
    {
        let closing_ending = if lines[index].ending.is_empty() {
            default_ending
        } else {
            lines[index].ending
        };
        let mut output = Vec::with_capacity(bytes.len() + 40);
        for (line_index, line) in lines.iter().enumerate() {
            if line_index == index {
                output.extend_from_slice(ACCEPT_LINE);
                output.extend_from_slice(closing_ending);
            }
            output.extend_from_slice(line.content);
            output.extend_from_slice(line.ending);
        }
        return output;
    }

    let mut output = bytes.to_vec();
    if !output.is_empty() && !output.ends_with(b"\n") {
        output.extend_from_slice(default_ending);
    }
    output.extend_from_slice(ACCEPT_LINE);
    output.extend_from_slice(default_ending);
    output
}

/// Whether the game-root `Config.ini` has recorded the disclaimer acceptance.
pub(crate) fn is_accepted() -> bool {
    match fs::read(CONFIG_FILE) {
        Ok(bytes) => is_accepted_in(&bytes),
        Err(error) if error.kind() == ErrorKind::NotFound => false,
        Err(error) => {
            log::warn!(
                "hf_extended_editor: could not read {CONFIG_FILE} for the disclaimer flag: {error}"
            );
            false
        }
    }
}

/// Records `EXTENDED_EDITOR_ACCEPTED=1` in the game-root `Config.ini`.
pub(crate) fn mark_accepted() -> Result<(), String> {
    let existing = match fs::read(CONFIG_FILE) {
        Ok(bytes) => bytes,
        Err(error) if error.kind() == ErrorKind::NotFound => b"{\r\n}\r\n".to_vec(),
        Err(error) => return Err(format!("could not read {CONFIG_FILE}: {error}")),
    };
    let updated = set_accepted_in(&existing);
    if !is_accepted_in(&updated) {
        return Err(format!(
            "could not add the acceptance flag to {CONFIG_FILE}"
        ));
    }
    if updated == existing {
        return Ok(());
    }
    fs::write(CONFIG_FILE, &updated)
        .map_err(|error| format!("could not write {CONFIG_FILE}: {error}"))?;
    log::info!("hf_extended_editor: recorded {ACCEPT_KEY:?}=1 in {CONFIG_FILE}");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recognizes_existing_flag_with_crlf_and_whitespace() {
        let contents = b"{\r\nCORE_LANGUAGE=2\r\n  EXTENDED_EDITOR_ACCEPTED=1  \r\n}\r\n";
        assert!(is_accepted_in(contents));
        assert!(!is_accepted_in(b"{\r\nEXTENDED_EDITOR_ACCEPTED=0\r\n}\r\n"));
        assert!(!is_accepted_in(b"{\r\nCORE_LANGUAGE=2\r\n}\r\n"));
    }

    #[test]
    fn updates_existing_flag_preserving_other_lines_and_endings() {
        let contents =
            b"{\r\nCORE_LANGUAGE=1\r\nEXTENDED_EDITOR_ACCEPTED=0\r\nCORE_LAST=1\r\n}\r\n";
        let updated = set_accepted_in(contents);
        assert_eq!(
            updated,
            b"{\r\nCORE_LANGUAGE=1\r\nEXTENDED_EDITOR_ACCEPTED=1\r\nCORE_LAST=1\r\n}\r\n".to_vec()
        );
        assert!(is_accepted_in(&updated));
        assert_eq!(set_accepted_in(&updated), updated);
    }

    #[test]
    fn inserts_flag_inside_closing_brace_with_file_line_ending() {
        let contents = b"{\nCORE_LANGUAGE=2\n}\n";
        let updated = set_accepted_in(contents);
        assert_eq!(
            updated,
            b"{\nCORE_LANGUAGE=2\nEXTENDED_EDITOR_ACCEPTED=1\n}\n".to_vec()
        );

        let without_trailing_newline = b"{\r\nCORE_LANGUAGE=2\r\n}";
        let updated = set_accepted_in(without_trailing_newline);
        assert_eq!(
            updated,
            b"{\r\nCORE_LANGUAGE=2\r\nEXTENDED_EDITOR_ACCEPTED=1\r\n}".to_vec()
        );
    }

    #[test]
    fn empty_input_becomes_a_minimal_config_block() {
        let updated = set_accepted_in(b"");
        assert!(is_accepted_in(&updated));
        assert_eq!(
            updated,
            b"{\r\nEXTENDED_EDITOR_ACCEPTED=1\r\n}\r\n".to_vec()
        );
    }

    #[test]
    fn falls_back_to_appending_when_no_closing_brace_exists() {
        let updated = set_accepted_in(b"CORE_LANGUAGE=2\n");
        assert!(is_accepted_in(&updated));
        assert_eq!(
            updated,
            b"CORE_LANGUAGE=2\nEXTENDED_EDITOR_ACCEPTED=1\n".to_vec()
        );
    }
}
