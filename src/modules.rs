//! Plug-n-play part modules: cut-out `Body`/`Stats` snippets dropped into
//! `Modloader/assets/modules/*.seria` are merged into `Libraries/parts.seria` and
//! `Libraries/OL.seria` once at Modloader init, before the game loads its libraries.
//!
//! The merger edits only the text files, validates every brace block first, never replaces an
//! existing OID (so vanilla parts and prior edits win), records every OID it injected in a small
//! manifest and removes those OIDs again when their module file disappears. Writes go through a
//! synced temp file, a backup of the previous library and an atomic rename.

use std::collections::{BTreeMap, BTreeSet};
use std::fs::{self, OpenOptions};
use std::path::{Path, PathBuf};

const MODULES_DIR: &str = "Modloader/assets/modules";
const MANIFEST_PATH: &str = "Modloader/assets/.exted_modules_manifest.tsv";
const MANIFEST_TMP_PATH: &str = "Modloader/assets/.exted_modules_manifest.tsv.tmp";
const PARTS_PATH: &str = "Libraries/parts.seria";
const PARTS_TMP_PATH: &str = "Libraries/parts.seria.exted_modules_tmp";
const PARTS_BACKUP_PATH: &str = "Libraries/parts.seria.exted_modules.bak";
const OL_PATH: &str = "Libraries/OL.seria";
const OL_TMP_PATH: &str = "Libraries/OL.seria.exted_modules_tmp";
const OL_BACKUP_PATH: &str = "Libraries/OL.seria.exted_modules.bak";

const CLASS_BODY: &str = "Body";
const CLASS_STATS: &str = "Stats";
const PARTS_MARKER_KEY: &str = "m_children";
const OL_MARKER_KEY: &str = "m_stats";
const DEFAULT_BODY_CODE: &str = "15";
const DEFAULT_STATS_CODE: &str = "2051";

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) enum LibraryKind {
    Parts,
    Ol,
}

impl LibraryKind {
    fn as_manifest(self) -> &'static str {
        match self {
            Self::Parts => "parts",
            Self::Ol => "ol",
        }
    }

    fn from_manifest(text: &str) -> Option<Self> {
        match text {
            "parts" => Some(Self::Parts),
            "ol" => Some(Self::Ol),
            _ => None,
        }
    }

    fn from_classname(classname: &str) -> Option<Self> {
        match classname {
            CLASS_BODY => Some(Self::Parts),
            CLASS_STATS => Some(Self::Ol),
            _ => None,
        }
    }

    fn child_class(self) -> &'static str {
        match self {
            Self::Parts => CLASS_BODY,
            Self::Ol => CLASS_STATS,
        }
    }

    fn marker_key(self) -> &'static str {
        match self {
            Self::Parts => PARTS_MARKER_KEY,
            Self::Ol => OL_MARKER_KEY,
        }
    }

    fn default_code(self) -> &'static str {
        match self {
            Self::Parts => DEFAULT_BODY_CODE,
            Self::Ol => DEFAULT_STATS_CODE,
        }
    }

    fn library_paths(self) -> (&'static str, &'static str, &'static str) {
        match self {
            Self::Parts => (PARTS_PATH, PARTS_TMP_PATH, PARTS_BACKUP_PATH),
            Self::Ol => (OL_PATH, OL_TMP_PATH, OL_BACKUP_PATH),
        }
    }
}

/// One top-level `Body`/`Stats` block from a module file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ModuleBlock {
    pub(crate) kind: LibraryKind,
    pub(crate) oid: String,
    code: Option<String>,
    /// Module file relative to `Modloader/assets/modules/`.
    pub(crate) module: String,
    /// Normalized lines from `{` through the matching `}` inclusive.
    pub(crate) lines: Vec<String>,
}

impl ModuleBlock {
    fn marker_line(&self) -> String {
        let code = self
            .code
            .as_deref()
            .filter(|code| !code.is_empty())
            .unwrap_or_else(|| self.kind.default_code());
        format!("{}={code}", self.kind.marker_key())
    }
}

/// Direct child of a serialized library root.
#[derive(Clone, Debug, PartialEq, Eq)]
struct LibraryChild {
    classname: String,
    oid: Option<String>,
    /// First line to remove for this child (its preceding marker field when present).
    range_start: usize,
    /// Line of the closing `}` (inclusive).
    end: usize,
}

/// Parsed library text with root braces and direct children.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct LibraryDoc {
    lines: Vec<String>,
    root_close: usize,
    children: Vec<LibraryChild>,
}

