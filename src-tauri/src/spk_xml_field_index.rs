//! SPK XML field indexing with source spans for the Inspector (Step 2).

use crate::models::{SpkXmlFieldEntry, SpkXmlFieldIndex, SpkXmlObjectFieldIndex};
use crate::spk_xml::validate_spk_xml_well_formed;

const COMMON_HEADER_FIELDS: &[&str] = &["unk1", "unk2", "unk3", "unk4", "unk5"];
const EVENT_COMMON_FIELDS: &[&str] = &[
    "eType",
    "bDynamic",
    "bLinkable",
    "bSynthable",
    "applyVirtBehaviorWhenInaudible",
    "virtualizationLogic",
    "lPrio",
    "rtpcId",
    "isLoopingChildResource",
    "tempoBPM",
    "tempoTimeSignature",
    "playOnCue",
    "delayTime",
    "delayTimeDelta",
    "m_maxCount",
    "m_limitationRule",
];
const SWITCH_EVENT_FIELDS: &[&str] = &["switchTypeId", "defaultEvent", "eventRef", "switchValueId"];
const PLAY_EVENT_FIELDS: &[&str] = &[
    "resourceRef",
    "fDeTuneDelta",
    "fValPitchStat",
    "fFadeDuration",
    "eFadeType",
];
const MULTI_EVENT_FIELDS: &[&str] = &["eventRef"];
const STOP_EVENT_FIELDS: &[&str] = &["uEvt", "fFadeDuration", "eFadeType"];
const RESOURCE_DESCRIPTOR_FIELDS: &[&str] = &[
    "resVolume",
    "bLocalised",
    "eType",
    "m_rtpc",
    "m_volume_dB",
    "delta_dB",
    "randomProbDist",
];
const SAMPLE_RESOURCE_FIELDS: &[&str] = &[
    "bLooping",
    "bTool",
    "bIsNotifying",
    "ulLoopByte",
    "ulLoopSample",
    "ulBitRate",
    "ulResNotificationUserData",
    "CompressionFormat",
    "ulNbChannels",
    "ulFreq",
    "busId",
    "ulAttackLengthSample",
    "ulAttackLengthByte",
    "ulLoopLengthSample",
    "ulLoopLengthByte",
];
const SWITCH_RESOURCE_FIELDS: &[&str] = &[
    "switchTypeId",
    "defaultSwitchValueId",
    "bDynamic",
    "switchValueId",
    "resourceId",
];

const WRITER_SUPPORTED_FIELDS: &[&str] = &[
    "delayTime",
    "delayTimeDelta",
    "lPrio",
    "resourceRef",
    "eventRef",
    "defaultEvent",
    "m_volume_dB",
    "busId",
    "bLooping",
    "fFadeDuration",
    "eFadeType",
    "switchValueId",
    "switchTypeId",
    "defaultSwitchValueId",
    "resourceId",
    "uEvt",
    "fDeTuneDelta",
    "fValPitchStat",
];

const LOCKED_FIELDS: &[&str] = &[
    "unk1",
    "unk2",
    "unk3",
    "unk4",
    "unk5",
    "rawPayload",
    "decodeRemainder",
    "rawSize",
];

const LINKABLE_FIELDS: &[&str] = &[
    "resourceRef",
    "eventRef",
    "defaultEvent",
    "busId",
    "switchTypeId",
    "defaultSwitchValueId",
    "resourceId",
];

pub fn index_spk_xml_fields(source: &str) -> Result<SpkXmlFieldIndex, String> {
    validate_spk_xml_well_formed(source)?;
    let root_start = source
        .find("<Root>")
        .ok_or_else(|| "missing Root element".to_string())?;
    let root_end = source
        .find("</Root>")
        .ok_or_else(|| "missing closing Root element".to_string())?;
    let root_body_start = root_start + "<Root>".len();
    let object_blocks = collect_top_level_elem_blocks(source, root_body_start, root_end);

    let mut objects = Vec::new();
    for (object_index, (block_start, block_end)) in object_blocks.into_iter().enumerate() {
        let block = &source[block_start..block_end];
        let recognized_type = read_direct_text_child(block, "type").unwrap_or_else(|| "Unknown".to_string());
        let nested_resource_type = if recognized_type == "ResourceDescriptor" {
            read_nested_resource_type(block)
        } else {
            None
        };
        let object_id = read_object_id_hex(block).unwrap_or_else(|| "00000000".to_string());
        let path_prefix = format!("Object[{object_index}].{recognized_type}");
        let mut fields = Vec::new();
        collect_fields_recursive(
            source,
            block_start,
            block_end,
            &path_prefix,
            &recognized_type,
            &mut fields,
        );
        objects.push(SpkXmlObjectFieldIndex {
            index: object_index,
            recognized_type,
            nested_resource_type,
            object_id,
            fields,
        });
    }

    Ok(SpkXmlFieldIndex { objects })
}

