//! Locale data and manual pages for the extended editor.
//!
//! The mod reads the locale matching the game's `coreLanguage` setting (1 = Russian, 2 = English):
//! `Modloader/assets/exted_russian.seria` or `Modloader/assets/exted_english.seria`. Each file holds
//! both the UI strings and the manual in localization-like lines: `#KEY<TAB>value`,
//! `#PAGE_<n><TAB>rich-label markup`, `#TITLE<TAB>...` and `#GLOSS_<key><TAB>definition`. Values are
//! single-byte glyph markup passed straight to the native rich-label layout; UTF-8 files are
//! converted to the language's code page (CP1251 for Russian, CP1252 for English) automatically,
//! and files already saved as single-byte text are read as-is. The old separate `manual.txt` /
//! `locale.txt` files are no longer scanned.

use std::collections::{BTreeMap, HashMap};
use std::ffi::CStr;
use std::fs;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

use crate::{engine, mem};

static GLOSSARY: OnceLock<Mutex<HashMap<String, Vec<u8>>>> = OnceLock::new();
static LOCALE: OnceLock<Mutex<HashMap<String, Vec<u8>>>> = OnceLock::new();

fn glossary_lock() -> &'static Mutex<HashMap<String, Vec<u8>>> {
    GLOSSARY.get_or_init(|| Mutex::new(HashMap::new()))
}

fn locale_lock() -> &'static Mutex<HashMap<String, Vec<u8>>> {
    LOCALE.get_or_init(|| Mutex::new(HashMap::new()))
}

/// Looks up a `#KEY<TAB>value` line from the text files (keys are case-insensitive, no `#`).
pub(crate) fn locale_lookup(key: &str) -> Option<Vec<u8>> {
    let normalized = key.trim().trim_start_matches('#').to_ascii_uppercase();
    if normalized.is_empty() {
        return None;
    }
    locale_lock()
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .get(&normalized)
        .cloned()
}

const ASSET_DIRS: &[&str] = &["Modloader/assets"];
const ENGLISH_LOCALE_FILE: &str = "exted_english.seria";
const RUSSIAN_LOCALE_FILE: &str = "exted_russian.seria";
/// Global `coreLanguage` dword: 1 = Russian, 2 = English (`LoadDialogue` 0x1402253a0 reads it).
const CORE_LANGUAGE: usize = 0x1_403c_0e1c;
const _: () = assert!(CORE_LANGUAGE == 0x1403c0e1c);
const MAX_PAGES: u32 = 128;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum LocaleLanguage {
    Russian,
    English,
}

impl LocaleLanguage {
    fn file_name(self) -> &'static str {
        match self {
            Self::Russian => RUSSIAN_LOCALE_FILE,
            Self::English => ENGLISH_LOCALE_FILE,
        }
    }

    fn label(self) -> &'static str {
        match self {
            Self::Russian => "russian",
            Self::English => "english",
        }
    }

    fn from_core_language() -> Self {
        // SAFETY: 1.163 image owns this dword; reading it has no side effects.
        let value = mem::i32_or(CORE_LANGUAGE, 2);
        if value == 1 {
            Self::Russian
        } else {
            Self::English
        }
    }
}

pub(crate) struct Page {
    /// Raw single-byte rich-label markup (without trailing NUL).
    pub(crate) markup: Vec<u8>,
}

pub(crate) struct ManualData {
    pub(crate) pages: Vec<Page>,
    pub(crate) title: Vec<u8>,
}

fn game_root() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    exe.parent().map(Path::to_path_buf)
}

fn is_locale_file(path: &Path) -> bool {
    path.is_file()
        && path
            .file_name()
            .and_then(|name| name.to_str())
            .is_some_and(|name| {
                name.eq_ignore_ascii_case(ENGLISH_LOCALE_FILE)
                    || name.eq_ignore_ascii_case(RUSSIAN_LOCALE_FILE)
            })
}

fn collect_locale_files(directory: &Path, depth: u8, out: &mut Vec<PathBuf>) {
    let Ok(entries) = fs::read_dir(directory) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            if depth > 0 {
                collect_locale_files(&path, depth - 1, out);
            }
            continue;
        }
        if is_locale_file(&path) {
            out.push(path);
        }
    }
}

