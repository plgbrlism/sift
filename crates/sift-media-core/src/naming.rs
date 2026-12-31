use anyhow::Result;
use std::collections::BTreeSet;
use std::fs;
use std::path::Path;
use unicode_normalization::UnicodeNormalization;
use unicode_normalization::char::is_combining_mark;

use crate::paths::RelPath;

pub const FOLDER_NAME_MAX: usize = 100;
pub const FOLDER_NAME_MAX_BYTES: usize = 200;

const RESERVED: &[&str] = &[
    "con", "prn", "aux", "nul", "com1", "com2", "com3", "com4", "com5", "com6", "com7", "com8",
    "com9", "lpt1", "lpt2", "lpt3", "lpt4", "lpt5", "lpt6", "lpt7", "lpt8", "lpt9",
];

pub fn fold(value: &str) -> String {
    value
        .nfc()
        .collect::<String>()
        .to_lowercase()
        .nfc()
        .collect()
}

fn bad_char(c: char) -> bool {
    c.is_control() || matches!(c, '\\' | '/' | ':' | '*' | '?' | '"' | '<' | '>' | '|')
}

fn clean_base(raw: &str) -> String {
    let mut value: String = raw
        .chars()
        .map(|c| if bad_char(c) { '_' } else { c })
        .collect::<String>()
        .nfc()
        .collect();
    value = value
        .trim_start_matches(' ')
        .trim_end_matches(['.', ' '])
        .to_string();
    if value.is_empty() {
        return "_".to_string();
    }
    let stem = value
        .split('.')
        .next()
        .unwrap_or("")
        .trim_end_matches(' ')
        .to_ascii_lowercase();
    if value.starts_with('.') || RESERVED.contains(&stem.as_str()) {
        value.insert(0, '_');
    }
    value
}

fn truncate_name(value: &str, max_cp: usize, max_bytes: usize) -> String {
    let mut out = String::new();
    let mut chars = 0usize;
    for c in value.chars() {
        if chars >= max_cp || out.len() + c.len_utf8() > max_bytes {
            break;
        }
        out.push(c);
        chars += 1;
    }
    while let Some(c) = out.chars().last() {
        if matches!(c, '.' | ' ' | '\u{200c}' | '\u{200d}') || is_combining_mark(c) {
            out.pop();
        } else {
            break;
        }
    }
    out
}

pub fn clean_component(raw: &str) -> String {
    clean_base(raw)
}

pub fn fit_component(raw: &str) -> String {
    let clean = clean_base(raw);
    let cut = truncate_name(&clean, FOLDER_NAME_MAX, FOLDER_NAME_MAX_BYTES);
    if cut.is_empty() {
        "_".into()
    } else {
        clean_base(&cut)
    }
}

pub fn fit_with_prefix(prefix: &str, raw: &str) -> String {
    let raw = raw.trim();
    if raw.trim_end_matches(['.', ' ']).is_empty() {
        return prefix.to_string();
    }
    let clean = clean_base(raw);
    let prefix_cp = prefix.chars().count() + 1;
    let prefix_bytes = prefix.len() + 1;
    if prefix_cp >= FOLDER_NAME_MAX || prefix_bytes >= FOLDER_NAME_MAX_BYTES {
        return prefix.to_string();
    }
    let cut = truncate_name(
        &clean,
        FOLDER_NAME_MAX - prefix_cp,
        FOLDER_NAME_MAX_BYTES - prefix_bytes,
    );
    if cut.is_empty() {
        prefix.to_string()
    } else {
        format!("{prefix} {cut}")
    }
}

pub fn escape_event_name(raw: &str, default: &str) -> String {
    let chosen = if raw.chars().any(char::is_alphanumeric) {
        raw
    } else {
        default
    };
    fit_component(chosen)
}

pub fn short_tag(library_id: &str, source_key: &str) -> String {
    let mut h = blake3::Hasher::new();
    h.update(library_id.as_bytes());
    h.update(b"\0");
    h.update(source_key.as_bytes());
    h.finalize().to_hex()[..8].to_string()
}

pub fn suffixed_name(name: &str, library_id: &str, source_key: &str, attempt: usize) -> String {
    let (stem, ext) = match name.rsplit_once('.') {
        Some((s, e)) if !s.is_empty() => (s, Some(e)),
        _ => (name, None),
    };
    let tag = short_tag(library_id, source_key);
    let suffix = if attempt <= 1 {
        format!("-{tag}")
    } else {
        format!("-{tag}-{attempt}")
    };
    match ext {
        Some(e) => format!("{stem}{suffix}.{e}"),
        None => format!("{stem}{suffix}"),
    }
}

/// A case-folded exact-path collision check, including a different spelling in
/// the same directory on a case-sensitive file system.
pub fn path_collides(abs: &Path) -> bool {
    if fs::symlink_metadata(abs).is_ok() {
        return true;
    }
    let Some(parent) = abs.parent() else {
        return false;
    };
    let Some(name) = abs.file_name().and_then(|n| n.to_str()) else {
        return false;
    };
    let folded = fold(name);
    fs::read_dir(parent).ok().is_some_and(|it| {
        it.filter_map(|e| e.ok())
            .any(|e| e.file_name().to_str().is_some_and(|n| fold(n) == folded))
    })
}

pub fn allocate_flat(
    root: &Path,
    base: &RelPath,
    library_id: &str,
    source_key: &str,
    reserved: &mut BTreeSet<String>,
) -> Result<RelPath> {
    let parent = base.parent();
    let name = base.file_name().to_string();
    for attempt in 0..1000usize {
        let candidate_name = if attempt == 0 {
            name.clone()
        } else {
            suffixed_name(&name, library_id, source_key, attempt)
        };
        let candidate = match &parent {
            Some(p) => p.join(&candidate_name)?,
            None => RelPath::parse(&candidate_name)?,
        };
        if !reserved.contains(&candidate.folded()) && !path_collides(&candidate.to_path(root)) {
            reserved.insert(candidate.folded());
            return Ok(candidate);
        }
    }
    anyhow::bail!("could not allocate destination name for {base}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cleans_reserved_and_bounds() {
        assert_eq!(clean_component(" a/b:c "), "a_b_c");
        assert_eq!(clean_component("CON"), "_CON");
        assert_eq!(clean_component("..."), "_");
        let long = "😀".repeat(120);
        let fitted = fit_component(&long);
        assert!(fitted.chars().count() <= FOLDER_NAME_MAX);
        assert!(fitted.len() <= FOLDER_NAME_MAX_BYTES);
        let day = fit_with_prefix("11-12-2025", &long);
        assert!(day.starts_with("11-12-2025 "));
        assert!(day.chars().count() <= FOLDER_NAME_MAX);
        assert!(day.len() <= FOLDER_NAME_MAX_BYTES);
        assert_eq!(fold("No Date"), "no date");
        assert_eq!(fold("No Date"), fold("no date"));
    }
}