/// One manifest row for an OID injected by this merger.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct ManifestEntry {
    kind: LibraryKind,
    oid: String,
    module: String,
}

impl ManifestEntry {
    fn to_line(&self) -> String {
        format!("{}\t{}\t{}", self.kind.as_manifest(), self.oid, self.module)
    }
}

fn split_lines(text: &str) -> Vec<String> {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let normalized = text.replace("\r\n", "\n").replace('\r', "\n");
    let mut lines: Vec<String> = normalized.split('\n').map(str::to_string).collect();
    while lines.last().is_some_and(|line| line.is_empty()) {
        lines.pop();
    }
    lines
}

fn trimmed(line: &str) -> &str {
    line.trim()
}

fn split_key_value(line: &str) -> Option<(&str, &str)> {
    let line = line.trim();
    if line.is_empty() || line == "{" || line == "}" {
        return None;
    }
    let (key, value) = line.split_once('=')?;
    (!key.is_empty()).then_some((key, value))
}

/// Finds the index of the `}` matching the `{` at `start`.
fn find_block_end(lines: &[String], start: usize) -> Option<usize> {
    if lines.get(start).map(|line| trimmed(line)) != Some("{") {
        return None;
    }
    let mut depth = 0_usize;
    for (index, line) in lines.iter().enumerate().skip(start) {
        match trimmed(line) {
            "{" => depth += 1,
            "}" => {
                depth = depth.checked_sub(1)?;
                if depth == 0 {
                    return Some(index);
                }
            }
            _ => {}
        }
    }
    None
}

/// Direct fields of a block, ignoring nested child blocks.
fn block_meta(
    lines: &[String],
    start: usize,
    end: usize,
) -> Result<(Option<String>, Option<String>, Option<String>), String> {
    let mut classname = None;
    let mut oid = None;
    let mut code = None;
    let mut index = start + 1;
    while index < end {
        let line = trimmed(&lines[index]);
        if line == "{" {
            let child_end = find_block_end(lines, index)
                .ok_or_else(|| format!("unterminated nested block at line {}", index + 1))?;
            index = child_end + 1;
            continue;
        }
        if let Some((key, value)) = split_key_value(line) {
            match key {
                "m_classname" if classname.is_none() => classname = Some(value.to_string()),
                "m_oid" if oid.is_none() => oid = Some(value.to_string()),
                "m_code" if code.is_none() => code = Some(value.to_string()),
                _ => {}
            }
        }
        index += 1;
    }
    Ok((classname, oid, code))
}

fn normalized_block(lines: &[String], start: usize, end: usize) -> Vec<String> {
    lines[start..=end]
        .iter()
        .map(|line| trimmed(line).to_string())
        .collect()
}

/// Extracts all `Body` and `Stats` blocks from a module/cutout text (or a full library export).
pub(crate) fn parse_module_text(text: &str) -> Result<Vec<ModuleBlock>, String> {
    let lines: Vec<String> = split_lines(text)
        .into_iter()
        .map(|line| trimmed(&line).to_string())
        .collect();
    let mut blocks = Vec::new();
    scan_sequence(&lines, 0, lines.len(), &mut blocks)?;
    if blocks.is_empty() {
        return Err("no Body or Stats blocks found".to_string());
    }
    // Drop duplicate (kind, oid) entries inside one module, keeping the first.
    let mut seen = BTreeSet::new();
    blocks.retain(|block| seen.insert((block.kind, block.oid.clone())));
    Ok(blocks)
}

fn scan_sequence(
    lines: &[String],
    from: usize,
    to: usize,
    blocks: &mut Vec<ModuleBlock>,
) -> Result<(), String> {
    let mut index = from;
    while index < to {
        let line = trimmed(&lines[index]);
        if line.is_empty() {
            index += 1;
            continue;
        }
        if line == "}" {
            return Err(format!("unmatched closing brace at line {}", index + 1));
        }
        if line != "{" {
            index += 1;
            continue;
        }
        let end = find_block_end(lines, index)
            .ok_or_else(|| format!("unterminated block starting at line {}", index + 1))?;
        if end >= to {
            return Err(format!(
                "block starting at line {} runs past its parent",
                index + 1
            ));
        }
        let (classname, oid, code) = block_meta(lines, index, end)?;
        match classname.as_deref().and_then(LibraryKind::from_classname) {
            Some(kind) => {
                let oid = oid.filter(|oid| !oid.is_empty()).ok_or_else(|| {
                    format!("{} block without m_oid", classname.as_deref().unwrap_or(""))
                })?;
                blocks.push(ModuleBlock {
                    kind,
                    oid,
                    code,
                    module: String::new(),
                    lines: normalized_block(lines, index, end),
                });
            }
            None => {
                // Wrapper (Node / ObjectsLibrary / unknown) - scan its direct children.
                scan_sequence(lines, index + 1, end, blocks)?;
            }
        }
        index = end + 1;
    }
    Ok(())
}

