use std::collections::HashMap;

use crate::entity_hex_format::{
    is_valid_spaced_u16_hex, is_valid_spaced_u32_hex, normalize_spaced_hex,
};
use crate::models::{
    EntityAttributeSpan, EntityBlockAttribute, EntityFileModelEntry, EntityLibraryIndex,
    EntityPickupLinks, EntityReferenceEntry, EntityResourceLinks, EntityWeaponLinks,
    ValidationMessage, ValidationSeverity,
};

pub fn index_entity_library(source: &str) -> EntityLibraryIndex {
    let source = strip_utf8_bom(source);
    let blocks = find_entity_reference_blocks(source);
    let entries = blocks
        .into_iter()
        .enumerate()
        .map(|(entry_index, (block_start, block_end))| {
            parse_entity_reference_entry(source, entry_index, block_start, block_end)
        })
        .collect::<Vec<_>>();
    let entity_count = entries.len();
    EntityLibraryIndex {
        entity_count,
        entries,
    }
}

pub fn validate_entity_library(source: &str, file_path: &str) -> Vec<ValidationMessage> {
    let mut validations = Vec::new();
    let source = strip_utf8_bom(source);
    let open_count = count_entity_reference_open_tags(source);
    let closed_blocks = find_entity_reference_blocks(source);
    if open_count > closed_blocks.len() {
        push_entity_validation(
            &mut validations,
            file_path,
            ValidationSeverity::Error,
            "unclosed EntityReference block",
        );
    }

    let index = index_entity_library(source);
    let mut seen_uids: HashMap<String, ()> = HashMap::new();
    let mut seen_hid_names: HashMap<String, ()> = HashMap::new();
    let mut seen_dis_entity_ids: HashMap<String, ()> = HashMap::new();

    for entry in &index.entries {
        let hid_name_value = entry
            .entity_hid_name
            .as_ref()
            .map(|span| span.value.trim().to_string());
        let uid_value = entry.uid.as_ref().map(|span| span.value.trim().to_string());

        match &entry.uid {
            None => {
                if let Some(hid_name) = &hid_name_value {
                    push_entity_validation(
                        &mut validations,
                        file_path,
                        ValidationSeverity::Error,
                        format!("Missing UID for EntityReference (hidName {hid_name})"),
                    );
                } else {
                    push_entity_validation(
                        &mut validations,
                        file_path,
                        ValidationSeverity::Error,
                        format!(
                            "Missing UID for EntityReference entry {}",
                            entry.entry_index
                        ),
                    );
                }
            }
            Some(uid) => {
                let uid_trimmed = uid.value.trim();
                if !is_valid_spaced_u32_hex(uid_trimmed) {
                    let label = hid_name_value.as_deref().unwrap_or("?");
                    push_entity_validation(
                        &mut validations,
                        file_path,
                        ValidationSeverity::Error,
                        format!("Invalid UID byte format for {label}: {uid_trimmed}"),
                    );
                } else {
                    let key = normalize_spaced_hex(uid_trimmed);
                    if seen_uids.insert(key, ()).is_some() {
                        push_entity_validation(
                            &mut validations,
                            file_path,
                            ValidationSeverity::Error,
                            format!("Duplicate EntityReference UID: {uid_trimmed}"),
                        );
                    }
                }
            }
        }

        match &entry.entity_hid_name {
            None => {
                if let Some(uid) = &uid_value {
                    push_entity_validation(
                        &mut validations,
                        file_path,
                        ValidationSeverity::Error,
                        format!("Missing hidName for EntityReference UID {uid}"),
                    );
                } else {
                    push_entity_validation(
                        &mut validations,
                        file_path,
                        ValidationSeverity::Error,
                        format!(
                            "Missing hidName for EntityReference entry {}",
                            entry.entry_index
                        ),
                    );
                }
            }
            Some(hid_name) => {
                let hid_trimmed = hid_name.value.trim();
                if seen_hid_names.insert(hid_trimmed.to_string(), ()).is_some() {
                    push_entity_validation(
                        &mut validations,
                        file_path,
                        ValidationSeverity::Error,
                        format!("Duplicate Entity hidName: {hid_trimmed}"),
                    );
                }
            }
        }

        match &entry.dis_entity_id {
            None => {
                if let Some(uid) = &uid_value {
                    push_entity_validation(
                        &mut validations,
                        file_path,
                        ValidationSeverity::Error,
                        format!("Missing disEntityId for EntityReference UID {uid}"),
                    );
                } else if let Some(hid_name) = &hid_name_value {
                    push_entity_validation(
                        &mut validations,
                        file_path,
                        ValidationSeverity::Error,
                        format!("Missing disEntityId for EntityReference (hidName {hid_name})"),
                    );
                } else {
                    push_entity_validation(
                        &mut validations,
                        file_path,
                        ValidationSeverity::Error,
                        format!(
                            "Missing disEntityId for EntityReference entry {}",
                            entry.entry_index
                        ),
                    );
                }
            }
            Some(dis_entity_id) => {
                let dis_trimmed = dis_entity_id.value.trim();
                if !is_valid_spaced_u16_hex(dis_trimmed) {
                    let label = hid_name_value
                        .as_deref()
                        .or(uid_value.as_deref())
                        .unwrap_or("?");
                    push_entity_validation(
                        &mut validations,
                        file_path,
                        ValidationSeverity::Error,
                        format!("Invalid disEntityId byte format for {label}: {dis_trimmed}"),
                    );
                } else {
                    let key = normalize_spaced_hex(dis_trimmed);
                    if seen_dis_entity_ids.insert(key, ()).is_some() {
                        push_entity_validation(
                            &mut validations,
                            file_path,
                            ValidationSeverity::Error,
                            format!("Duplicate disEntityId: {dis_trimmed}"),
                        );
                    }
                }
            }
        }
    }

    validations
}

