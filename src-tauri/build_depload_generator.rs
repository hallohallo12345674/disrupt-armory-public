//! Build-Zeit-Generator: Weapon-Entity-UIDs aus Weapons.xml → Container aus Voll-Depload.

use std::collections::HashSet;
use std::fs;
use std::path::Path;

const WEAPON_DEPLOAD_REFERENCE_RELATIVE: &str =
    "template_library/entity_depload/weapon_depload_containers.xml";
const FULL_DEPLOAD_FILE_NAME: &str = "windy_city_depload.dat.converted.xml";
const CONTAINER_OPEN_PREFIX: &str = "<CBinaryResourceContainer";

pub fn weapons_xml_path(manifest_dir: &Path) -> std::path::PathBuf {
    manifest_dir
        .join("template_library")
        .join("entity_reference")
        .join("Weapons.xml")
}

pub fn full_depload_path(repo_root: &Path) -> std::path::PathBuf {
    repo_root.join(FULL_DEPLOAD_FILE_NAME)
}

pub fn weapon_depload_reference_path(manifest_dir: &Path) -> std::path::PathBuf {
    manifest_dir.join(WEAPON_DEPLOAD_REFERENCE_RELATIVE)
}

pub fn generate_weapon_depload_reference(manifest_dir: &Path) {
    let repo_root = manifest_dir.parent().expect("repo root");
    let weapons_path = weapons_xml_path(manifest_dir);
    let full_depload_path = full_depload_path(repo_root);
    let output_path = weapon_depload_reference_path(manifest_dir);

    println!("cargo:rerun-if-changed={}", weapons_path.display());
    println!("cargo:rerun-if-changed={}", full_depload_path.display());
    println!(
        "cargo:rerun-if-changed={}",
        manifest_dir.join("build_depload_generator.rs").display()
    );

    if !weapons_path.is_file() {
        panic!(
            "Weapons.xml for depload generator not found: {}",
            weapons_path.display()
        );
    }

    if full_depload_path.is_file() {
        let weapons_xml = fs::read_to_string(&weapons_path)
            .unwrap_or_else(|err| panic!("failed to read {}: {err}", weapons_path.display()));
        let full_depload = fs::read_to_string(&full_depload_path).unwrap_or_else(|err| {
            panic!(
                "failed to read {}: {err}",
                full_depload_path.display()
            )
        });

        let uids = collect_entity_reference_uids(&weapons_xml);
        let depload_ids: Vec<String> = uids
            .iter()
            .filter_map(|uid| spaced_uid_to_depload_id(uid))
            .collect();
        let blocks = extract_container_blocks(&full_depload, &depload_ids);
        let found_ids: HashSet<&str> = blocks
            .iter()
            .filter_map(|(id, _)| Some(id.as_str()))
            .collect();
        let missing: Vec<&String> = depload_ids
            .iter()
            .filter(|id| !found_ids.contains(id.as_str()))
            .collect();

        if !missing.is_empty() {
            eprintln!(
                "cargo:warning=weapon depload generator: {} container(s) not found in full depload (first few: {})",
                missing.len(),
                missing
                    .iter()
                    .take(5)
                    .map(|id| id.as_str())
                    .collect::<Vec<_>>()
                    .join(", ")
            );
        }

        let content = build_weapon_depload_reference_xml(&blocks);
        if let Some(parent) = output_path.parent() {
            fs::create_dir_all(parent).unwrap_or_else(|err| {
                panic!("failed to create {}: {err}", parent.display())
            });
        }
        let wrote = write_file_if_changed(&output_path, &content).unwrap_or_else(|err| {
            panic!(
                "failed to write weapon depload reference {}: {err}",
                output_path.display()
            )
        });

        if wrote {
            eprintln!(
                "cargo:warning=weapon depload reference generated: {} UIDs, {} containers -> {}",
                uids.len(),
                blocks.len(),
                output_path.display()
            );
        }
    } else if !output_path.is_file() {
        panic!(
            "weapon depload reference missing: neither full depload ({}) nor generated reference ({}) found.\n\
             Place {FULL_DEPLOAD_FILE_NAME} in the repo root to generate the reference, or commit {WEAPON_DEPLOAD_REFERENCE_RELATIVE}.",
            full_depload_path.display(),
            output_path.display()
        );
    } else {
        println!("cargo:rerun-if-changed={}", output_path.display());
        eprintln!(
            "cargo:warning=using existing weapon depload reference (full depload not found): {}",
            output_path.display()
        );
    }
}