/// Files for the current game language; if Russian is selected but no Russian file exists, falls
/// back to the English file and returns the encoding language actually used.
fn locale_files(root: &Path) -> (Vec<PathBuf>, LocaleLanguage) {
    let mut all = Vec::new();
    for directory in ASSET_DIRS {
        collect_locale_files(&root.join(directory), 4, &mut all);
    }
    all.sort();
    all.dedup();

    let selected = LocaleLanguage::from_core_language();
    let wanted = selected.file_name();
    let matching: Vec<PathBuf> = all
        .iter()
        .filter(|path| {
            path.file_name()
                .and_then(|name| name.to_str())
                .is_some_and(|name| name.eq_ignore_ascii_case(wanted))
        })
        .cloned()
        .collect();
    if !matching.is_empty() {
        return (matching, selected);
    }
    if selected == LocaleLanguage::Russian {
        let english: Vec<PathBuf> = all
            .iter()
            .filter(|path| {
                path.file_name()
                    .and_then(|name| name.to_str())
                    .is_some_and(|name| name.eq_ignore_ascii_case(ENGLISH_LOCALE_FILE))
            })
            .cloned()
            .collect();
        if !english.is_empty() {
            log::warn!(
                "hf_extended_editor: {RUSSIAN_LOCALE_FILE} not found; using {ENGLISH_LOCALE_FILE} while coreLanguage=1"
            );
            return (english, LocaleLanguage::English);
        }
    }
    (Vec::new(), selected)
}

fn cp1251_char(character: char) -> u8 {
    match character {
        '\u{0410}'..='\u{042F}' => 0xC0 + (character as u32 - 0x0410) as u8,
        '\u{0430}'..='\u{044F}' => 0xE0 + (character as u32 - 0x0430) as u8,
        '\u{0401}' => 0xA8,
        '\u{0451}' => 0xB8,
        '\u{0490}' => 0xA5,
        '\u{0491}' => 0xB4,
        '\u{0404}' => 0xAA,
        '\u{0454}' => 0xBA,
        '\u{0406}' => 0xB2,
        '\u{0456}' => 0xB3,
        '\u{0407}' => 0xAF,
        '\u{0457}' => 0xBF,
        '\u{00AB}' => 0xAB,
        '\u{00BB}' => 0xBB,
        '\u{2013}' => 0x96,
        '\u{2014}' => 0x97,
        '\u{2026}' => 0x85,
        '\u{2018}' | '\u{2019}' => 0x92,
        '\u{201C}' | '\u{201D}' => 0x93,
        '\u{2022}' => 0x95,
        '\u{00A0}' => 0x20,
        other => {
            if other.is_ascii() {
                other as u8
            } else {
                b'?'
            }
        }
    }
}

fn cp1252_char(character: char) -> u8 {
    match character {
        '\u{0000}'..='\u{007F}' | '\u{00A0}'..='\u{00FF}' => character as u32 as u8,
        '\u{20AC}' => 0x80,
        '\u{201A}' => 0x82,
        '\u{0192}' => 0x83,
        '\u{201E}' => 0x84,
        '\u{2026}' => 0x85,
        '\u{2020}' => 0x86,
        '\u{2021}' => 0x87,
        '\u{02C6}' => 0x88,
        '\u{2030}' => 0x89,
        '\u{0160}' => 0x8A,
        '\u{2039}' => 0x8B,
        '\u{0152}' => 0x8C,
        '\u{017D}' => 0x8E,
        '\u{2018}' => 0x91,
        '\u{2019}' => 0x92,
        '\u{201C}' => 0x93,
        '\u{201D}' => 0x94,
        '\u{2022}' => 0x95,
        '\u{2013}' => 0x96,
        '\u{2014}' => 0x97,
        '\u{02DC}' => 0x98,
        '\u{2122}' => 0x99,
        '\u{0161}' => 0x9A,
        '\u{203A}' => 0x9B,
        '\u{0153}' => 0x9C,
        '\u{017E}' => 0x9E,
        '\u{0178}' => 0x9F,
        other => {
            if other.is_ascii() {
                other as u8
            } else {
                b'?'
            }
        }
    }
}

/// Returns single-byte glyph bytes: UTF-8 input is converted to CP1251 (Russian) or CP1252
/// (English), invalid UTF-8 is treated as legacy single-byte text and kept verbatim.
fn glyph_bytes(raw: &[u8], language: LocaleLanguage) -> Vec<u8> {
    let bytes = raw.strip_prefix(&[0xef, 0xbb, 0xbf]).unwrap_or(raw);
    match std::str::from_utf8(bytes) {
        Ok(text) => text
            .chars()
            .map(|character| match language {
                LocaleLanguage::Russian => cp1251_char(character),
                LocaleLanguage::English => cp1252_char(character),
            })
            .collect(),
        Err(_) => bytes.to_vec(),
    }
}