pub fn resolve_spk_descriptor_id_for_object(
    source: &str,
    object_index: usize,
) -> Result<String, String> {
    let root_start = source
        .find("<Root>")
        .ok_or_else(|| "missing Root element".to_string())?;
    let root_end = source
        .find("</Root>")
        .ok_or_else(|| "missing closing Root element".to_string())?;
    let root_body_start = root_start + "<Root>".len();
    let object_blocks = collect_top_level_elem_blocks(source, root_body_start, root_end);
    let (block_start, block_end) = object_blocks
        .get(object_index)
        .copied()
        .ok_or_else(|| format!("missing SPK XML object index {object_index}"))?;
    let block = &source[block_start..block_end];
    let descriptor_id = read_object_id_hex(block).ok_or_else(|| {
        format!("missing descriptor id for SPK XML object index {object_index}")
    })?;
    crate::hash::normalize_spk_id(&descriptor_id)
        .ok_or_else(|| format!("invalid descriptor id for object index {object_index}: {descriptor_id}"))
}

fn read_nested_resource_type(block: &str) -> Option<String> {
    let p_resource = find_tag_open(block, "pResourceDesc")?;
    let inner_start = p_resource + "<pResourceDesc>".len();
    let inner_end = find_matching_close_tag(block, inner_start, "pResourceDesc")?;
    let inner = &block[inner_start..inner_end];
    read_direct_text_child(inner, "type")
}

fn read_object_id_hex(block: &str) -> Option<String> {
    let type_pos = block.find("<type>")?;
    let before_type = &block[..type_pos];
    let mut last_id = None;
    let mut cursor = 0;
    while let Some(open) = before_type[cursor..].find("<Id>") {
        let value_start = cursor + open + "<Id>".len();
        if let Some(close) = before_type[value_start..].find("</Id>") {
            let value = before_type[value_start..value_start + close].trim();
            if value.len() == 8 && value.chars().all(|ch| ch.is_ascii_hexdigit()) {
                last_id = Some(value.to_ascii_lowercase());
            }
            cursor = value_start + close + "</Id>".len();
        } else {
            break;
        }
    }
    let after_type = &block[type_pos..];
    let mut cursor = 0;
    while let Some(open) = after_type[cursor..].find("<Id>") {
        let value_start = cursor + open + "<Id>".len();
        if let Some(close) = after_type[value_start..].find("</Id>") {
            let value = after_type[value_start..value_start + close].trim();
            if value.len() == 8 && value.chars().all(|ch| ch.is_ascii_hexdigit()) {
                last_id = Some(value.to_ascii_lowercase());
            }
            cursor = value_start + close + "</Id>".len();
        } else {
            break;
        }
    }
    last_id
}

fn collect_top_level_elem_blocks(source: &str, start: usize, end: usize) -> Vec<(usize, usize)> {
    let mut blocks = Vec::new();
    let slice = &source[start..end];
    let mut cursor = 0;
    while cursor < slice.len() {
        let Some(rel_open) = slice[cursor..].find("<Elem>") else {
            break;
        };
        let open = cursor + rel_open;
        let body_start = open + "<Elem>".len();
        let Some(body_end) = find_matching_close_tag(slice, body_start, "Elem") else {
            break;
        };
        let block_end = body_end + "</Elem>".len();
        blocks.push((start + open, start + block_end));
        cursor = block_end;
    }
    blocks
}