fn push_entity_validation(
    validations: &mut Vec<ValidationMessage>,
    file_path: &str,
    severity: ValidationSeverity,
    message: impl Into<String>,
) {
    validations.push(ValidationMessage {
        file_path: file_path.to_string(),
        severity,
        message: message.into(),
    });
}

fn count_entity_reference_open_tags(source: &str) -> usize {
    let mut count = 0usize;
    let mut cursor = 0usize;

    while let Some(rel) = source[cursor..].find("<EntityReference") {
        let open = cursor + rel;
        if is_tag_start(source, open) {
            count += 1;
        }
        cursor = open + 1;
    }

    count
}

pub(crate) fn strip_utf8_bom(source: &str) -> &str {
    source.trim_start().trim_start_matches('\u{FEFF}')
}

fn find_entity_reference_blocks(source: &str) -> Vec<(usize, usize)> {
    let mut blocks = Vec::new();
    let mut cursor = 0usize;

    while let Some(rel) = source[cursor..].find("<EntityReference") {
        let open = cursor + rel;
        if !is_tag_start(source, open) {
            cursor = open + 1;
            continue;
        }

        let mut depth = 0i32;
        let mut scan = open;
        let block_start = open;

        while scan < source.len() {
            let Some(tag_rel) = source[scan..].find('<') else {
                break;
            };
            let tag_start = scan + tag_rel;
            let Some((_, tag_end)) = collect_tag_through_close_angle(source, tag_start) else {
                break;
            };
            let tag_body = source[tag_start + 1..tag_end - 1].trim();

            if tag_body.starts_with("/EntityReference") {
                depth -= 1;
                if depth == 0 {
                    blocks.push((block_start, tag_end));
                    cursor = tag_end;
                    break;
                }
            } else if tag_body.starts_with("EntityReference")
                && !tag_body.starts_with("EntityReferences")
            {
                depth += 1;
            }

            scan = tag_end;
        }

        if depth != 0 {
            cursor = open + 1;
        }
    }

    blocks
}

fn is_tag_start(source: &str, pos: usize) -> bool {
    if pos == 0 {
        return true;
    }
    let prev = source.as_bytes()[pos - 1];
    prev.is_ascii_whitespace() || prev == b'>'
}

fn parse_entity_reference_entry(
    source: &str,
    entry_index: usize,
    block_start: usize,
    block_end: usize,
) -> EntityReferenceEntry {
    let block = &source[block_start..block_end];

    let uid = find_tag_attribute_in_block(block, block_start, "EntityReference", "UID");
    let entity_hid_name = find_tag_attribute_in_block(block, block_start, "Entity", "hidName");
    let dis_entity_id = find_tag_attribute_in_block(block, block_start, "Entity", "disEntityId");

    let weapon_links = EntityWeaponLinks {
        weapon_weapon_player: find_tag_attribute_in_block(
            block,
            block_start,
            "CWeaponMechanicComponent",
            "weaponWeaponPlayer",
        ),
        weapon_weapon_ai: find_tag_attribute_in_block(
            block,
            block_start,
            "CWeaponMechanicComponent",
            "weaponWeaponAI",
        ),
    };

    let pickup_links = EntityPickupLinks {
        trigger_pickup_items_item: find_tag_attribute_in_block(
            block,
            block_start,
            "TriggerPickupProperties",
            "itemsItem",
        ),
        interaction_pickup_items_item: find_tag_attribute_in_block(
            block,
            block_start,
            "InteractionPickupProperties",
            "itemsItem",
        ),
    };

    let file_name =
        find_tag_attribute_in_block(block, block_start, "CFileDescriptorComponent", "fileName");
    let hid_resource_id =
        find_tag_attribute_in_block(block, block_start, "CRigidPhysComponent", "hidResourceId");
    let file_skeleton = find_tag_attribute_in_block(
        block,
        block_start,
        "CSimpleAnimationComponent",
        "fileSkeleton",
    );
    let file_models = find_file_models_in_graphic_component(block, block_start);
    let all_attributes = collect_all_attributes_in_block(block, block_start);

    EntityReferenceEntry {
        entry_index,
        uid,
        entity_hid_name,
        dis_entity_id,
        block_start,
        block_end,
        weapon_links,
        pickup_links,
        resource_links: EntityResourceLinks {
            file_name,
            hid_resource_id,
            file_models,
            file_skeleton,
        },
        all_attributes,
    }
}