pub fn collect_entity_reference_uids(weapons_xml: &str) -> Vec<String> {
    let mut seen = HashSet::new();
    let mut uids = Vec::new();
    let mut cursor = 0usize;
    while let Some(rel) = weapons_xml[cursor..].find("<EntityReference") {
        let open = cursor + rel;
        let snippet = &weapons_xml[open..weapons_xml[open..].find('>').map(|i| open + i).unwrap_or(weapons_xml.len())];
        if let Some(uid) = extract_uid_attribute(snippet) {
            let normalized = uid.split_whitespace().collect::<Vec<_>>().join(" ");
            if seen.insert(normalized.clone()) {
                uids.push(normalized);
            }
        }
        cursor = open + 1;
    }
    uids
}

fn extract_uid_attribute(tag_snippet: &str) -> Option<String> {
    let marker = "UID=\"";
    let start = tag_snippet.find(marker)? + marker.len();
    let rest = &tag_snippet[start..];
    let end = rest.find('"')?;
    let value = rest[..end].trim();
    if value.is_empty() {
        None
    } else {
        Some(value.to_string())
    }
}

pub fn spaced_uid_to_depload_id(value: &str) -> Option<String> {
    let parts: Vec<&str> = value.split_whitespace().collect();
    if parts.len() != 4 {
        return None;
    }
    let mut bytes = [0u8; 4];
    for (index, part) in parts.iter().enumerate() {
        if part.len() != 2 {
            return None;
        }
        bytes[index] = u8::from_str_radix(part, 16).ok()?;
    }
    Some(format!(
        "{:02X}{:02X}{:02X}{:02X}",
        bytes[3], bytes[2], bytes[1], bytes[0]
    ))
}

pub fn extract_container_blocks(
    source: &str,
    depload_ids: &[String],
) -> Vec<(String, String)> {
    let wanted: HashSet<&str> = depload_ids.iter().map(String::as_str).collect();
    let index = index_binary_resource_containers(source);
    let mut blocks = Vec::new();
    for entry in index {
        if wanted.contains(entry.container_id.as_str()) {
            blocks.push((
                entry.container_id.clone(),
                source[entry.block_start..entry.block_end].to_string(),
            ));
        }
    }
    blocks.sort_by(|left, right| left.0.cmp(&right.0));
    blocks
}

struct ContainerIndexEntry {
    container_id: String,
    block_start: usize,
    block_end: usize,
}

fn index_binary_resource_containers(source: &str) -> Vec<ContainerIndexEntry> {
    let mut entries = Vec::new();
    let mut cursor = 0usize;

    while let Some(rel) = source[cursor..].find(CONTAINER_OPEN_PREFIX) {
        let open = cursor + rel;
        if !is_tag_start(source, open) {
            cursor = open + 1;
            continue;
        }

        let Some(container_id) = parse_container_id_at_open_tag(source, open) else {
            cursor = open + 1;
            continue;
        };

        let mut depth = 0i32;
        let mut scan = open;
        let block_start = open;

        while scan < source.len() {
            let Some(tag_rel) = source[scan..].find('<') else {
                break;
            };
            let tag_start = scan + tag_rel;
            let Some(tag_end) = find_tag_close_angle(source, tag_start) else {
                break;
            };
            let tag_body = source[tag_start + 1..tag_end].trim();

            if tag_body.starts_with("CBinaryResourceContainer") && !tag_body.starts_with('/') {
                depth += 1;
            } else if tag_body.starts_with("/CBinaryResourceContainer") {
                depth -= 1;
                if depth == 0 {
                    entries.push(ContainerIndexEntry {
                        container_id,
                        block_start,
                        block_end: tag_end,
                    });
                    cursor = tag_end;
                    break;
                }
            }
            scan = tag_end;
        }

        if scan >= source.len() {
            break;
        }
    }

    entries
}