fn collect_fields_recursive(
    source: &str,
    block_start: usize,
    block_end: usize,
    path_prefix: &str,
    object_type: &str,
    fields: &mut Vec<SpkXmlFieldEntry>,
) {
    let block = &source[block_start..block_end];
    let mut cursor = 0;
    while cursor < block.len() {
        let Some(rel_open) = block[cursor..].find('<') else {
            break;
        };
        let open = cursor + rel_open;
        if block[open + 1..].starts_with('/') {
            cursor = open + 1;
            continue;
        }
        let Some(rel_close) = block[open..].find('>') else {
            break;
        };
        let tag_end = open + rel_close + 1;
        let tag_text = block[open + 1..tag_end - 1].trim();
        if tag_text.ends_with('/') {
            cursor = tag_end;
            continue;
        }
        let tag_name = tag_text.split_whitespace().next().unwrap_or("").to_string();
        if tag_name.is_empty() || tag_name == "Elem" {
            cursor = tag_end;
            continue;
        }
        let content_start = tag_end;
        if let Some(content_end) = find_matching_close_tag(block, content_start, &tag_name) {
            let inner = &block[content_start..content_end];
            if inner.trim_start().starts_with('<') {
                if tag_name == "m_elements" || tag_name == "m_events" || tag_name == "elements" {
                    collect_list_elem_fields(
                        source,
                        block_start + content_start,
                        block_start + content_end,
                        path_prefix,
                        object_type,
                        &tag_name,
                        fields,
                    );
                } else {
                    let nested_prefix = format!("{path_prefix}.{tag_name}");
                    collect_fields_recursive(
                        source,
                        block_start + content_start,
                        block_start + content_end,
                        &nested_prefix,
                        object_type,
                        fields,
                    );
                }
            } else {
                let value = inner.trim();
                let value_start = block_start + content_start + inner.find(value).unwrap_or(0);
                let value_end = value_start + value.len();
                let (field_path, id_role) = if tag_name == "Id" {
                    classify_id_field_path(path_prefix, block, value_start.saturating_sub(block_start))
                } else {
                    (format!("{path_prefix}.{tag_name}"), None)
                };
                fields.push(build_field_entry(
                    field_path,
                    &tag_name,
                    object_type,
                    value,
                    value_start,
                    value_end,
                    id_role,
                ));
            }
            cursor = content_end + format!("</{tag_name}>").len();
        } else {
            cursor = tag_end;
        }
    }
}

fn collect_list_elem_fields(
    source: &str,
    list_start: usize,
    list_end: usize,
    path_prefix: &str,
    object_type: &str,
    list_name: &str,
    fields: &mut Vec<SpkXmlFieldEntry>,
) {
    let list_slice = &source[list_start..list_end];
    let mut cursor = 0;
    let mut element_index = 0usize;
    while cursor < list_slice.len() {
        let Some(rel_open) = list_slice[cursor..].find("<Elem>") else {
            break;
        };
        let open = cursor + rel_open;
        let body_start = open + "<Elem>".len();
        let Some(body_end) = find_matching_close_tag(list_slice, body_start, "Elem") else {
            break;
        };
        let block_end = body_end + "</Elem>".len();
        let nested_prefix = format!("{path_prefix}.{list_name}[{element_index}]");
        collect_fields_recursive(
            source,
            list_start + body_start,
            list_start + body_end,
            &nested_prefix,
            object_type,
            fields,
        );
        element_index += 1;
        cursor = block_end;
    }
}

fn classify_id_field_path(path_prefix: &str, block: &str, value_offset_in_block: usize) -> (String, Option<&'static str>) {
    let type_pos = block.find("<type>").unwrap_or(block.len());
    if value_offset_in_block < type_pos {
        (
            format!("{path_prefix}.Id.container_object"),
            Some("container_object"),
        )
    } else {
        (
            format!("{path_prefix}.Id.descriptor"),
            Some("descriptor"),
        )
    }
}

fn build_field_entry(
    field_path: String,
    field_name: &str,
    object_type: &str,
    value: &str,
    value_start: usize,
    value_end: usize,
    id_role: Option<&str>,
) -> SpkXmlFieldEntry {
    SpkXmlFieldEntry {
        field_path,
        field_name: field_name.to_string(),
        group: classify_field_group(field_name, object_type, id_role),
        value: value.to_string(),
        value_start,
        value_end,
        editability: classify_editability(field_name, object_type, id_role).to_string(),
        validation_kind: classify_validation_kind(field_name, value, id_role).to_string(),
        is_linkable: LINKABLE_FIELDS.contains(&field_name),
    }
}

