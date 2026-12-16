//! Standalone extended-editor manual pages loaded from plain text files.
//!
//! Scans `Modloader/ext_ed/`, `Modloader/hf_extended_editor/` (recursive) and flat
//! `Modloader/manual/` for `*.txt`, `*.seria` and `*.loc` files. Each file uses localization-like
//! lines: `#PAGE_<n><TAB>rich-label markup` (or `#EXED_MANUAL_PAGE_<n>`), optional `#TITLE<TAB>...`
//! (or `#EXED_MANUAL_TITLE`). Values are single-byte glyph markup passed straight to the native
//! rich-label layout; UTF-8 files are converted to CP1251 glyph bytes automatically, and files
//! already saved as single-byte ANSI/CP1251 bytes are read as-is.

use std::collections::{BTreeMap, HashMap};
use std::ffi::CStr;
use std::fs;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

use crate::engine;

static GLOSSARY: OnceLock<Mutex<HashMap<String, Vec<u8>>>> = OnceLock::new();

fn glossary_lock() -> &'static Mutex<HashMap<String, Vec<u8>>> {
    GLOSSARY.get_or_init(|| Mutex::new(HashMap::new()))
}

const ASSET_DIRS: &[&str] = &["Modloader/ext_ed", "Modloader/hf_extended_editor"];
const FLAT_MANUAL_DIR: &str = "Modloader/manual";
const MAX_PAGES: u32 = 128;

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

fn is_page_file(path: &Path) -> bool {
    path.is_file()
        && path
            .extension()
            .and_then(|ext| ext.to_str())
            .is_some_and(|ext| {
                ext.eq_ignore_ascii_case("txt")
                    || ext.eq_ignore_ascii_case("seria")
                    || ext.eq_ignore_ascii_case("loc")
            })
}

fn collect_page_files(directory: &Path, depth: u8, out: &mut Vec<PathBuf>) {
    let Ok(entries) = fs::read_dir(directory) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            if depth > 0 {
                collect_page_files(&path, depth - 1, out);
            }
            continue;
        }
        if is_page_file(&path) {
            out.push(path);
        }
    }
}

fn page_files(root: &Path) -> Vec<PathBuf> {
    let mut files = Vec::new();
    for directory in ASSET_DIRS {
        collect_page_files(&root.join(directory), 4, &mut files);
    }
    // Flat files in Modloader/manual/ only; module subdirectories belong to hf_manual.
    if let Ok(entries) = fs::read_dir(root.join(FLAT_MANUAL_DIR)) {
        for entry in entries.flatten() {
            let path = entry.path();
            if is_page_file(&path) {
                files.push(path);
            }
        }
    }
    files.sort();
    files.dedup();
    files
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

/// Returns single-byte glyph bytes: UTF-8 input is converted to CP1251, invalid UTF-8 is treated
/// as legacy single-byte text and kept verbatim.
fn glyph_bytes(raw: &[u8]) -> Vec<u8> {
    let bytes = raw.strip_prefix(&[0xef, 0xbb, 0xbf]).unwrap_or(raw);
    match std::str::from_utf8(bytes) {
        Ok(text) => text.chars().map(cp1251_char).collect(),
        Err(_) => bytes.to_vec(),
    }
}

/// Loads all manual pages and the optional title from the page files.
pub(crate) fn load() -> ManualData {
    let Some(root) = game_root() else {
        return fallback_data();
    };
    let files = page_files(&root);
    let mut pages: BTreeMap<u32, Vec<u8>> = BTreeMap::new();
    let mut title: Vec<u8> = Vec::new();
    let mut glossaries: HashMap<String, Vec<u8>> = HashMap::new();

    for file in &files {
        let Ok(raw) = fs::read(file) else {
            continue;
        };
        for raw_line in glyph_bytes(&raw).split(|&byte| byte == b'\n') {
            let line = raw_line.strip_suffix(b"\r").unwrap_or(raw_line);
            if line.is_empty() || line[0] != b'#' {
                continue;
            }
            let Some(tab) = line.iter().position(|&byte| byte == b'\t') else {
                log::warn!(
                    "hf_extended_editor manual: {}: entry without a tab ignored: {}",
                    file.display(),
                    String::from_utf8_lossy(line)
                );
                continue;
            };
            let key = String::from_utf8_lossy(&line[..tab])
                .trim()
                .to_ascii_uppercase();
            let mut value = line[tab + 1..].to_vec();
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
                    pages.insert(number, value);
                }
            } else if key == "#TITLE" || key == "#EXED_MANUAL_TITLE" {
                title = value;
            } else if key == "#MODULE_NAME" && title.is_empty() {
                title = value;
            } else if let Some(name) = key.strip_prefix("#GLOSS_") {
                if !name.is_empty() && !value.is_empty() {
                    glossaries.insert(format!("GLOSS_{name}"), value);
                }
            } else if key.starts_with('#') {
                log::debug!(
                    "hf_extended_editor manual: {}: unknown key {key} ignored",
                    file.display()
                );
            }
        }
    }

    let glossary_count = glossaries.len();
    *glossary_lock()
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner) = glossaries;

    let mut loaded: Vec<Page> = pages.into_values().map(|markup| Page { markup }).collect();
    if loaded.is_empty() {
        log::warn!(
            "hf_extended_editor manual: no #PAGE_<n> entries found in the manual text files; \
             showing the fallback page"
        );
        loaded.push(Page {
            markup: fallback_markup(),
        });
    }
    log::info!(
        "hf_extended_editor manual: loaded {} page(s) and {} glossary entr(ies) from {} file(s)",
        loaded.len(),
        glossary_count,
        files.len()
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
        Put the manual text in Modloader/ext_ed/manual.txt (or .seria): \
        #PAGE_1<TAB>{font=flash_large}{align=2}{color=4294967295}Title@12{font=dinpro_16_med}{align=0}{max=820}Body text.@10\
        Page numbers are read in numeric order. Rich-label markup supports fonts, {align=...}, \
        {color=...}, {max=...}, {animation=...}, @ line breaks and {glossary=DISPLAY,GLOSS_KEY}.";
    text.as_bytes().to_vec()
}