/// Parses one library file; fails on bad braces or a missing root.
pub(crate) fn parse_library_text(text: &str) -> Result<LibraryDoc, String> {
    let lines = split_lines(text);
    let root_open = lines
        .iter()
        .position(|line| !trimmed(line).is_empty())
        .ok_or_else(|| "file is empty".to_string())?;
    if trimmed(&lines[root_open]) != "{" {
        return Err(format!(
            "first non-empty line {} is not '{{'",
            root_open + 1
        ));
    }
    let root_close =
        find_block_end(&lines, root_open).ok_or_else(|| "unterminated root block".to_string())?;
    if lines
        .iter()
        .skip(root_close + 1)
        .any(|line| !trimmed(line).is_empty())
    {
        return Err("content follows the root block".to_string());
    }

    let mut children = Vec::new();
    let mut index = root_open + 1;
    while index < root_close {
        let line = trimmed(&lines[index]);
        if line == "{" {
            let end = find_block_end(&lines, index)
                .ok_or_else(|| format!("unterminated child block at line {}", index + 1))?;
            let (classname, oid, _) = block_meta(&lines, index, end)?;
            let classname = classname.unwrap_or_default();
            let range_start =
                if index > root_open + 1 && split_key_value(trimmed(&lines[index - 1])).is_some() {
                    index - 1
                } else {
                    index
                };
            children.push(LibraryChild {
                classname,
                oid,
                range_start,
                end,
            });
            index = end + 1;
        } else {
            index += 1;
        }
    }
    Ok(LibraryDoc {
        lines,
        root_close,
        children,
    })
}

impl LibraryDoc {
    /// OIDs of direct children of the expected class.
    fn oids(&self, kind: LibraryKind) -> BTreeSet<String> {
        let expected = kind.child_class();
        self.children
            .iter()
            .filter(|child| child.classname == expected)
            .filter_map(|child| child.oid.clone())
            .collect()
    }

    /// Returns the edited text with `remove` blocks removed and `add` blocks appended to the root.
    fn edited_text(
        &self,
        kind: LibraryKind,
        remove: &BTreeSet<String>,
        add: &[&ModuleBlock],
    ) -> String {
        let expected = kind.child_class();
        let mut keep = vec![true; self.lines.len()];
        for child in &self.children {
            if child.classname == expected
                && child.oid.as_ref().is_some_and(|oid| remove.contains(oid))
            {
                let start = child.range_start.min(self.lines.len());
                let end = (child.end + 1).min(self.lines.len());
                for slot in keep.iter_mut().take(end).skip(start) {
                    *slot = false;
                }
            }
        }
        let mut lines: Vec<String> = self
            .lines
            .iter()
            .enumerate()
            .filter(|(index, _)| keep[*index])
            .map(|(_, line)| line.clone())
            .collect();

        if !add.is_empty() {
            let root_close = lines
                .iter()
                .rposition(|line| trimmed(line) == "}")
                .unwrap_or(self.root_close.min(lines.len()));
            let mut inserted = Vec::new();
            for block in add {
                inserted.push(block.marker_line());
                inserted.extend(block.lines.iter().cloned());
            }
            lines.splice(root_close..root_close, inserted);
        }
        let mut text = lines.join("\r\n");
        text.push_str("\r\n");
        text
    }
}

fn parse_manifest(text: &str) -> Vec<ManifestEntry> {
    let mut entries = Vec::new();
    for (index, raw) in split_lines(text).iter().enumerate() {
        let line = trimmed(raw);
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let mut parts = line.splitn(3, '\t');
        let kind_text = parts.next().unwrap_or("");
        let oid = parts.next().unwrap_or("").trim();
        let module = parts.next().unwrap_or("").trim();
        let Some(kind) = LibraryKind::from_manifest(kind_text) else {
            log::warn!(
                "hf_extended_editor: modules manifest line {} has unknown library '{kind_text}'; ignored",
                index + 1
            );
            continue;
        };
        if oid.is_empty() {
            log::warn!(
                "hf_extended_editor: modules manifest line {} has an empty OID; ignored",
                index + 1
            );
            continue;
        }
        entries.push(ManifestEntry {
            kind,
            oid: oid.to_string(),
            module: module.to_string(),
        });
    }
    entries.sort();
    entries.dedup();
    entries
}