fn classify_field_group(field_name: &str, object_type: &str, id_role: Option<&str>) -> String {
    if COMMON_HEADER_FIELDS.contains(&field_name)
        || field_name == "Id" && id_role == Some("container_object")
    {
        return "Common Header".to_string();
    }
    if field_name == "Id" && id_role == Some("descriptor") {
        return match object_type {
            "SwitchEventDescriptor" => "SwitchEventDescriptor".to_string(),
            "PlayEventDescriptor" => "PlayEventDescriptor".to_string(),
            "MultiEventDescriptor" => "MultiEventDescriptor".to_string(),
            "StopEventDescriptor" => "StopEventDescriptor".to_string(),
            _ => "Descriptor".to_string(),
        };
    }
    if EVENT_COMMON_FIELDS.contains(&field_name) {
        return "Event Common".to_string();
    }
    match object_type {
        "SwitchEventDescriptor" if SWITCH_EVENT_FIELDS.contains(&field_name) => {
            return "SwitchEventDescriptor".to_string();
        }
        "PlayEventDescriptor" if PLAY_EVENT_FIELDS.contains(&field_name) => {
            return "PlayEventDescriptor".to_string();
        }
        "MultiEventDescriptor" if MULTI_EVENT_FIELDS.contains(&field_name) => {
            return "MultiEventDescriptor".to_string();
        }
        "StopEventDescriptor" if STOP_EVENT_FIELDS.contains(&field_name) => {
            return "StopEventDescriptor".to_string();
        }
        "ResourceDescriptor" if RESOURCE_DESCRIPTOR_FIELDS.contains(&field_name) => {
            return "ResourceDescriptor".to_string();
        }
        "SampleResourceDescriptor" if SAMPLE_RESOURCE_FIELDS.contains(&field_name) => {
            return "SampleResourceDescriptor".to_string();
        }
        "SwitchResourceDescriptor" if SWITCH_RESOURCE_FIELDS.contains(&field_name) => {
            return "SwitchResourceDescriptor".to_string();
        }
        _ => {}
    }
    if field_name == "type" {
        return "Descriptor".to_string();
    }
    "Other".to_string()
}

fn classify_editability(field_name: &str, object_type: &str, id_role: Option<&str>) -> &'static str {
    if LOCKED_FIELDS.contains(&field_name) {
        return "locked";
    }
    if object_type == "SndData" || object_type == "Unknown" {
        return "locked";
    }
    if field_name == "bLocalised" || field_name == "rawSize" {
        return "locked";
    }
    if field_name == "Id" && id_role == Some("descriptor") && object_type == "SwitchEventDescriptor"
    {
        return "editable";
    }
    if field_name == "Id" {
        return "read-only";
    }
    if WRITER_SUPPORTED_FIELDS.contains(&field_name) {
        return "editable";
    }
    "read-only"
}

fn classify_validation_kind(field_name: &str, value: &str, id_role: Option<&str>) -> &'static str {
    if field_name == "Id" {
        return match id_role {
            Some("descriptor") => "hex_id_8",
            Some("container_object") => "u32_decimal",
            None if value.chars().all(|ch| ch.is_ascii_digit()) => "u32_decimal",
            None if value.len() == 8 => "hex_id_8",
            _ => "string",
        };
    }
    if field_name.starts_with('u') && field_name.ends_with("Evt") {
        return "hex_id_8";
    }
    match field_name {
        "resourceRef" | "eventRef" | "defaultEvent" | "defaultSwitchValueId" | "resourceId" => {
            "hex_id_8"
        }
        "delayTime" | "delayTimeDelta" | "lPrio" | "rtpcId" | "switchTypeId" | "switchValueId"
        | "eType" | "applyVirtBehaviorWhenInaudible" | "virtualizationLogic"
        | "isLoopingChildResource" | "tempoBPM" | "tempoTimeSignature" | "playOnCue"
        | "m_maxCount" | "m_limitationRule" | "ulLoopByte" | "ulLoopSample" | "ulBitRate"
        | "ulResNotificationUserData" | "CompressionFormat" | "ulNbChannels" | "ulFreq"
        | "ulAttackLengthSample" | "ulAttackLengthByte" | "ulLoopLengthSample" | "ulLoopLengthByte"
        | "eFadeType" => "u32_decimal",
        "m_volume_dB" | "delta_dB" | "randomProbDist" | "fDeTuneDelta" | "fValPitchStat"
        | "fFadeDuration" => "f32",
        "bDynamic" | "bLinkable" | "bSynthable" | "bLooping" | "bTool" | "bIsNotifying"
        | "bLocalised" => "bool",
        "unk1" | "unk2" | "unk3" | "unk4" | "unk5" if value.chars().all(|ch| ch.is_ascii_digit()) => {
            "u32_decimal"
        }
        _ => "string",
    }
}