fn find_tag_attribute_in_block(
    block: &str,
    block_start: usize,
    tag_name: &str,
    attr_name: &str,
) -> Option<EntityAttributeSpan> {
    let needle = format!("<{tag_name}");
    let mut cursor = 0usize;

    while let Some(rel) = block[cursor..].find(&needle) {
        let local_start = cursor + rel;
        if !is_tag_start(block, local_start) {
            cursor = local_start + 1;
            continue;
        }

        let (tag_text, tag_start, _) = collect_opening_tag(block, local_start)?;
        if !tag_opens_as(block, tag_start, tag_name) {
            cursor = local_start + 1;
            continue;
        }

        if let Some(span) = attribute_span(&tag_text, block_start + tag_start, attr_name) {
            return Some(span);
        }

        cursor = local_start + 1;
    }

    None
}

fn tag_opens_as(source: &str, tag_start: usize, tag_name: &str) -> bool {
    let after = &source[tag_start + 1..];
    after.starts_with(tag_name)
        && after
            .as_bytes()
            .get(tag_name.len())
            .is_none_or(|ch| ch.is_ascii_whitespace() || *ch == b'>' || *ch == b'/')
}

fn find_file_models_in_graphic_component(
    block: &str,
    block_start: usize,
) -> Vec<EntityFileModelEntry> {
    let graphic_needle = "<CGraphicComponent";
    let graphic_rel = match block.find(graphic_needle) {
        Some(rel) => rel,
        None => return Vec::new(),
    };
    let graphic_local = graphic_rel;
    if !is_tag_start(block, graphic_local) {
        return Vec::new();
    }

    let close_needle = "</CGraphicComponent>";
    let close_rel = match block[graphic_local..].find(close_needle) {
        Some(rel) => rel,
        None => return Vec::new(),
    };
    let graphic_section = &block[graphic_local..graphic_local + close_rel + close_needle.len()];

    let object_needle = "<object";
    let mut cursor = 0usize;
    let mut entries = Vec::new();
    while let Some(rel) = graphic_section[cursor..].find(object_needle) {
        let local_start = cursor + rel;
        if !is_tag_start(graphic_section, local_start) {
            cursor = local_start + 1;
            continue;
        }

        let (tag_text, tag_start, _) = match collect_opening_tag(graphic_section, local_start) {
            Some(value) => value,
            None => {
                cursor = local_start + 1;
                continue;
            }
        };
        let tag_absolute_start = block_start + graphic_local + tag_start;
        if let Some(file_model) = attribute_span(&tag_text, tag_absolute_start, "fileModel") {
            let hid_index = attribute_span(&tag_text, tag_absolute_start, "hidIndex")
                .map(|span| span.value);
            let hid_node_name = attribute_span(&tag_text, tag_absolute_start, "hidNodeName")
                .map(|span| span.value);
            entries.push(EntityFileModelEntry {
                file_model,
                hid_index,
                hid_node_name,
            });
        }

        cursor = local_start + 1;
    }

    entries
}

fn collect_opening_tag(source: &str, start: usize) -> Option<(String, usize, usize)> {
    let (tag_start, tag_end) = collect_tag_through_close_angle(source, start)?;
    Some((source[tag_start..tag_end].to_string(), tag_start, tag_end))
}

fn collect_tag_through_close_angle(source: &str, start: usize) -> Option<(usize, usize)> {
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
            let tag_end = i + ch_len;
            return Some((start, tag_end));
        }

        i += ch_len;
    }

    None
}

fn attribute_span(
    tag_text: &str,
    tag_absolute_start: usize,
    attr_name: &str,
) -> Option<EntityAttributeSpan> {
    let needle = format!("{attr_name}=\"");
    let attr_rel = tag_text.find(&needle)?;
    let value_start = tag_absolute_start + attr_rel + needle.len();
    let value_rel = tag_text[attr_rel + needle.len()..].find('"')?;
    let value_end = value_start + value_rel;
    let value = tag_text[attr_rel + needle.len()..attr_rel + needle.len() + value_rel].to_string();
    Some(EntityAttributeSpan {
        value,
        value_start,
        value_end,
    })
}