/// Splits a `#KEY value` line at the first tab or space, trimming leading whitespace from the
/// value. Accepting a plain space as well as a tab makes hand-written manual pages forgiving;
/// rich-label markup values keep their contents after the first separator untouched.
fn split_entry(line: &[u8]) -> Option<(&[u8], &[u8])> {
    if line.is_empty() || line[0] != b'#' {
        return None;
    }
    let separator = line
        .iter()
        .position(|&byte| byte == b'\t' || byte == b' ')?;
    let key = &line[..separator];
    let mut value = &line[separator + 1..];
    while let Some((first, rest)) = value.split_first() {
        if *first == b' ' || *first == b'\t' {
            value = rest;
        } else {
            break;
        }
    }
    Some((key, value))
}

/// Wraps simple `TITLE@body` page text in the manual's default rich-label styles. Values that
/// already start with a `{...}` rich-label directive are kept unchanged.
fn normalize_page_markup(value: Vec<u8>) -> Vec<u8> {
    let first = value.iter().find(|byte| !byte.is_ascii_whitespace());
    if first == Some(&b'{') {
        return value;
    }
    let (title, body) = match value.iter().position(|&byte| byte == b'@') {
        Some(index) => (&value[..index], &value[index + 1..]),
        None => (&b""[..], value.as_slice()),
    };
    let mut markup = Vec::with_capacity(title.len() + body.len() + 120);
    markup.extend_from_slice(b"{font=flash_large}{align=2}{color=4294967295}");
    markup.extend_from_slice(title);
    markup.extend_from_slice(b"@12{font=dinpro_16_med}{align=0}{max=820}{color=4294967295}");
    markup.extend_from_slice(body);
    markup
}

/// Loads the selected locale's UI strings, manual pages, title and glossary definitions.
pub(crate) fn load() -> ManualData {
    let Some(root) = game_root() else {
        return fallback_data();
    };
    let (files, encoding_language) = locale_files(&root);
    let mut pages: BTreeMap<u32, Vec<u8>> = BTreeMap::new();
    let mut title: Vec<u8> = Vec::new();
    let mut glossaries: HashMap<String, Vec<u8>> = HashMap::new();
    let mut locale_strings: HashMap<String, Vec<u8>> = HashMap::new();

    for file in &files {
        log::info!(
            "hf_extended_editor: loading {} locale file {}",
            encoding_language.label(),
            file.display()
        );
        let Ok(raw) = fs::read(file) else {
            continue;
        };
        for raw_line in glyph_bytes(&raw, encoding_language).split(|&byte| byte == b'\n') {
            let line = raw_line.strip_suffix(b"\r").unwrap_or(raw_line);
            if line.is_empty() || line[0] != b'#' {
                continue;
            }
            let Some((key_bytes, value_bytes)) = split_entry(line) else {
                log::warn!(
                    "hf_extended_editor manual: {}: entry without a key/value separator ignored: {}",
                    file.display(),
                    String::from_utf8_lossy(line)
                );
                continue;
            };
            let key = String::from_utf8_lossy(key_bytes)
                .trim()
                .to_ascii_uppercase();
            let mut value = value_bytes.to_vec();
            for byte in &mut value {
                if *byte == 0 {
                    *byte = b' ';
                }
            }
            let page_number = key
                .strip_prefix("#PAGE_")
                .or_else(|| key.strip_prefix("#EXED_MANUAL_PAGE_"))
                .and_then(|number| number.parse::<u32>().ok());
            if let Some(number) = page_number {
                if number >= 1 && number <= MAX_PAGES {
                    pages.insert(number, normalize_page_markup(value));
                }
            } else if key == "#TITLE" || key == "#EXED_MANUAL_TITLE" {
                title = value;
            } else if key == "#MODULE_NAME" && title.is_empty() {
                title = value;
            } else if let Some(name) = key.strip_prefix("#GLOSS_") {
                if !name.is_empty() && !value.is_empty() {
                    glossaries.insert(format!("GLOSS_{name}"), value);
                }
            } else if let Some(name) = key.strip_prefix('#') {
                if !name.is_empty() && !value.is_empty() {
                    locale_strings.insert(name.to_string(), value);
                } else {
                    log::debug!(
                        "hf_extended_editor manual: {}: empty locale key {key} ignored",
                        file.display()
                    );
                }
            }
        }
    }

    let glossary_count = glossaries.len();
    let locale_count = locale_strings.len();
    *glossary_lock()
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner) = glossaries;
    *locale_lock()
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner) = locale_strings;

    if files.is_empty() {
        log::warn!(
            "hf_extended_editor: no {RUSSIAN_LOCALE_FILE} or {ENGLISH_LOCALE_FILE} found under {:?}; showing the fallback page",
            ASSET_DIRS
        );
    }
    let mut loaded: Vec<Page> = pages.into_values().map(|markup| Page { markup }).collect();
    if loaded.is_empty() {
        log::warn!(
            "hf_extended_editor manual: no #PAGE_<n> entries found in the {} locale file(s); \
             showing the fallback page",
            encoding_language.label()
        );
        loaded.push(Page {
            markup: fallback_markup(),
        });
    }
    log::info!(
        "hf_extended_editor manual: loaded {} page(s), {} glossary entr(ies) and {} locale string(s) from {} {} file(s)",
        loaded.len(),
        glossary_count,
        locale_count,
        files.len(),
        encoding_language.label()
    );
    ManualData {
        pages: loaded,
        title,
    }
}