fn read_direct_text_child(block: &str, tag_name: &str) -> Option<String> {
    let open_tag = format!("<{tag_name}>");
    let close_tag = format!("</{tag_name}>");
    let start = block.find(&open_tag)? + open_tag.len();
    let end = block[start..].find(&close_tag)? + start;
    Some(block[start..end].trim().to_string())
}

fn find_tag_open(block: &str, tag_name: &str) -> Option<usize> {
    block.find(&format!("<{tag_name}>"))
}

fn find_matching_close_tag(block: &str, content_start: usize, tag_name: &str) -> Option<usize> {
    let open_tag = format!("<{tag_name}>");
    let close_tag = format!("</{tag_name}>");
    let mut depth = 1usize;
    let mut cursor = content_start;
    while cursor < block.len() {
        let next_open = block[cursor..].find(&open_tag).map(|pos| cursor + pos);
        let next_close = block[cursor..].find(&close_tag).map(|pos| cursor + pos);
        match (next_open, next_close) {
            (Some(open), Some(close)) if open < close => {
                depth += 1;
                cursor = open + open_tag.len();
            }
            (_, Some(close)) => {
                depth -= 1;
                if depth == 0 {
                    return Some(close);
                }
                cursor = close + close_tag.len();
            }
            _ => return None,
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::path::Path;

    fn load_reference_xml(name: &str) -> String {
        fs::read_to_string(
            Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../docs/SPK-XML_Tool/references")
                .join(name),
        )
        .unwrap_or_else(|err| panic!("read {name}: {err}"))
    }

    #[test]
    fn indexes_field_paths_with_source_spans() {
        let source = load_reference_xml("0004ea64.spk.xml");
        let index = index_spk_xml_fields(&source).expect("index fields");
        let first = index.objects.first().expect("first object");
        assert_eq!(first.recognized_type, "SwitchEventDescriptor");
        assert!(first.fields.iter().any(|field| field.field_path.contains("defaultEvent")));
        assert!(first.fields.iter().any(|field| {
            field.field_path.contains("m_elements[0].eventRef")
        }));
        let default_event = first
            .fields
            .iter()
            .find(|field| field.field_path.ends_with("defaultEvent"))
            .expect("defaultEvent");
        assert_eq!(default_event.value, "0004eaa6");
        assert_eq!(
            &source[default_event.value_start..default_event.value_end],
            "0004eaa6"
        );
    }

    #[test]
    fn marks_writer_supported_fields_as_editable() {
        let source = load_reference_xml("0004ea64.spk.xml");
        let index = index_spk_xml_fields(&source).expect("index fields");
        let delay = index
            .objects
            .iter()
            .flat_map(|obj| obj.fields.iter())
            .find(|field| field.field_name == "delayTime")
            .expect("delayTime");
        assert_eq!(delay.editability, "editable");
        assert_eq!(delay.group, "Event Common");
    }

    #[test]
    fn marks_unk_fields_locked() {
        let source = load_reference_xml("0004ea64.spk.xml");
        let index = index_spk_xml_fields(&source).expect("index fields");
        let unk1 = index
            .objects
            .iter()
            .flat_map(|obj| obj.fields.iter())
            .find(|field| field.field_name == "unk1")
            .expect("unk1");
        assert_eq!(unk1.editability, "locked");
        assert_eq!(unk1.group, "Common Header");
    }

    #[test]
    fn distinguishes_container_and_descriptor_id_fields() {
        let source = load_reference_xml("0004ea64.spk.xml");
        let index = index_spk_xml_fields(&source).expect("index fields");
        let first = index.objects.first().expect("first object");
        assert_eq!(first.recognized_type, "SwitchEventDescriptor");

        let container_id = first
            .fields
            .iter()
            .find(|field| field.field_path.ends_with("Id.container_object"))
            .expect("container object id");
        assert_eq!(container_id.value, "322148");
        assert_eq!(container_id.editability, "read-only");
        assert_eq!(container_id.validation_kind, "u32_decimal");

        let descriptor_id = first
            .fields
            .iter()
            .find(|field| field.field_path.ends_with("Id.descriptor"))
            .expect("descriptor id");
        assert_eq!(descriptor_id.value, "0004ea64");
        assert_eq!(descriptor_id.editability, "editable");
        assert_eq!(descriptor_id.validation_kind, "hex_id_8");
        assert_eq!(
            &source[descriptor_id.value_start..descriptor_id.value_end],
            "0004ea64"
        );
    }
}