fn collect_all_attributes_in_block(block: &str, block_start: usize) -> Vec<EntityBlockAttribute> {
    let mut attributes = Vec::new();
    let mut cursor = 0usize;

    while cursor < block.len() {
        let rel = match block[cursor..].find('<') {
            Some(rel) => rel,
            None => break,
        };
        let local_start = cursor + rel;

        if block[local_start..].starts_with("<!--") {
            let comment_end = match block[local_start..].find("-->") {
                Some(end) => local_start + end + 3,
                None => break,
            };
            cursor = comment_end;
            continue;
        }

        if block[local_start..].starts_with("</") {
            cursor = local_start + 1;
            continue;
        }

        if !is_tag_start(block, local_start) {
            cursor = local_start + 1;
            continue;
        }

        let (tag_text, tag_start, tag_end) = match collect_opening_tag(block, local_start) {
            Some(value) => value,
            None => {
                cursor = local_start + 1;
                continue;
            }
        };

        let tag_name = match extract_opening_tag_name(&tag_text) {
            Some(name) => name,
            None => {
                cursor = tag_end;
                continue;
            }
        };

        let tag_absolute_start = block_start + tag_start;
        let attr_spans = all_attribute_spans_in_tag(&tag_text, tag_absolute_start);
        let hid_index = attribute_span(&tag_text, tag_absolute_start, "hidIndex")
            .map(|span| span.value);
        let hid_node_name = attribute_span(&tag_text, tag_absolute_start, "hidNodeName")
            .map(|span| span.value);

        for (attr_name, span) in attr_spans {
            attributes.push(EntityBlockAttribute {
                attr_name,
                tag_name: tag_name.clone(),
                span,
                hid_index: hid_index.clone(),
                hid_node_name: hid_node_name.clone(),
            });
        }

        cursor = tag_end;
    }

    attributes
}

fn extract_opening_tag_name(tag_text: &str) -> Option<String> {
    let body = tag_text.strip_prefix('<')?.trim_start();
    if body.starts_with('/') || body.starts_with('!') || body.starts_with('?') {
        return None;
    }

    let end = body
        .find(|ch: char| ch.is_ascii_whitespace() || ch == '>' || ch == '/')
        .unwrap_or(body.len());
    let name = body[..end].trim();
    if name.is_empty() {
        None
    } else {
        Some(name.to_string())
    }
}

fn all_attribute_spans_in_tag(
    tag_text: &str,
    tag_absolute_start: usize,
) -> Vec<(String, EntityAttributeSpan)> {
    let mut attributes = Vec::new();
    let body_start = tag_text.find('<').map(|index| index + 1).unwrap_or(0);
    let mut cursor = body_start;

    while cursor < tag_text.len() {
        while cursor < tag_text.len()
            && tag_text.as_bytes()[cursor].is_ascii_whitespace()
        {
            cursor += 1;
        }

        if cursor >= tag_text.len() {
            break;
        }

        if tag_text[cursor..].starts_with('/') || tag_text[cursor..].starts_with('>') {
            break;
        }

        let name_start = cursor;
        while cursor < tag_text.len() {
            let ch = tag_text.as_bytes()[cursor];
            if ch.is_ascii_whitespace() || ch == b'=' || ch == b'>' || ch == b'/' {
                break;
            }
            cursor += 1;
        }

        if cursor == name_start {
            cursor += 1;
            continue;
        }

        let attr_name = tag_text[name_start..cursor].to_string();

        while cursor < tag_text.len() && tag_text.as_bytes()[cursor].is_ascii_whitespace() {
            cursor += 1;
        }

        if cursor >= tag_text.len() || tag_text.as_bytes()[cursor] != b'=' {
            continue;
        }
        cursor += 1;

        while cursor < tag_text.len() && tag_text.as_bytes()[cursor].is_ascii_whitespace() {
            cursor += 1;
        }

        if cursor >= tag_text.len() || tag_text.as_bytes()[cursor] != b'"' {
            continue;
        }
        cursor += 1;

        let value_start = tag_absolute_start + cursor;
        let value_rel = match tag_text[cursor..].find('"') {
            Some(rel) => rel,
            None => break,
        };
        let value_end = value_start + value_rel;
        let value = tag_text[cursor..cursor + value_rel].to_string();
        cursor += value_rel + 1;

        attributes.push((
            attr_name,
            EntityAttributeSpan {
                value,
                value_start,
                value_end,
            },
        ));
    }

    attributes
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::Path;

    use super::*;

    fn span_value<'a>(source: &'a str, span: &EntityAttributeSpan) -> &'a str {
        &source[span.value_start..span.value_end]
    }

    const SINGLE_ENTITY_REFERENCE: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<EntityLibrary>
    <EntityReference UID="9F BD 06 81">
        <Entity hidName="Weapons.Pistols.P9mm" disEntityId="E9 05">
        </Entity>
    </EntityReference>
</EntityLibrary>"#;

    const MULTI_ENTITY_REFERENCE: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<EntityLibrary>
    <EntityReference UID="9F BD 06 81">
        <Entity hidName="Weapons.Pistols.P9mm" disEntityId="E9 05"></Entity>
    </EntityReference>
    <EntityReference UID="AA BB CC DD">
        <Entity hidName="Weapons.Pistols.Other" disEntityId="FF 00"></Entity>
    </EntityReference>