/// Hooks `Gui_LookupStringByKey`: while the extended editor session is active, a `GLOSS_*` key
/// defined in the manual text files returns the file definition instead of the language pack entry.
///
/// SAFETY: called from the native lookup entry with `dst` a writable EscadraName and `key` a valid
/// NUL-terminated C string. Returns `dst` when handled, or `0` to fall through to the original.
pub(crate) unsafe extern "C" fn glossary_lookup_override(dst: usize, key: *const i8) -> usize {
    if !crate::session_active() || dst == 0 || key.is_null() {
        return 0;
    }
    catch_unwind(AssertUnwindSafe(|| {
        let Ok(key_text) = CStr::from_ptr(key).to_str() else {
            return 0;
        };
        let upper = key_text.to_ascii_uppercase();
        let definition = {
            let glossary = glossary_lock()
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            let Some(definition) = glossary.get(&upper) else {
                return 0;
            };
            definition.clone()
        };
        if engine::write_fresh_escadra_bytes(dst, &definition) {
            dst
        } else {
            0
        }
    }))
    .unwrap_or(0)
}

fn fallback_data() -> ManualData {
    ManualData {
        pages: vec![Page {
            markup: fallback_markup(),
        }],
        title: Vec::new(),
    }
}

fn fallback_markup() -> Vec<u8> {
    let text = "{font=flash_large}{align=2}{color=4294967295}EXTENDED EDITOR MANUAL@12\
        {font=dinpro_16_med}{align=0}{max=820}\
        Put the manual text and strings in Modloader/assets/exted_english.seria or \
        Modloader/assets/exted_russian.seria: \
        #PAGE_1<TAB>{font=flash_large}{align=2}{color=4294967295}Title@12{font=dinpro_16_med}{align=0}{max=820}Body text.@10\
        Page numbers are read in numeric order. Rich-label markup supports fonts, {align=...}, \
        {color=...}, {max=...}, {animation=...}, @ line breaks and {glossary=DISPLAY,GLOSS_KEY}.";
    text.as_bytes().to_vec()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn entries_accept_tab_or_space_separators() {
        assert_eq!(
            split_entry(b"#PAGE_1\t{font=x}Title"),
            Some((&b"#PAGE_1"[..], &b"{font=x}Title"[..]))
        );
        assert_eq!(
            split_entry(b"#PAGE_1 INTRO@Body text"),
            Some((&b"#PAGE_1"[..], &b"INTRO@Body text"[..]))
        );
        assert_eq!(
            split_entry(b"#TITLE  EXTENDED EDITOR MANUAL"),
            Some((&b"#TITLE"[..], &b"EXTENDED EDITOR MANUAL"[..]))
        );
        assert_eq!(split_entry(b"#NO_SEPARATOR"), None);
    }

    #[test]
    fn plain_page_text_gets_rich_label_styles() {
        let markup = normalize_page_markup(b"INTRO@This is @ line text".to_vec());
        assert!(markup.starts_with(b"{font=flash_large}{align=2}{color=4294967295}INTRO@12"));
        assert!(markup.ends_with(b"This is @ line text"));
        let rich = b"{font=flash_large}Already@12styled".to_vec();
        assert_eq!(normalize_page_markup(rich.clone()), rich);
    }
}