fn is_tag_start(source: &str, index: usize) -> bool {
    if index == 0 {
        return true;
    }
    let before = source.as_bytes().get(index.wrapping_sub(1)).copied();
    !matches!(before, Some(b'/' | b'-') )
}

fn find_tag_close_angle(source: &str, start: usize) -> Option<usize> {
    if source.get(start..start + 1) != Some("<") {
        return None;
    }
    let mut in_quotes = false;
    let mut quote_char = '"';
    let mut i = start + 1;
    while i < source.len() {
        let ch = source[i..].chars().next()?;
        let ch_len = ch.len_utf8();
        if in_quotes {
            if ch == quote_char {
                in_quotes = false;
            }
        } else if ch == '"' || ch == '\'' {
            in_quotes = true;
            quote_char = ch;
        } else if ch == '>' {
            return Some(i + ch_len);
        }
        i += ch_len;
    }
    None
}

fn parse_container_id_at_open_tag(source: &str, open: usize) -> Option<String> {
    let tag_end = find_tag_close_angle(source, open)?;
    let tag = &source[open..tag_end];
    let id_marker = "ID=\"__Unknown\\";
    let start = tag.find(id_marker)? + id_marker.len();
    let rest = &tag[start..];
    let end = rest.find('"')?;
    let hex = rest[..end].trim();
    if hex.len() != 8 || !hex.chars().all(|ch| ch.is_ascii_hexdigit()) {
        return None;
    }
    Some(hex.to_uppercase())
}

pub fn build_weapon_depload_reference_xml(blocks: &[(String, String)]) -> String {
    let mut content = String::from(
        "<?xml version=\"1.0\" encoding=\"utf-8\" standalone=\"yes\"?>\n<root>\n",
    );
    for (_id, block) in blocks {
        content.push_str(block);
        if !block.ends_with('\n') {
            content.push('\n');
        }
    }
    content.push_str("</root>\n");
    content
}

/// Schreibt nur bei Inhaltsänderung — verhindert Cargo/Tauri-Rebuild-Schleifen.
fn write_file_if_changed(path: &Path, content: &str) -> std::io::Result<bool> {
    if path.is_file() {
        let existing = fs::read_to_string(path)?;
        if existing == content {
            return Ok(false);
        }
    }
    fs::write(path, content)?;
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;

    const FIXTURE: &str = r#"<?xml version="1.0" encoding="utf-8" standalone="yes"?>
<root>
  <CBinaryResourceContainer ID="__Unknown\8106BD9F">
    <CPhysResource ID="__Unknown\39019A94" />
    <CArchetypeResource ID="__Unknown\8106BD9F" />
    <CGeometryResource ID="__Unknown\38D29E40" />
  </CBinaryResourceContainer>
  <CBinaryResourceContainer ID="__Unknown\00000001">
    <CTextureResource ID="__Unknown\11111111" />
  </CBinaryResourceContainer>
</root>"#;

    #[test]
    fn spaced_uid_reversal_p9mm() {
        assert_eq!(
            spaced_uid_to_depload_id("9F BD 06 81").as_deref(),
            Some("8106BD9F")
        );
    }

    #[test]
    fn extracts_only_matching_container_not_archetype() {
        let blocks = extract_container_blocks(FIXTURE, &["8106BD9F".to_string()]);
        assert_eq!(blocks.len(), 1);
        assert!(blocks[0].1.contains("<CBinaryResourceContainer ID=\"__Unknown\\8106BD9F\">"));
        assert!(blocks[0].1.contains("<CGeometryResource"));
        assert!(!blocks[0]
            .1
            .starts_with("<CArchetypeResource ID=\"__Unknown\\8106BD9F\""));
    }

    #[test]
    fn ignores_archetype_with_same_id_outside_container_block() {
        let source = r#"<root>
<CArchetypeResource ID="__Unknown\8106BD9F" />
<CBinaryResourceContainer ID="__Unknown\8106BD9F">
<CPhysResource ID="__Unknown\39019A94" />
</CBinaryResourceContainer>
</root>"#;
        let blocks = extract_container_blocks(source, &["8106BD9F".to_string()]);
        assert_eq!(blocks.len(), 1);
        assert_eq!(blocks[0].1.matches("CArchetypeResource").count(), 0);
    }
}