fn collect_module_files(root: &Path, dir: &Path, paths: &mut Vec<(String, PathBuf)>) {
    let read_dir = match fs::read_dir(dir) {
        Ok(read_dir) => read_dir,
        Err(error) => {
            if dir == root {
                log::debug!(
                    "hf_extended_editor: modules folder {} is absent or unreadable: {error}",
                    root.display()
                );
            } else {
                log::warn!("hf_extended_editor: cannot read {}: {error}", dir.display());
            }
            return;
        }
    };
    for entry in read_dir {
        let entry = match entry {
            Ok(entry) => entry,
            Err(error) => {
                log::warn!(
                    "hf_extended_editor: cannot read an entry in {}: {error}",
                    dir.display()
                );
                continue;
            }
        };
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().into_owned();
        if name.starts_with('.') {
            continue;
        }
        let file_type = match entry.file_type() {
            Ok(file_type) => file_type,
            Err(error) => {
                log::warn!(
                    "hf_extended_editor: cannot inspect {}: {error}",
                    path.display()
                );
                continue;
            }
        };
        if file_type.is_dir() {
            collect_module_files(root, &path, paths);
        } else if file_type.is_file()
            && path
                .extension()
                .is_some_and(|extension| extension.eq_ignore_ascii_case("seria"))
        {
            let relative = path
                .strip_prefix(root)
                .unwrap_or(&path)
                .to_string_lossy()
                .replace('\\', "/");
            paths.push((relative, path));
        }
    }
}

fn module_files() -> Vec<(String, PathBuf)> {
    let root = PathBuf::from(MODULES_DIR);
    let mut paths = Vec::new();
    if root.is_dir() {
        collect_module_files(&root, &root, &mut paths);
    }
    paths.sort_by(|left, right| left.0.to_lowercase().cmp(&right.0.to_lowercase()));
    paths
}

/// Reads all module files, returning first-provider maps for both libraries.
fn load_modules() -> (
    BTreeMap<String, ModuleBlock>,
    BTreeMap<String, ModuleBlock>,
    usize,
    usize,
) {
    let files = module_files();
    let mut parts = BTreeMap::new();
    let mut ol = BTreeMap::new();
    let mut loaded_blocks = 0_usize;

    for (relative, path) in &files {
        let bytes = match fs::read(path) {
            Ok(bytes) => bytes,
            Err(error) => {
                log::error!(
                    "hf_extended_editor: module {relative} could not be read: {error}; skipped"
                );
                continue;
            }
        };
        let text = match String::from_utf8(bytes) {
            Ok(text) => text,
            Err(error) => {
                log::error!(
                    "hf_extended_editor: module {relative} is not valid UTF-8: {error}; skipped"
                );
                continue;
            }
        };
        let blocks = match parse_module_text(&text) {
            Ok(blocks) => blocks,
            Err(error) => {
                log::error!("hf_extended_editor: module {relative} rejected: {error}; skipped");
                continue;
            }
        };
        loaded_blocks += blocks.len();
        let mut in_file = BTreeSet::new();
        for mut block in blocks {
            block.module = relative.clone();
            if !in_file.insert((block.kind, block.oid.clone())) {
                log::warn!(
                    "hf_extended_editor: module {relative} repeats {} OID {}; later copy ignored",
                    block.kind.as_manifest(),
                    block.oid
                );
                continue;
            }
            let target = match block.kind {
                LibraryKind::Parts => &mut parts,
                LibraryKind::Ol => &mut ol,
            };
            if target.contains_key(&block.oid) {
                log::warn!(
                    "hf_extended_editor: module {relative} provides {} OID {} already provided by an earlier module; ignored",
                    block.kind.as_manifest(),
                    block.oid
                );
                continue;
            }
            log::info!(
                "hf_extended_editor: module {relative}: found {} oid={} ({} line(s))",
                block.kind.as_manifest(),
                block.oid,
                block.lines.len()
            );
            let oid = block.oid.clone();
            target.insert(oid, block);
        }
    }
    (parts, ol, loaded_blocks, files.len())
}