</EntityLibrary>"#;

    const LINK_ATTRIBUTES_XML: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<EntityLibrary>
    <EntityReference UID="9F BD 06 81">
        <Entity hidName="Weapons.Pistols.P9mm" disEntityId="E9 05">
            <Components>
                <CWeaponMechanicComponent weaponWeaponPlayer="83 0E 19 DB" weaponWeaponAI="38 3F 98 19" />
                <CPickupWeaponComponent>
                    <TriggerPickupProperties itemsItem="EF 69 29 93" />
                    <InteractionPickupProperties itemsItem="4E E0 43 87" />
                </CPickupWeaponComponent>
            </Components>
        </Entity>
    </EntityReference>
</EntityLibrary>"#;

    const RESOURCE_ATTRIBUTES_XML: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<EntityLibrary>
    <EntityReference UID="9F BD 06 81">
        <Entity hidName="Weapons.Pistols.P9mm" disEntityId="E9 05">
            <Components>
                <CFileDescriptorComponent fileName="1A 8B D2 38" />
                <CRigidPhysComponent hidResourceId="94 9A 01 39" />
                <CGraphicComponent>
                    <object fileModel="40 9E D2 38" />
                </CGraphicComponent>
                <CSimpleAnimationComponent fileSkeleton="00 85 50 EA" />
            </Components>
        </Entity>
    </EntityReference>
</EntityLibrary>"#;

    const MULTI_FILE_MODEL_XML: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<EntityLibrary>
    <EntityReference UID="9F BD 06 81">
        <Entity hidName="Weapons.Pistols.P9mm" disEntityId="E9 05">
            <Components>
                <CGraphicComponent>
                    <object fileModel="40 9E D2 38" />
                    <object
                        hidIndex="0"
                        fileModel="90 26 7F 60"
                        hidNodeName="$(Clip)">
                    </object>
                </CGraphicComponent>
            </Components>
        </Entity>
    </EntityReference>
</EntityLibrary>"#;

    const MINIMAL_ENTITY_LIBRARY: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<EntityLibrary>
