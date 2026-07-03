use std::fs;
use std::path::Path;

use crate::entity_library::strip_utf8_bom;

pub const ENTITY_LIBRARY_RT_FILE_NAME: &str = "entitylibrary_rt.xml";
pub const MANIFEST_WEAPONS_FILE_ENTRY: &str = r"libraries\Weapons.xml";

const INVALID_ROOT_ERROR: &str = "Ungültiges entitylibrary_rt.xml: Root ist nicht EntityLibraries";
const MISSING_WEAPONS_ENTRY_ERROR: &str =
    "entitylibrary_rt.xml enthält keinen Eintrag für libraries\\Weapons.xml";
const MISSING_USE32BIT_ERROR: &str =
    "entitylibrary_rt.xml: Use32Bit=\"1\" fehlt am Root-Element EntityLibraries";

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EntityLibraryManifestStatus {
    Missing,
    Valid,
    MissingWeaponsEntry,
    Invalid,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EntityLibraryManifestCheck {
    pub status: EntityLibraryManifestStatus,
    pub message: Option<String>,
    pub can_generate: bool,
    pub needs_change: bool,
}

pub fn build_standard_entity_library_rt_xml() -> String {
    format!(
        "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n<EntityLibraries Use32Bit=\"1\">\n\t<EntityLibrary File=\"{}\" />\n</EntityLibraries>",
        MANIFEST_WEAPONS_FILE_ENTRY
    )
}

pub fn check_entity_library_rt_manifest(content: &str) -> EntityLibraryManifestCheck {
    if content.trim().is_empty() {
        return EntityLibraryManifestCheck {
            status: EntityLibraryManifestStatus::Missing,
            message: None,
            can_generate: true,
            needs_change: true,
        };
    }

    let source = strip_utf8_bom(content);
    let Some((tag_name, tag_text)) = find_first_opening_tag(source) else {
        return invalid_check(INVALID_ROOT_ERROR);
    };

    if tag_name != "EntityLibraries" {
        return invalid_check(INVALID_ROOT_ERROR);
    }

    if !has_attribute_value(&tag_text, "Use32Bit", "1") {
        return invalid_check(MISSING_USE32BIT_ERROR);
    }

    let file_entries = collect_entity_library_file_entries(source);
    if file_entries
        .iter()
        .any(|entry| manifest_file_paths_match(entry))
    {
        return EntityLibraryManifestCheck {
            status: EntityLibraryManifestStatus::Valid,
            message: None,
            can_generate: false,
            needs_change: false,
        };
    }

    EntityLibraryManifestCheck {
        status: EntityLibraryManifestStatus::MissingWeaponsEntry,
        message: Some(MISSING_WEAPONS_ENTRY_ERROR.to_string()),
        can_generate: false,
        needs_change: true,
    }
}

pub fn check_workspace_entity_library_rt_manifest(
    workspace_root: &Path,
) -> Result<EntityLibraryManifestCheck, String> {
    let manifest_path = workspace_root.join(ENTITY_LIBRARY_RT_FILE_NAME);
    if !manifest_path.is_file() {
        return Ok(EntityLibraryManifestCheck {
            status: EntityLibraryManifestStatus::Missing,
            message: None,
            can_generate: true,
            needs_change: true,
        });
    }

    let content = fs::read_to_string(&manifest_path).map_err(|err| {
        format!(
            "entitylibrary_rt.xml konnte nicht gelesen werden: {} ({err})",
            manifest_path.display()
        )
    })?;

    Ok(check_entity_library_rt_manifest(&content))
}

pub fn write_standard_entity_library_rt_manifest(target_path: &Path) -> Result<(), String> {
    if let Some(parent) = target_path.parent() {
        fs::create_dir_all(parent).map_err(|err| {
            format!(
                "Manifest-Ordner konnte nicht erstellt werden: {} ({err})",
                parent.display()
            )
        })?;
    }

    fs::write(target_path, build_standard_entity_library_rt_xml()).map_err(|err| {
        format!(
            "entitylibrary_rt.xml konnte nicht geschrieben werden: {} ({err})",
            target_path.display()
        )
    })
}

fn invalid_check(message: &str) -> EntityLibraryManifestCheck {
    EntityLibraryManifestCheck {
        status: EntityLibraryManifestStatus::Invalid,
        message: Some(message.to_string()),
        can_generate: false,
        needs_change: false,
    }
}

fn manifest_file_paths_match(file_path: &str) -> bool {
    normalize_manifest_file_path(file_path) == normalize_manifest_file_path(MANIFEST_WEAPONS_FILE_ENTRY)
}

fn normalize_manifest_file_path(value: &str) -> String {
    value.trim().replace('/', "\\")
}

fn find_first_opening_tag(source: &str) -> Option<(String, String)> {
    let mut cursor = 0usize;
    while let Some(rel) = source[cursor..].find('<') {
        let tag_start = cursor + rel;
        if source[tag_start..].starts_with("<?") {
            let close = source[tag_start..].find("?>")?;
            cursor = tag_start + close + 2;
            continue;
        }
        if source[tag_start..].starts_with("<!--") {
            let close = source[tag_start..].find("-->")?;
            cursor = tag_start + close + 3;
            continue;
        }
        if source[tag_start..].starts_with("</") {
            cursor = tag_start + 1;
            continue;
        }

        let (tag_text, _) = collect_opening_tag(source, tag_start)?;
        let tag_body = tag_text.trim_start_matches('<').trim_end_matches('>').trim();
        if tag_body.starts_with('/') {
            cursor = tag_start + 1;
            continue;
        }

        let tag_name = tag_body
            .split_whitespace()
            .next()
            .unwrap_or_default()
            .trim_end_matches('/')
            .to_string();
        return Some((tag_name, tag_text));
    }

    None
}

fn collect_entity_library_file_entries(source: &str) -> Vec<String> {
    let needle = "<EntityLibrary";
    let mut cursor = 0usize;
    let mut entries = Vec::new();

    while let Some(rel) = source[cursor..].find(needle) {
        let tag_start = cursor + rel;
        if !is_tag_start(source, tag_start) {
            cursor = tag_start + 1;
            continue;
        }

        let Some((tag_text, tag_end)) = collect_opening_tag(source, tag_start) else {
            cursor = tag_start + 1;
            continue;
        };

        if !tag_opens_as(&tag_text, "EntityLibrary") {
            cursor = tag_start + 1;
            continue;
        }

        if let Some(file_path) = attribute_value(&tag_text, "File") {
            entries.push(file_path);
        }

        cursor = tag_end;
    }

    entries
}

fn is_tag_start(source: &str, pos: usize) -> bool {
    if pos == 0 {
        return true;
    }
    let prev = source.as_bytes()[pos - 1];
    prev.is_ascii_whitespace() || prev == b'>'
}

fn tag_opens_as(tag_text: &str, tag_name: &str) -> bool {
    let body = tag_text.trim_start_matches('<').trim_end_matches('>').trim();
    body.starts_with(tag_name)
        && body
            .as_bytes()
            .get(tag_name.len())
            .is_none_or(|ch| ch.is_ascii_whitespace() || *ch == b'>' || *ch == b'/')
}

fn collect_opening_tag(source: &str, start: usize) -> Option<(String, usize)> {
    let tag_end = collect_tag_through_close_angle(source, start)?;
    Some((source[start..tag_end].to_string(), tag_end))
}

fn collect_tag_through_close_angle(source: &str, start: usize) -> Option<usize> {
    if source.get(start..start + 1) != Some("<") {
        return None;
    }

    let mut in_quotes = false;
    let mut quote_char = '"';
    let mut i = start + 1;

    while i < source.len() {
        let ch = source[i..].chars().next()?;
        if in_quotes {
            if ch == quote_char {
                in_quotes = false;
            }
            i += ch.len_utf8();
            continue;
        }

        match ch {
            '"' | '\'' => {
                in_quotes = true;
                quote_char = ch;
            }
            '>' => return Some(i + ch.len_utf8()),
            _ => {}
        }

        i += ch.len_utf8();
    }

    None
}

fn has_attribute_value(tag_text: &str, attr_name: &str, expected_value: &str) -> bool {
    attribute_value(tag_text, attr_name).is_some_and(|value| value == expected_value)
}

fn attribute_value(tag_text: &str, attr_name: &str) -> Option<String> {
    let body = tag_text.trim_start_matches('<').trim_end_matches('>').trim();
    let attr_needle = format!("{attr_name}=");
    let mut cursor = 0usize;

    while let Some(rel) = body[cursor..].find(&attr_needle) {
        let value_start = cursor + rel + attr_needle.len();
        let quote = body.as_bytes().get(value_start).copied()?;
        if quote != b'"' && quote != b'\'' {
            cursor = value_start;
            continue;
        }

        let quote_char = quote as char;
        let mut i = value_start + 1;
        let mut value = String::new();
        while i < body.len() {
            let ch = body[i..].chars().next()?;
            if ch == quote_char {
                return Some(value);
            }
            value.push(ch);
            i += ch.len_utf8();
        }
        return None;
    }

    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::path::PathBuf;
    use std::time::{SystemTime, UNIX_EPOCH};

    const VALID_MANIFEST: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<EntityLibraries Use32Bit="1">
	<EntityLibrary File="libraries\Weapons.xml" />
</EntityLibraries>"#;

    #[test]
    fn build_standard_manifest_matches_expected_content() {
        assert_eq!(build_standard_entity_library_rt_xml(), VALID_MANIFEST);
    }

    #[test]
    fn recognizes_valid_manifest() {
        let check = check_entity_library_rt_manifest(VALID_MANIFEST);
        assert_eq!(check.status, EntityLibraryManifestStatus::Valid);
        assert!(check.message.is_none());
        assert!(!check.can_generate);
        assert!(!check.needs_change);
    }

    #[test]
    fn recognizes_manifest_without_weapons_entry() {
        let content = r#"<?xml version="1.0" encoding="utf-8"?>
<EntityLibraries Use32Bit="1">
	<EntityLibrary File="libraries\Other.xml" />
</EntityLibraries>"#;

        let check = check_entity_library_rt_manifest(content);
        assert_eq!(check.status, EntityLibraryManifestStatus::MissingWeaponsEntry);
        assert_eq!(
            check.message.as_deref(),
            Some(MISSING_WEAPONS_ENTRY_ERROR)
        );
        assert!(!check.can_generate);
        assert!(check.needs_change);
    }

    #[test]
    fn recognizes_invalid_root() {
        let content = r#"<?xml version="1.0" encoding="utf-8"?>
<EntityLibrary>
	<EntityLibrary File="libraries\Weapons.xml" />
</EntityLibrary>"#;

        let check = check_entity_library_rt_manifest(content);
        assert_eq!(check.status, EntityLibraryManifestStatus::Invalid);
        assert_eq!(check.message.as_deref(), Some(INVALID_ROOT_ERROR));
        assert!(!check.can_generate);
        assert!(!check.needs_change);
    }

    #[test]
    fn missing_workspace_manifest_is_reported() {
        let workspace = unique_temp_dir("entity-manifest-missing");
        fs::create_dir_all(&workspace).expect("create workspace");

        let check =
            check_workspace_entity_library_rt_manifest(&workspace).expect("workspace check");
        assert_eq!(check.status, EntityLibraryManifestStatus::Missing);
        assert!(check.can_generate);
        assert!(check.needs_change);
    }

    #[test]
    fn accepts_bom_prefixed_valid_manifest() {
        let content = format!("\u{FEFF}{VALID_MANIFEST}");
        let check = check_entity_library_rt_manifest(&content);
        assert_eq!(check.status, EntityLibraryManifestStatus::Valid);
    }

    #[test]
    fn accepts_forward_slash_weapons_entry() {
        let content = r#"<?xml version="1.0" encoding="utf-8"?>
<EntityLibraries Use32Bit="1">
	<EntityLibrary File="libraries/Weapons.xml" />
</EntityLibraries>"#;

        let check = check_entity_library_rt_manifest(content);
        assert_eq!(check.status, EntityLibraryManifestStatus::Valid);
    }

    #[test]
    fn write_standard_manifest_creates_expected_file() {
        let workspace = unique_temp_dir("entity-manifest-write");
        fs::create_dir_all(&workspace).expect("create workspace");
        let target = workspace.join(ENTITY_LIBRARY_RT_FILE_NAME);

        write_standard_entity_library_rt_manifest(&target).expect("write manifest");

        let written = fs::read_to_string(&target).expect("read manifest");
        assert_eq!(written, build_standard_entity_library_rt_xml());
        let check = check_entity_library_rt_manifest(&written);
        assert_eq!(check.status, EntityLibraryManifestStatus::Valid);
    }

    fn unique_temp_dir(prefix: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("clock")
            .as_nanos();
        std::env::temp_dir().join(format!("{prefix}-{nanos}"))
    }
}