fn write_atomic(
    path: &Path,
    tmp: &Path,
    backup: Option<&Path>,
    bytes: &[u8],
) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            let _ = fs::create_dir_all(parent);
        }
    }
    fs::write(tmp, bytes).map_err(|error| format!("cannot write {}: {error}", tmp.display()))?;
    if let Ok(file) = OpenOptions::new().write(true).open(tmp) {
        let _ = file.sync_all();
    }
    if let Some(backup) = backup {
        if path.is_file() {
            fs::copy(path, backup).map_err(|error| {
                let _ = fs::remove_file(tmp);
                format!(
                    "cannot back up {} to {}: {error}",
                    path.display(),
                    backup.display()
                )
            })?;
        }
    }
    fs::rename(tmp, path).map_err(|error| {
        let _ = fs::remove_file(tmp);
        format!(
            "cannot replace {} with {}: {error}",
            path.display(),
            tmp.display()
        )
    })?;
    Ok(())
}

fn merge_library(
    kind: LibraryKind,
    providers: &BTreeMap<String, ModuleBlock>,
    manifest: &[ManifestEntry],
    manifest_out: &mut BTreeMap<String, String>,
) -> Result<BTreeSet<String>, String> {
    let (path, tmp, backup) = kind.library_paths();
    let path = Path::new(path);
    let tmp = Path::new(tmp);
    let backup = Path::new(backup);
    if !path.is_file() {
        if !providers.is_empty() {
            log::warn!(
                "hf_extended_editor: {} is missing; {} module entries were not merged",
                path.display(),
                providers.len()
            );
        }
        return Ok(BTreeSet::new());
    }
    let bytes =
        fs::read(path).map_err(|error| format!("cannot read {}: {error}", path.display()))?;
    let text = String::from_utf8(bytes)
        .map_err(|error| format!("{} is not valid UTF-8: {error}", path.display()))?;
    let doc = parse_library_text(&text)
        .map_err(|error| format!("{} could not be parsed: {error}", path.display()))?;

    let existing = doc.oids(kind);
    let provider_oids: BTreeSet<String> = providers.keys().cloned().collect();

    // Manifest entries for this library whose module no longer provides the OID.
    let stale: BTreeSet<String> = manifest
        .iter()
        .filter(|entry| entry.kind == kind && !provider_oids.contains(&entry.oid))
        .map(|entry| entry.oid.clone())
        .collect();
    let remove: BTreeSet<String> = stale
        .iter()
        .filter(|oid| existing.contains(*oid))
        .cloned()
        .collect();

    // Keep manifest entries whose module still provides the OID.
    let owned_before: BTreeSet<String> = manifest
        .iter()
        .filter(|entry| entry.kind == kind && provider_oids.contains(&entry.oid))
        .map(|entry| entry.oid.clone())
        .collect();
    for entry in manifest
        .iter()
        .filter(|entry| entry.kind == kind && provider_oids.contains(&entry.oid))
    {
        manifest_out.insert(entry.oid.clone(), entry.module.clone());
    }

    let mut additions: Vec<&ModuleBlock> = Vec::new();
    for (oid, block) in providers {
        if existing.contains(oid) {
            if owned_before.contains(oid) {
                manifest_out.insert(oid.clone(), block.module.clone());
            } else {
                log::warn!(
                    "hf_extended_editor: module {} OID {oid} already exists in {}; skipped (existing entry wins)",
                    kind.as_manifest(),
                    path.display()
                );
            }
            continue;
        }
        additions.push(block);
        manifest_out.insert(oid.clone(), block.module.clone());
    }

    let mut final_oids = existing.clone();
    for oid in &remove {
        final_oids.remove(oid);
    }
    for block in &additions {
        final_oids.insert(block.oid.clone());
    }

    if !remove.is_empty() || !additions.is_empty() {
        let new_text = doc.edited_text(kind, &remove, &additions);
        write_atomic(path, tmp, Some(backup), new_text.as_bytes())?;
        if !remove.is_empty() {
            log::info!(
                "hf_extended_editor: {}: removed {} stale module OID(s): {}",
                path.display(),
                remove.len(),
                remove.iter().cloned().collect::<Vec<_>>().join(", ")
            );
        }
        if !additions.is_empty() {
            log::info!(
                "hf_extended_editor: {}: merged {} module OID(s): {} (backup {})",
                path.display(),
                additions.len(),
                additions
                    .iter()
                    .map(|block| block.oid.as_str())
                    .collect::<Vec<_>>()
                    .join(", "),
                backup.display()
            );
        }
    } else if !stale.is_empty() {
        log::info!(
            "hf_extended_editor: {}: nothing to write (stale manifest OID(s) already absent: {})",
            path.display(),
            stale.iter().cloned().collect::<Vec<_>>().join(", ")
        );
    }
    Ok(final_oids)
}