</EntityLibrary>"#;

    #[test]
    fn find_entity_reference_blocks_skips_malformed_opening_without_infinite_loop() {
        let source = r#"<EntityLibrary>
<EntityReference UID="AA BB CC DD">
<Broken
</EntityLibrary>"#;
        let blocks = find_entity_reference_blocks(source);
        assert!(blocks.is_empty());
    }

    #[test]
    fn indexes_single_entity_reference_block() {
        let source = SINGLE_ENTITY_REFERENCE;
        let index = index_entity_library(source);

        assert_eq!(index.entity_count, 1);
        let entry = &index.entries[0];
        assert_eq!(entry.entry_index, 0);
        assert!(entry.block_start < entry.block_end);
        assert!(source[entry.block_start..entry.block_end].contains("<EntityReference"));

        let uid = entry.uid.as_ref().expect("uid");
        assert_eq!(uid.value, "9F BD 06 81");
        assert_eq!(span_value(source, uid), "9F BD 06 81");

        let hid_name = entry.entity_hid_name.as_ref().expect("hidName");
        assert_eq!(hid_name.value, "Weapons.Pistols.P9mm");
        assert_eq!(span_value(source, hid_name), "Weapons.Pistols.P9mm");

        let dis_entity_id = entry.dis_entity_id.as_ref().expect("disEntityId");
        assert_eq!(dis_entity_id.value, "E9 05");
        assert_eq!(span_value(source, dis_entity_id), "E9 05");
    }

    #[test]
    fn indexes_multiple_entity_reference_blocks() {
        let source = MULTI_ENTITY_REFERENCE;
        let index = index_entity_library(source);

        assert_eq!(index.entity_count, 2);
        assert_ne!(index.entries[0].block_start, index.entries[1].block_start);
        assert_ne!(index.entries[0].block_end, index.entries[1].block_end);

        let first = &index.entries[0];
        let second = &index.entries[1];
        assert_eq!(
            first.entity_hid_name.as_ref().map(|s| s.value.as_str()),
            Some("Weapons.Pistols.P9mm")
        );
        assert_eq!(
            second.entity_hid_name.as_ref().map(|s| s.value.as_str()),
            Some("Weapons.Pistols.Other")
        );
        assert_eq!(
            first.uid.as_ref().map(|s| s.value.as_str()),
            Some("9F BD 06 81")
        );
        assert_eq!(
            second.uid.as_ref().map(|s| s.value.as_str()),
            Some("AA BB CC DD")
        );
    }

    #[test]
    fn indexes_link_attributes_when_present() {
        let source = LINK_ATTRIBUTES_XML;
        let index = index_entity_library(source);
        let entry = &index.entries[0];

        let player = entry
            .weapon_links
            .weapon_weapon_player
            .as_ref()
            .expect("weaponWeaponPlayer");
        assert_eq!(player.value, "83 0E 19 DB");
        assert_eq!(span_value(source, player), "83 0E 19 DB");

        let ai = entry
            .weapon_links
            .weapon_weapon_ai
            .as_ref()
            .expect("weaponWeaponAI");
        assert_eq!(ai.value, "38 3F 98 19");

        let trigger = entry
            .pickup_links
            .trigger_pickup_items_item
            .as_ref()
            .expect("trigger itemsItem");
        assert_eq!(trigger.value, "EF 69 29 93");

        let interaction = entry
            .pickup_links
            .interaction_pickup_items_item
            .as_ref()
            .expect("interaction itemsItem");
        assert_eq!(interaction.value, "4E E0 43 87");
    }

    #[test]
    fn indexes_resource_attributes_when_present() {
        let source = RESOURCE_ATTRIBUTES_XML;
        let index = index_entity_library(source);
        let resources = &index.entries[0].resource_links;

        let file_name = resources.file_name.as_ref().expect("fileName");
        assert_eq!(file_name.value, "1A 8B D2 38");
        assert_eq!(span_value(source, file_name), "1A 8B D2 38");

        let hid_resource_id = resources.hid_resource_id.as_ref().expect("hidResourceId");
        assert_eq!(hid_resource_id.value, "94 9A 01 39");

        assert_eq!(resources.file_models.len(), 1);
        let file_model = &resources.file_models[0].file_model;
        assert_eq!(file_model.value, "40 9E D2 38");

        let file_skeleton = resources.file_skeleton.as_ref().expect("fileSkeleton");
        assert_eq!(file_skeleton.value, "00 85 50 EA");
    }

    #[test]
    fn indexes_multiple_file_model_attributes_with_metadata() {
        let source = MULTI_FILE_MODEL_XML;
        let index = index_entity_library(source);
        let models = &index.entries[0].resource_links.file_models;

        assert_eq!(models.len(), 2);

        assert_eq!(models[0].file_model.value, "40 9E D2 38");
        assert!(models[0].hid_index.is_none());
        assert!(models[0].hid_node_name.is_none());

        assert_eq!(models[1].file_model.value, "90 26 7F 60");
        assert_eq!(models[1].hid_index.as_deref(), Some("0"));
        assert_eq!(models[1].hid_node_name.as_deref(), Some("$(Clip)"));
    }

    #[test]
    fn indexes_empty_entity_library_without_crash() {
        let index = index_entity_library(MINIMAL_ENTITY_LIBRARY);
        assert_eq!(index.entity_count, 0);
        assert!(index.entries.is_empty());
    }

    #[test]
    fn indexes_entity_library_with_utf8_bom() {
        let source = format!("\u{FEFF}{SINGLE_ENTITY_REFERENCE}");
        let index = index_entity_library(&source);
        assert_eq!(index.entity_count, 1);
        assert_eq!(
            index.entries[0]
                .entity_hid_name
                .as_ref()
                .map(|s| s.value.as_str()),
            Some("Weapons.Pistols.P9mm")
        );
    }

    #[test]
    fn missing_optional_attributes_do_not_error() {
        let index = index_entity_library(SINGLE_ENTITY_REFERENCE);
        let entry = &index.entries[0];
        assert!(entry.weapon_links.weapon_weapon_player.is_none());
        assert!(entry.pickup_links.trigger_pickup_items_item.is_none());
        assert!(entry.resource_links.file_name.is_none());
    }

    #[test]
    fn indexes_p9mm_entry_from_original_weapons_xml() {
        let path = Path::new("..")
            .join("docs")
            .join("New Feature II")
            .join("Reference Files")
            .join("Full Original Weapon.xml (Reference)")
            .join("Weapons.xml");
        let source = fs::read_to_string(&path).expect("original Weapons.xml fixture");
        let index = index_entity_library(&source);

        assert!(index.entity_count > 1);

        let p9mm = index
            .entries
            .iter()
            .find(|entry| {
                entry
                    .entity_hid_name
                    .as_ref()
                    .is_some_and(|span| span.value == "Weapons.Pistols.P9mm")
            })
            .expect("P9mm entity reference");

        assert_eq!(
            p9mm.uid.as_ref().map(|s| s.value.as_str()),
            Some("9F BD 06 81")
        );
        assert_eq!(
            p9mm.dis_entity_id.as_ref().map(|s| s.value.as_str()),
            Some("E9 05")
        );
        assert_eq!(
            p9mm.weapon_links
                .weapon_weapon_player
                .as_ref()
                .map(|s| s.value.as_str()),
            Some("83 0E 19 DB")
        );
        assert_eq!(
            p9mm.pickup_links
                .trigger_pickup_items_item
                .as_ref()
                .map(|s| s.value.as_str()),
            Some("EF 69 29 93")
        );
        assert_eq!(
            p9mm.pickup_links
                .interaction_pickup_items_item
                .as_ref()
                .map(|s| s.value.as_str()),
            Some("4E E0 43 87")
        );
        assert_eq!(
            p9mm.resource_links
                .file_name
                .as_ref()
                .map(|s| s.value.as_str()),
            Some("1A 8B D2 38")
        );
        assert_eq!(
            p9mm.resource_links
                .hid_resource_id
                .as_ref()
                .map(|s| s.value.as_str()),
            Some("94 9A 01 39")
        );
        assert_eq!(
            p9mm.resource_links
                .file_skeleton
                .as_ref()
                .map(|s| s.value.as_str()),
            Some("00 85 50 EA")
        );
    }

    fn validation_errors(source: &str) -> Vec<String> {
        validate_entity_library(source, "libraries/Weapons.xml")
            .into_iter()
            .filter(|message| matches!(message.severity, ValidationSeverity::Error))
            .map(|message| message.message)
            .collect()
    }

    fn assert_valid_entity_library(source: &str) {
        let errors = validation_errors(source);
        assert!(
            errors.is_empty(),
            "expected valid entity library, got: {errors:?}"
        );
    }

    fn assert_has_validation_error(source: &str, needle: &str) {
        let errors = validation_errors(source);
        assert!(
            errors.iter().any(|message| message.contains(needle)),
            "expected validation error containing {needle:?}, got {errors:?}"
        );
    }

    #[test]
    fn validates_single_entity_reference_without_errors() {
        assert_valid_entity_library(SINGLE_ENTITY_REFERENCE);
    }

    #[test]
    fn validates_multiple_distinct_entity_references_without_errors() {
        assert_valid_entity_library(MULTI_ENTITY_REFERENCE);
    }

    #[test]
    fn validates_empty_entity_library_without_errors() {
        let index = index_entity_library(MINIMAL_ENTITY_LIBRARY);
        assert_eq!(index.entity_count, 0);
        assert_valid_entity_library(MINIMAL_ENTITY_LIBRARY);
    }

    #[test]
    fn validates_uid_and_dis_entity_id_may_differ_without_derivation_error() {
        assert_valid_entity_library(SINGLE_ENTITY_REFERENCE);
    }

    #[test]
    fn reports_duplicate_uid() {
        let source = r#"<?xml version="1.0" encoding="utf-8"?>
<EntityLibrary>
    <EntityReference UID="9F BD 06 81">
        <Entity hidName="Weapons.Pistols.P9mm" disEntityId="E9 05"></Entity>
    </EntityReference>
    <EntityReference UID="9F BD 06 81">
        <Entity hidName="Weapons.Pistols.Other" disEntityId="FF 00"></Entity>
    </EntityReference>
</EntityLibrary>"#;
        assert_has_validation_error(source, "Duplicate EntityReference UID: 9F BD 06 81");
    }

    #[test]
    fn reports_duplicate_hid_name() {
        let source = r#"<?xml version="1.0" encoding="utf-8"?>
<EntityLibrary>
    <EntityReference UID="9F BD 06 81">
        <Entity hidName="Weapons.Pistols.P9mm" disEntityId="E9 05"></Entity>
    </EntityReference>
    <EntityReference UID="AA BB CC DD">
        <Entity hidName="Weapons.Pistols.P9mm" disEntityId="FF 00"></Entity>
    </EntityReference>
</EntityLibrary>"#;
        assert_has_validation_error(source, "Duplicate Entity hidName: Weapons.Pistols.P9mm");
    }

    #[test]
    fn reports_duplicate_dis_entity_id() {
        let source = r#"<?xml version="1.0" encoding="utf-8"?>
<EntityLibrary>
    <EntityReference UID="9F BD 06 81">
        <Entity hidName="Weapons.Pistols.P9mm" disEntityId="E9 05"></Entity>
    </EntityReference>
    <EntityReference UID="AA BB CC DD">
        <Entity hidName="Weapons.Pistols.Other" disEntityId="E9 05"></Entity>
    </EntityReference>
</EntityLibrary>"#;
        assert_has_validation_error(source, "Duplicate disEntityId: E9 05");
    }

    #[test]
    fn reports_missing_uid() {
        let source = r#"<?xml version="1.0" encoding="utf-8"?>
<EntityLibrary>
    <EntityReference>
        <Entity hidName="Weapons.Pistols.P9mm" disEntityId="E9 05"></Entity>
    </EntityReference>
</EntityLibrary>"#;
        assert_has_validation_error(source, "Missing UID for EntityReference");
    }

    #[test]
    fn reports_missing_hid_name() {
        let source = r#"<?xml version="1.0" encoding="utf-8"?>
<EntityLibrary>
    <EntityReference UID="9F BD 06 81">
        <Entity disEntityId="E9 05"></Entity>
    </EntityReference>
</EntityLibrary>"#;
        assert_has_validation_error(
            source,
            "Missing hidName for EntityReference UID 9F BD 06 81",
        );
    }

    #[test]
    fn reports_missing_dis_entity_id() {
        let source = r#"<?xml version="1.0" encoding="utf-8"?>
<EntityLibrary>
    <EntityReference UID="9F BD 06 81">
        <Entity hidName="Weapons.Pistols.P9mm"></Entity>
    </EntityReference>
</EntityLibrary>"#;
        assert_has_validation_error(
            source,
            "Missing disEntityId for EntityReference UID 9F BD 06 81",
        );
    }

    #[test]
    fn reports_invalid_uid_byte_formats() {
        let invalid_values = ["9FBD0681", "9F BD 06", "9F BD 06 81 00", "9G BD 06 81"];
        for invalid_uid in invalid_values {
            let source = format!(
                r#"<?xml version="1.0" encoding="utf-8"?>
<EntityLibrary>
    <EntityReference UID="{invalid_uid}">
        <Entity hidName="Weapons.Pistols.P9mm" disEntityId="E9 05"></Entity>
    </EntityReference>
</EntityLibrary>"#
            );
            assert_has_validation_error(
                &source,
                &format!("Invalid UID byte format for Weapons.Pistols.P9mm: {invalid_uid}"),
            );
        }
    }

    #[test]
    fn reports_invalid_dis_entity_id_byte_formats() {
        let invalid_values = ["E905", "E9", "E9 05 00", "GG 05"];
        for invalid_dis_entity_id in invalid_values {
            let source = format!(
                r#"<?xml version="1.0" encoding="utf-8"?>
<EntityLibrary>
    <EntityReference UID="9F BD 06 81">
        <Entity hidName="Weapons.Pistols.P9mm" disEntityId="{invalid_dis_entity_id}"></Entity>
    </EntityReference>
</EntityLibrary>"#
            );
            assert_has_validation_error(
                &source,
                &format!(
                    "Invalid disEntityId byte format for Weapons.Pistols.P9mm: {invalid_dis_entity_id}"
                ),
            );
        }
    }

    #[test]
    fn reports_unclosed_entity_reference_block() {
        let source = r#"<?xml version="1.0" encoding="utf-8"?>
<EntityLibrary>
    <EntityReference UID="9F BD 06 81">
        <Entity hidName="Weapons.Pistols.P9mm" disEntityId="E9 05">
        </Entity>
</EntityLibrary>"#;
        assert_has_validation_error(source, "unclosed EntityReference block");
    }

    #[test]
    fn indexes_all_attributes_for_link_attributes_xml() {
        let source = LINK_ATTRIBUTES_XML;
        let index = index_entity_library(source);
        let entry = &index.entries[0];
        let attrs = &entry.all_attributes;

        assert_eq!(attrs.len(), 7);

        let uid = attrs
            .iter()
            .find(|attr| attr.tag_name == "EntityReference" && attr.attr_name == "UID")
            .expect("UID attribute");
        assert_eq!(uid.span.value, "9F BD 06 81");
        assert_eq!(span_value(source, &uid.span), "9F BD 06 81");

        let weapon_player = attrs
            .iter()
            .find(|attr| attr.attr_name == "weaponWeaponPlayer")
            .expect("weaponWeaponPlayer");
        assert_eq!(weapon_player.tag_name, "CWeaponMechanicComponent");
        assert_eq!(weapon_player.span.value, "83 0E 19 DB");

        let trigger_items = attrs
            .iter()
            .filter(|attr| attr.attr_name == "itemsItem" && attr.tag_name == "TriggerPickupProperties")
            .collect::<Vec<_>>();
        assert_eq!(trigger_items.len(), 1);
        assert_eq!(trigger_items[0].span.value, "EF 69 29 93");

        let interaction_items = attrs
            .iter()
            .filter(|attr| {
                attr.attr_name == "itemsItem" && attr.tag_name == "InteractionPickupProperties"
            })
            .collect::<Vec<_>>();
        assert_eq!(interaction_items.len(), 1);
        assert_eq!(interaction_items[0].span.value, "4E E0 43 87");
    }

    #[test]
    fn indexes_all_attributes_for_multi_file_model_xml() {
        let source = MULTI_FILE_MODEL_XML;
        let index = index_entity_library(source);
        let entry = &index.entries[0];
        let attrs = &entry.all_attributes;

        let file_models = attrs
            .iter()
            .filter(|attr| attr.attr_name == "fileModel")
            .collect::<Vec<_>>();
        assert_eq!(file_models.len(), 2);
        assert!(file_models.iter().all(|attr| attr.tag_name == "object"));

        let indexed = attrs
            .iter()
            .find(|attr| attr.attr_name == "hidIndex" && attr.tag_name == "object")
            .expect("hidIndex on object");
        assert_eq!(indexed.span.value, "0");
        assert_eq!(indexed.hid_index.as_deref(), Some("0"));

        let node_name = attrs
            .iter()
            .find(|attr| attr.attr_name == "hidNodeName" && attr.tag_name == "object")
            .expect("hidNodeName on object");
        assert_eq!(node_name.span.value, "$(Clip)");
        assert_eq!(node_name.hid_node_name.as_deref(), Some("$(Clip)"));

        let detailed_model = file_models
            .iter()
            .find(|attr| attr.span.value == "90 26 7F 60")
            .expect("detailed fileModel");
        assert_eq!(detailed_model.hid_index.as_deref(), Some("0"));
        assert_eq!(detailed_model.hid_node_name.as_deref(), Some("$(Clip)"));
    }
}