fn manifest_text(parts: &BTreeMap<String, String>, ol: &BTreeMap<String, String>) -> String {
    let mut entries = Vec::new();
    for (oid, module) in parts {
        entries.push(ManifestEntry {
            kind: LibraryKind::Parts,
            oid: oid.clone(),
            module: module.clone(),
        });
    }
    for (oid, module) in ol {
        entries.push(ManifestEntry {
            kind: LibraryKind::Ol,
            oid: oid.clone(),
            module: module.clone(),
        });
    }
    entries.sort();
    let mut text = String::new();
    for entry in entries {
        text.push_str(&entry.to_line());
        text.push_str("\r\n");
    }
    text
}

/// Merges modules into the libraries once at startup; never panics into Modloader.
pub(crate) fn merge_on_startup() {
    if std::panic::catch_unwind(merge_on_startup_inner).is_err() {
        log::error!("hf_extended_editor: part module merge panicked; libraries left as they were");
    }
}

fn merge_on_startup_inner() {
    let (parts_providers, ol_providers, loaded_blocks, file_count) = load_modules();
    let manifest_path = Path::new(MANIFEST_PATH);
    let old_manifest_text = fs::read_to_string(manifest_path).ok();
    let manifest = old_manifest_text
        .as_deref()
        .map(parse_manifest)
        .unwrap_or_default();

    if file_count == 0 && manifest.is_empty() {
        log::info!(
            "hf_extended_editor: part modules: folder {MODULES_DIR} has no .seria files; nothing to merge"
        );
        return;
    }
    log::info!(
        "hf_extended_editor: part modules: {file_count} file(s), {loaded_blocks} block(s), {} unique provider OID(s), {} manifest entr(ies)",
        parts_providers.len() + ol_providers.len(),
        manifest.len()
    );

    let mut parts_manifest = BTreeMap::new();
    let mut ol_manifest = BTreeMap::new();
    let parts_oids = match merge_library(
        LibraryKind::Parts,
        &parts_providers,
        &manifest,
        &mut parts_manifest,
    ) {
        Ok(oids) => Some(oids),
        Err(error) => {
            log::error!("hf_extended_editor: part module merge into parts library failed: {error}");
            for entry in manifest
                .iter()
                .filter(|entry| entry.kind == LibraryKind::Parts)
            {
                parts_manifest.insert(entry.oid.clone(), entry.module.clone());
            }
            None
        }
    };
    let ol_oids = match merge_library(LibraryKind::Ol, &ol_providers, &manifest, &mut ol_manifest) {
        Ok(oids) => Some(oids),
        Err(error) => {
            log::error!("hf_extended_editor: part module merge into OL library failed: {error}");
            for entry in manifest
                .iter()
                .filter(|entry| entry.kind == LibraryKind::Ol)
            {
                ol_manifest.insert(entry.oid.clone(), entry.module.clone());
            }
            None
        }
    };

    // Warn about a Body without matching Stats (or vice versa) after the planned merge.
    if let (Some(parts_oids), Some(ol_oids)) = (&parts_oids, &ol_oids) {
        for oid in parts_providers.keys() {
            if !ol_oids.contains(oid) {
                log::warn!(
                    "hf_extended_editor: module part oid={oid} has a Body but no matching OL Stats record"
                );
            }
        }
        for oid in ol_providers.keys() {
            if !parts_oids.contains(oid) {
                log::warn!(
                    "hf_extended_editor: module part oid={oid} has an OL Stats record but no matching Body"
                );
            }
        }
    }

    let new_manifest = manifest_text(&parts_manifest, &ol_manifest);
    let old_text = old_manifest_text.as_deref().unwrap_or("");
    if new_manifest != old_text {
        if new_manifest.is_empty() {
            if let Err(error) = fs::remove_file(manifest_path) {
                if error.kind() != std::io::ErrorKind::NotFound {
                    log::error!(
                        "hf_extended_editor: cannot remove module manifest {}: {error}",
                        manifest_path.display()
                    );
                }
            } else {
                log::info!("hf_extended_editor: module manifest cleared (no injected OIDs remain)");
            }
        } else if let Err(error) = write_atomic(
            manifest_path,
            Path::new(MANIFEST_TMP_PATH),
            None,
            new_manifest.as_bytes(),
        ) {
            log::error!(
                "hf_extended_editor: cannot write module manifest: {error}; libraries were written but stale entries may be skipped next run"
            );
        } else {
            log::info!(
                "hf_extended_editor: module manifest updated at {} ({} entr(ies))",
                manifest_path.display(),
                new_manifest.lines().count()
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const BODY_SAMPLE: &str = "m_children=15\n{\nm_classname=Body\nm_code=15\nm_id=42\nm_oid=MOD_TEST_PART\nm_density=1\n}\n";
    const STATS_SAMPLE: &str =
        "m_stats=2051\n{\nm_classname=Stats\nm_code=2051\nm_oid=MOD_TEST_PART\nm_price=100\n}\n";
    const PARTS_LIB: &str = "{\nm_classname=Node\nm_code=7\nm_id=1\nm_name=EDITOR_LIBRARY\nm_state=2\nm_children=15\n{\nm_classname=Body\nm_code=15\nm_id=2\nm_master_id=1\nm_oid=VANILLA_A\n}\n}\n";
    const OL_LIB: &str = "{\nm_classname=ObjectsLibrary\nm_code=2051\nm_stats=2051\n{\nm_classname=Stats\nm_code=2051\nm_oid=VANILLA_A\nm_price=10\n}\n}\n";

    #[test]
    fn parses_cutout_blocks_and_full_library_exports() {
        let cutout = format!("{BODY_SAMPLE}{STATS_SAMPLE}");
        let blocks = parse_module_text(&cutout).unwrap();
        assert_eq!(blocks.len(), 2);
        assert_eq!(blocks[0].kind, LibraryKind::Parts);
        assert_eq!(blocks[0].oid, "MOD_TEST_PART");
        assert_eq!(blocks[1].kind, LibraryKind::Ol);
        assert!(blocks[0].lines.starts_with(&["{".to_string()]));

        let full_parts = PARTS_LIB.replace("VANILLA_A", "FULL_PART");
        let blocks = parse_module_text(&full_parts).unwrap();
        assert_eq!(blocks.len(), 1);
        assert_eq!(blocks[0].kind, LibraryKind::Parts);
        assert_eq!(blocks[0].oid, "FULL_PART");

        let full_ol = OL_LIB.replace("VANILLA_A", "FULL_STATS");
        let blocks = parse_module_text(&full_ol).unwrap();
        assert_eq!(blocks.len(), 1);
        assert_eq!(blocks[0].kind, LibraryKind::Ol);
        assert_eq!(blocks[0].oid, "FULL_STATS");
    }

    #[test]
    fn rejects_unterminated_or_oidless_modules() {
        assert!(parse_module_text("{\nm_classname=Body\nm_oid=X\n").is_err());
        assert!(parse_module_text("{\nm_classname=Body\nm_id=1\n}\n").is_err());
        assert!(parse_module_text("{\nm_classname=Sprite\nm_code=1\n}\n").is_err());
        assert!(parse_module_text("}\n").is_err());
    }

    #[test]
    fn merge_appends_blocks_before_root_close_and_removes_them_again() {
        let doc = parse_library_text(PARTS_LIB).unwrap();
        let blocks = parse_module_text(BODY_SAMPLE).unwrap();
        let add = vec![&blocks[0]];
        let merged = doc.edited_text(LibraryKind::Parts, &BTreeSet::new(), &add);
        assert_eq!(merged.matches("m_classname=Body").count(), 2);
        assert!(merged.contains(
            "m_children=15\r\n{\r\nm_classname=Body\r\nm_code=15\r\nm_id=42\r\nm_oid=MOD_TEST_PART"
        ));
        assert!(merged.ends_with("}\r\n"));

        let doc2 = parse_library_text(&merged).unwrap();
        assert_eq!(doc2.oids(LibraryKind::Parts).len(), 2);
        let mut remove = BTreeSet::new();
        remove.insert("MOD_TEST_PART".to_string());
        let restored = doc2.edited_text(LibraryKind::Parts, &remove, &[]);
        assert!(!restored.contains("MOD_TEST_PART"));
        assert_eq!(
            parse_library_text(&restored)
                .unwrap()
                .oids(LibraryKind::Parts)
                .len(),
            1
        );
        assert!(restored.contains("VANILLA_A"));
    }

    #[test]
    fn ol_merge_uses_the_stats_marker() {
        let doc = parse_library_text(OL_LIB).unwrap();
        let blocks = parse_module_text(STATS_SAMPLE).unwrap();
        let merged = doc.edited_text(LibraryKind::Ol, &BTreeSet::new(), &[&blocks[0]]);
        assert!(merged.contains(
            "m_stats=2051\r\n{\r\nm_classname=Stats\r\nm_code=2051\r\nm_oid=MOD_TEST_PART"
        ));
        assert_eq!(
            parse_library_text(&merged)
                .unwrap()
                .oids(LibraryKind::Ol)
                .len(),
            2
        );
    }

    #[test]
    fn manifest_round_trips_and_ignores_bad_lines() {
        let text = "# comment\r\nparts\tA_PART\tmods/a.seria\r\nol\tB_STATS\tmods/b.seria\r\nbad\tthing\r\n\r\n";
        let entries = parse_manifest(text);
        assert_eq!(entries.len(), 2);
        assert_eq!(entries[0].kind, LibraryKind::Parts);
        assert_eq!(entries[1].oid, "B_STATS");
        let mut parts = BTreeMap::new();
        let mut ol = BTreeMap::new();
        parts.insert("A_PART".to_string(), "mods/a.seria".to_string());
        ol.insert("B_STATS".to_string(), "mods/b.seria".to_string());
        assert_eq!(
            manifest_text(&parts, &ol),
            "parts\tA_PART\tmods/a.seria\r\nol\tB_STATS\tmods/b.seria\r\n"
        );
    }

    #[test]
    fn bad_library_text_is_rejected_without_touching_the_file() {
        assert!(parse_library_text("m_classname=Node\n}\n").is_err());
        assert!(parse_library_text("{\nm_classname=Node\n").is_err());
        assert!(parse_library_text("{\nm_classname=Node\n}\ntrailing\n").is_err());
    }

    use std::sync::Mutex;
    use std::time::{SystemTime, UNIX_EPOCH};

    static CWD_LOCK: Mutex<()> = Mutex::new(());

    struct CwdGuard(std::path::PathBuf);
    impl Drop for CwdGuard {
        fn drop(&mut self) {
            let _ = std::env::set_current_dir(&self.0);
        }
    }

    #[test]
    fn filesystem_merge_is_idempotent_and_removes_stale_injections() {
        let _lock = CWD_LOCK.lock().unwrap_or_else(|error| error.into_inner());
        let old_cwd = std::env::current_dir().unwrap();
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let root = std::env::temp_dir().join(format!(
            "hf_extended_editor_modules_test_{}_{}",
            std::process::id(),
            stamp
        ));
        fs::create_dir_all(root.join("Libraries")).unwrap();
        fs::create_dir_all(root.join("Modloader/assets/modules")).unwrap();
        fs::write(root.join(PARTS_PATH), PARTS_LIB).unwrap();
        fs::write(root.join(OL_PATH), OL_LIB).unwrap();
        let module = root.join(MODULES_DIR).join("mod_test.seria");
        fs::write(&module, format!("{BODY_SAMPLE}{STATS_SAMPLE}")).unwrap();

        std::env::set_current_dir(&root).unwrap();
        let guard = CwdGuard(old_cwd);
        merge_on_startup();
        let parts1 = fs::read(root.join(PARTS_PATH)).unwrap();
        let parts1_text = String::from_utf8_lossy(&parts1).into_owned();
        assert!(parts1_text.contains("m_oid=MOD_TEST_PART"));
        assert_eq!(parts1_text.matches("m_classname=Body").count(), 2);
        let ol1 = fs::read(root.join(OL_PATH)).unwrap();
        assert!(String::from_utf8_lossy(&ol1).contains("m_oid=MOD_TEST_PART"));
        assert!(root.join(MANIFEST_PATH).is_file());

        // Second run must be a no-op (no duplicate OIDs, identical bytes).
        merge_on_startup();
        assert_eq!(fs::read(root.join(PARTS_PATH)).unwrap(), parts1);
        assert_eq!(fs::read(root.join(OL_PATH)).unwrap(), ol1);

        // Removing the module removes the injected entries and clears the manifest.
        fs::remove_file(&module).unwrap();
        merge_on_startup();
        let parts3 =
            String::from_utf8_lossy(&fs::read(root.join(PARTS_PATH)).unwrap()).into_owned();
        let ol3 = String::from_utf8_lossy(&fs::read(root.join(OL_PATH)).unwrap()).into_owned();
        assert!(!parts3.contains("MOD_TEST_PART"));
        assert!(parts3.contains("VANILLA_A"));
        assert!(!ol3.contains("MOD_TEST_PART"));
        assert!(ol3.contains("VANILLA_A"));
        assert!(!root.join(MANIFEST_PATH).exists());

        drop(guard);
        let _ = fs::remove_dir_all(&root);
    }
}
