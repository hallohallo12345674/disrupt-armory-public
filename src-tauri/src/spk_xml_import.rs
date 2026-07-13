//! SPK XML import and exportability analysis (Issue #92, Roundtrip Step 1).
//!
//! Parses XML produced by the project's SPK→XML converter, validates semantics,
//! builds a structured import representation, and classifies exportability per object.

use crate::spk_decode::{
    SpkAudioFormatHint, SpkDecodedBody, SpkDelay, SpkEventCommonFields, SpkLimiterInfo,
    SpkMultiEventBody, SpkNestedResourceBody, SpkPlatformSpecificProperties, SpkPlayEventBody,
    SpkResVolume, SpkResourceBody, SpkSampleResourceBody, SpkSndDataBody, SpkSndDataHeader,
    SpkStopEventBody, SpkStreamingSourceFormat, SpkSwitchEventBody, SpkSwitchEventElement,
    SpkSwitchResourceBody, SpkSwitchResourceElement, SpkToolSourceFormat, SpkWaveMarkerList,
};
use crate::spk_object::SPK_OBJECT_HEADER_PREFIX;
use crate::spk_xml::xml_well_formed::{parse_xml_document, XmlNode, XmlNodeValue};
use crate::spk_xml::validate_spk_xml_well_formed;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SpkXmlCommonHeader {
    pub unk1: u32,
    pub unk2: u32,
    pub unk3: u32,
    pub unk4: u32,
    pub unk5: u32,
    pub container_object_id: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
#[allow(dead_code)]
pub enum SpkExportabilityStatus {
    Exportable,
    ExportableWithPreservedSourceData,
    BlockedUnsupportedObjectType,
    BlockedUnsupportedNestedResource,
    BlockedUnresolvedIdMapping,
    BlockedMissingSourceBinaryData,
    BlockedMalformedXml,
    BlockedInvalidFieldValue,
    BlockedAmbiguousStructure,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SpkObjectExportability {
    pub status: SpkExportabilityStatus,
    pub reasons: Vec<String>,
    pub required_source_data: Vec<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct SpkImportedObject {
    pub index: usize,
    pub recognized_type: String,
    pub nested_resource_type: Option<String>,
    pub common_header: SpkXmlCommonHeader,
    /// Semantic event descriptor `<Id>` (8-char hex) when present on event types.
    pub event_descriptor_id_ref: Option<String>,
    pub decoded: Option<SpkDecodedBody>,
    pub raw_payload_hex: Option<String>,
    pub decode_remainder_hex: Option<String>,
    pub unknown_discriminator: Option<u32>,
    pub exportability: SpkObjectExportability,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SpkImportDiagnostic {
    pub code: String,
    pub message: String,
    pub object_index: Option<usize>,
    pub recognized_type: Option<String>,
    pub field_path: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct SpkXmlImportReport {
    pub overall_status: String,
    pub object_count: usize,
    pub fully_writable_count: usize,
    pub source_preservation_required_count: usize,
    pub blocked_count: usize,
    pub objects: Vec<SpkImportedObject>,
    pub diagnostics: Vec<SpkImportDiagnostic>,
    pub parse_error: Option<String>,
}

#[derive(Debug, Clone)]
struct ImportContext {
    object_index: usize,
    recognized_type: Option<String>,
    field_path: String,
}

impl ImportContext {
    fn new(object_index: usize) -> Self {
        Self {
            object_index,
            recognized_type: None,
            field_path: String::new(),
        }
    }

    fn with_type(&self, recognized_type: &str) -> Self {
        Self {
            object_index: self.object_index,
            recognized_type: Some(recognized_type.to_string()),
            field_path: self.field_path.clone(),
        }
    }

    fn at(&self, field_path: impl Into<String>) -> Self {
        Self {
            object_index: self.object_index,
            recognized_type: self.recognized_type.clone(),
            field_path: field_path.into(),
        }
    }

    fn diagnostic(&self, code: &str, message: impl Into<String>) -> SpkImportDiagnostic {
        SpkImportDiagnostic {
            code: code.to_string(),
            message: message.into(),
            object_index: Some(self.object_index),
            recognized_type: self.recognized_type.clone(),
            field_path: if self.field_path.is_empty() {
                None
            } else {
                Some(self.field_path.clone())
            },
        }
    }
}

type ImportResult<T> = Result<T, SpkImportDiagnostic>;

pub fn import_spk_xml(xml: &str) -> SpkXmlImportReport {
    if let Err(err) = validate_spk_xml_well_formed(xml) {
        return blocked_report(
            "invalid",
            Some(err.clone()),
            vec![SpkImportDiagnostic {
                code: "malformed_xml".to_string(),
                message: err,
                object_index: None,
                recognized_type: None,
                field_path: None,
            }],
        );
    }

    let nodes = match parse_xml_document(xml) {
        Ok(nodes) => nodes,
        Err(err) => {
            return blocked_report(
                "invalid",
                Some(err.clone()),
                vec![SpkImportDiagnostic {
                    code: "malformed_xml".to_string(),
                    message: err,
                    object_index: None,
                    recognized_type: None,
                    field_path: None,
                }],
            );
        }
    };

    let root_children = match find_root_children(&nodes) {
        Ok(children) => children,
        Err(err) => {
            return blocked_report(
                "invalid",
                Some(err.clone()),
                vec![SpkImportDiagnostic {
                    code: "malformed_xml".to_string(),
                    message: err,
                    object_index: None,
                    recognized_type: None,
                    field_path: None,
                }],
            );
        }
    };

    let mut objects = Vec::new();
    let mut diagnostics = Vec::new();

    for (index, child) in root_children.iter().enumerate() {
        if child.tag != "Elem" {
            diagnostics.push(SpkImportDiagnostic {
                code: "unexpected_root_child".to_string(),
                message: format!("unexpected child <{}> under <Root>", child.tag),
                object_index: None,
                recognized_type: None,
                field_path: None,
            });
            continue;
        }

        match parse_elem(child, index) {
            Ok(object) => objects.push(object),
            Err(diag) => {
                diagnostics.push(diag.clone());
                objects.push(blocked_object_from_failure(child, index, &diag));
            }
        }
    }

    aggregate_report(objects, diagnostics, None)
}

fn blocked_report(
    overall_status: &str,
    parse_error: Option<String>,
    diagnostics: Vec<SpkImportDiagnostic>,
) -> SpkXmlImportReport {
    SpkXmlImportReport {
        overall_status: overall_status.to_string(),
        object_count: 0,
        fully_writable_count: 0,
        source_preservation_required_count: 0,
        blocked_count: 0,
        objects: Vec::new(),
        diagnostics,
        parse_error,
    }
}

fn aggregate_report(
    objects: Vec<SpkImportedObject>,
    diagnostics: Vec<SpkImportDiagnostic>,
    parse_error: Option<String>,
) -> SpkXmlImportReport {
    let object_count = objects.len();
    let mut fully_writable_count = 0usize;
    let mut source_preservation_required_count = 0usize;
    let mut blocked_count = 0usize;

    for object in &objects {
        match object.exportability.status {
            SpkExportabilityStatus::Exportable => fully_writable_count += 1,
            SpkExportabilityStatus::ExportableWithPreservedSourceData => {
                source_preservation_required_count += 1;
            }
            _ => blocked_count += 1,
        }
    }

    let overall_status = if parse_error.is_some() {
        "invalid".to_string()
    } else if blocked_count > 0 {
        "blocked".to_string()
    } else {
        "valid".to_string()
    };

    SpkXmlImportReport {
        overall_status,
        object_count,
        fully_writable_count,
        source_preservation_required_count,
        blocked_count,
        objects,
        diagnostics,
        parse_error,
    }
}

fn find_root_children(nodes: &[XmlNode]) -> Result<&[XmlNode], String> {
    let root = nodes
        .iter()
        .find(|node| node.tag == "Root")
        .ok_or_else(|| "missing Root element".to_string())?;
    match &root.value {
        XmlNodeValue::Children(children) => Ok(children.as_slice()),
        XmlNodeValue::Text(_) => Err("Root must have children".to_string()),
    }
}

fn children_of(node: &XmlNode) -> &[XmlNode] {
    match &node.value {
        XmlNodeValue::Children(children) => children.as_slice(),
        XmlNodeValue::Text(_) => &[],
    }
}

fn child_text(node: &XmlNode, tag: &str) -> Option<String> {
    children_of(node)
        .iter()
        .find(|child| child.tag == tag)
        .and_then(|child| match &child.value {
            XmlNodeValue::Text(text) => Some(text.clone()),
            _ => None,
        })
}

fn child_node<'a>(node: &'a XmlNode, tag: &str) -> Option<&'a XmlNode> {
    children_of(node).iter().find(|child| child.tag == tag)
}

fn require_single_child<'a>(
    node: &'a XmlNode,
    tag: &str,
    ctx: &ImportContext,
) -> ImportResult<&'a XmlNode> {
    let matches: Vec<_> = children_of(node)
        .iter()
        .filter(|child| child.tag == tag)
        .collect();
    match matches.len() {
        0 => Err(ctx.at(tag).diagnostic(
            "missing_required_field",
            format!("missing required field <{tag}>"),
        )),
        1 => Ok(matches[0]),
        _ => Err(ctx.at(tag).diagnostic(
            "ambiguous_structure",
            format!("duplicate required field <{tag}>"),
        )),
    }
}

fn require_child_text(node: &XmlNode, tag: &str, ctx: &ImportContext) -> ImportResult<String> {
    let child = require_single_child(node, tag, ctx)?;
    match &child.value {
        XmlNodeValue::Text(text) => Ok(text.clone()),
        _ => Err(ctx.at(tag).diagnostic(
            "invalid_field_value",
            format!("<{tag}> must contain a text value"),
        )),
    }
}

fn parse_u32_decimal(value: &str, ctx: &ImportContext) -> ImportResult<u32> {
    let parsed = value.parse::<u64>().map_err(|_| {
        ctx.diagnostic(
            "invalid_field_value",
            format!("invalid 32-bit integer: {value}"),
        )
    })?;
    u32::try_from(parsed).map_err(|_| {
        ctx.diagnostic(
            "invalid_field_value",
            format!("integer out of u32 range: {value}"),
        )
    })
}

fn parse_i32_decimal(value: &str, ctx: &ImportContext) -> ImportResult<i32> {
    value.parse::<i32>().map_err(|_| {
        ctx.diagnostic(
            "invalid_field_value",
            format!("invalid 32-bit signed integer: {value}"),
        )
    })
}

fn parse_hex_ref(value: &str, ctx: &ImportContext) -> ImportResult<(String, u32)> {
    let trimmed = value.trim();
    if trimmed.len() != 8 || !trimmed.chars().all(|ch| ch.is_ascii_hexdigit()) {
        return Err(ctx.diagnostic(
            "invalid_field_value",
            format!("invalid 32-bit hex ID: {value}"),
        ));
    }
    let parsed = u32::from_str_radix(trimmed, 16).map_err(|_| {
        ctx.diagnostic(
            "invalid_field_value",
            format!("invalid 32-bit hex ID: {value}"),
        )
    })?;
    Ok((trimmed.to_ascii_lowercase(), parsed))
}

fn parse_f32(value: &str, ctx: &ImportContext) -> ImportResult<f32> {
    let parsed = value.parse::<f32>().map_err(|_| {
        ctx.diagnostic("invalid_field_value", format!("invalid float: {value}"))
    })?;
    if !parsed.is_finite() {
        return Err(ctx
            .diagnostic("invalid_field_value", format!("non-finite float: {value}")));
    }
    Ok(parsed)
}

fn parse_bool(value: &str, ctx: &ImportContext) -> ImportResult<bool> {
    match value {
        "true" => Ok(true),
        "false" => Ok(false),
        _ => Err(ctx.diagnostic(
            "invalid_field_value",
            format!("invalid boolean (expected true/false): {value}"),
        )),
    }
}

fn parse_hex_bytes(value: &str, ctx: &ImportContext) -> ImportResult<Vec<u8>> {
    let trimmed = value.trim();
    if trimmed.is_empty() || !trimmed.len().is_multiple_of(2) {
        return Err(ctx.diagnostic(
            "invalid_field_value",
            format!("invalid hex byte payload: {value}"),
        ));
    }
    let mut bytes = Vec::with_capacity(trimmed.len() / 2);
    let chars: Vec<char> = trimmed.chars().collect();
    let mut index = 0;
    while index < chars.len() {
        let pair: String = chars[index..index + 2].iter().collect();
        if !pair.chars().all(|ch| ch.is_ascii_hexdigit()) {
            return Err(ctx.diagnostic(
                "invalid_field_value",
                format!("invalid hex byte payload: {value}"),
            ));
        }
        let byte = u8::from_str_radix(&pair, 16).map_err(|_| {
            ctx.diagnostic(
                "invalid_field_value",
                format!("invalid hex byte payload: {value}"),
            )
        })?;
        bytes.push(byte);
        index += 2;
    }
    Ok(bytes)
}

fn parse_common_header(elem: &XmlNode, ctx: &ImportContext) -> ImportResult<SpkXmlCommonHeader> {
    let unk1 = parse_u32_decimal(&require_child_text(elem, "unk1", ctx)?, &ctx.at("unk1"))?;
    let unk2 = parse_u32_decimal(&require_child_text(elem, "unk2", ctx)?, &ctx.at("unk2"))?;
    let unk3 = parse_u32_decimal(&require_child_text(elem, "unk3", ctx)?, &ctx.at("unk3"))?;
    let unk4 = parse_u32_decimal(&require_child_text(elem, "unk4", ctx)?, &ctx.at("unk4"))?;
    let unk5 = parse_u32_decimal(&require_child_text(elem, "unk5", ctx)?, &ctx.at("unk5"))?;
    let container_object_id = parse_container_object_id(elem, ctx)?;
    Ok(SpkXmlCommonHeader {
        unk1,
        unk2,
        unk3,
        unk4,
        unk5,
        container_object_id,
    })
}

fn parse_container_object_id(elem: &XmlNode, ctx: &ImportContext) -> ImportResult<u32> {
    let id_tags: Vec<_> = children_of(elem)
        .iter()
        .filter(|child| child.tag == "Id")
        .collect();
    if id_tags.is_empty() {
        return Err(ctx.at("Id.container_object_id").diagnostic(
            "missing_required_field",
            "missing container object <Id>",
        ));
    }
    match &id_tags[0].value {
        XmlNodeValue::Text(text) => {
            parse_u32_decimal(text, &ctx.at("Id.container_object_id"))
        }
        _ => Err(ctx.at("Id.container_object_id").diagnostic(
            "invalid_field_value",
            "container object <Id> must be decimal",
        )),
    }
}

fn parse_elem(elem: &XmlNode, index: usize) -> Result<SpkImportedObject, SpkImportDiagnostic> {
    let base_ctx = ImportContext::new(index);
    let type_name = require_child_text(elem, "type", &base_ctx)?;
    let ctx = base_ctx.with_type(&type_name);

    let common_header = parse_common_header(elem, &ctx)?;
    let raw_payload_hex = child_text(elem, "rawPayload");
    let decode_remainder_hex = child_text(elem, "decodeRemainder");
    let unknown_discriminator = child_text(elem, "typeDiscriminator")
        .as_deref()
        .map(|value| parse_hex_ref(value, &ctx.at("typeDiscriminator")).map(|(_, parsed)| parsed))
        .transpose()?;

    let (decoded, nested_resource_type, event_descriptor_id_ref) =
        match type_name.as_str() {
            "SndData" => (parse_snd_data(&common_header)?, None, None),
            "PlayEventDescriptor" => {
                let (body, id_ref) = parse_play_event(elem, &ctx)?;
                (Some(SpkDecodedBody::PlayEvent(body)), None, id_ref)
            }
            "SwitchEventDescriptor" => {
                let (body, id_ref) = parse_switch_event(elem, &ctx)?;
                (Some(SpkDecodedBody::SwitchEvent(body)), None, id_ref)
            }
            "MultiEventDescriptor" => {
                let (body, id_ref) = parse_multi_event(elem, &ctx)?;
                (Some(SpkDecodedBody::MultiEvent(body)), None, id_ref)
            }
            "StopEventDescriptor" => {
                let (body, id_ref) = parse_stop_event(elem, &ctx)?;
                (Some(SpkDecodedBody::StopEvent(body)), None, id_ref)
            }
            "ResourceDescriptor" => {
                let (body, nested_type) = parse_resource_descriptor(elem, &ctx)?;
                (
                    Some(SpkDecodedBody::Resource(body)),
                    Some(nested_type),
                    None,
                )
            }
            "Unknown" => (None, None, None),
            other => {
                return Err(ctx.diagnostic(
                    "unsupported_object_type",
                    format!("unsupported top-level type: {other}"),
                ));
            }
        };

    let exportability = derive_exportability(
        &type_name,
        nested_resource_type.as_deref(),
        raw_payload_hex.is_some(),
        decode_remainder_hex.is_some(),
        decoded.is_some(),
    );

    Ok(SpkImportedObject {
        index,
        recognized_type: type_name,
        nested_resource_type,
        common_header,
        event_descriptor_id_ref,
        decoded,
        raw_payload_hex,
        decode_remainder_hex,
        unknown_discriminator,
        exportability,
    })
}

fn blocked_object_from_failure(
    elem: &XmlNode,
    index: usize,
    diag: &SpkImportDiagnostic,
) -> SpkImportedObject {
    let recognized_type = child_text(elem, "type").unwrap_or_else(|| "Unknown".to_string());
    let common_header = SpkXmlCommonHeader {
        unk1: 0,
        unk2: 0,
        unk3: 0,
        unk4: 0,
        unk5: 0,
        container_object_id: 0,
    };
    let status = match diag.code.as_str() {
        "ambiguous_structure" => SpkExportabilityStatus::BlockedAmbiguousStructure,
        "malformed_xml" => SpkExportabilityStatus::BlockedMalformedXml,
        "unsupported_object_type" | "unsupported_nested_resource" => {
            if recognized_type == "Unknown" {
                SpkExportabilityStatus::BlockedUnsupportedObjectType
            } else {
                SpkExportabilityStatus::BlockedUnsupportedNestedResource
            }
        }
        _ => SpkExportabilityStatus::BlockedInvalidFieldValue,
    };
    SpkImportedObject {
        index,
        recognized_type,
        nested_resource_type: None,
        common_header,
        event_descriptor_id_ref: None,
        decoded: None,
        raw_payload_hex: child_text(elem, "rawPayload"),
        decode_remainder_hex: child_text(elem, "decodeRemainder"),
        unknown_discriminator: None,
        exportability: SpkObjectExportability {
            status,
            reasons: vec![diag.message.clone()],
            required_source_data: Vec::new(),
        },
    }
}

fn parse_snd_data(common: &SpkXmlCommonHeader) -> ImportResult<Option<SpkDecodedBody>> {
    Ok(Some(SpkDecodedBody::SndData(SpkSndDataBody {
        header: SpkSndDataHeader {
            prefix: SPK_OBJECT_HEADER_PREFIX,
            unk1: common.unk1,
            unk2: common.unk2,
            unk3: common.unk3,
            unk4: common.unk4,
            unk5: common.unk5,
            field_at_18: 0,
        },
        audio_payload: Vec::new(),
        detected_format: SpkAudioFormatHint::Unknown,
    })))
}

fn parse_event_common(elem: &XmlNode, ctx: &ImportContext) -> ImportResult<SpkEventCommonFields> {
    Ok(SpkEventCommonFields {
        e_type: parse_u32_decimal(&require_child_text(elem, "eType", ctx)?, &ctx.at("eType"))?,
        global_limiter_info: parse_limiter(elem, "globalLimiterInfo", ctx)?,
        per_sound_object_limiter_info: parse_limiter(elem, "perSoundObjectLimiterInfo", ctx)?,
        b_dynamic: parse_bool(&require_child_text(elem, "bDynamic", ctx)?, &ctx.at("bDynamic"))?,
        b_linkable: parse_bool(
            &require_child_text(elem, "bLinkable", ctx)?,
            &ctx.at("bLinkable"),
        )?,
        b_synthable: parse_bool(
            &require_child_text(elem, "bSynthable", ctx)?,
            &ctx.at("bSynthable"),
        )?,
        apply_virt_behavior_when_inaudible: parse_u32_decimal(
            &require_child_text(elem, "applyVirtBehaviorWhenInaudible", ctx)?,
            &ctx.at("applyVirtBehaviorWhenInaudible"),
        )?,
        virtualization_logic: parse_u32_decimal(
            &require_child_text(elem, "virtualizationLogic", ctx)?,
            &ctx.at("virtualizationLogic"),
        )?,
        l_prio: parse_i32_decimal(&require_child_text(elem, "lPrio", ctx)?, &ctx.at("lPrio"))?,
        delay: parse_delay(elem, ctx)?,
        rtpc_id: parse_u32_decimal(&require_child_text(elem, "rtpcId", ctx)?, &ctx.at("rtpcId"))?,
        is_looping_child_resource: parse_u32_decimal(
            &require_child_text(elem, "isLoopingChildResource", ctx)?,
            &ctx.at("isLoopingChildResource"),
        )?,
        tempo_bpm: parse_u32_decimal(
            &require_child_text(elem, "tempoBPM", ctx)?,
            &ctx.at("tempoBPM"),
        )?,
        tempo_time_signature: parse_u32_decimal(
            &require_child_text(elem, "tempoTimeSignature", ctx)?,
            &ctx.at("tempoTimeSignature"),
        )?,
        play_on_cue: parse_u32_decimal(
            &require_child_text(elem, "playOnCue", ctx)?,
            &ctx.at("playOnCue"),
        )?,
    })
}

fn parse_limiter(
    elem: &XmlNode,
    tag: &str,
    ctx: &ImportContext,
) -> ImportResult<SpkLimiterInfo> {
    let node = require_single_child(elem, tag, &ctx.at(tag))?;
    Ok(SpkLimiterInfo {
        m_max_count: parse_u32_decimal(
            &require_child_text(node, "m_maxCount", &ctx.at(format!("{tag}.m_maxCount")))?,
            &ctx.at(format!("{tag}.m_maxCount")),
        )?,
        m_limitation_rule: parse_u32_decimal(
            &require_child_text(node, "m_limitationRule", &ctx.at(format!("{tag}.m_limitationRule")))?,
            &ctx.at(format!("{tag}.m_limitationRule")),
        )?,
    })
}

fn parse_delay(elem: &XmlNode, ctx: &ImportContext) -> ImportResult<SpkDelay> {
    let node = require_single_child(elem, "delay", &ctx.at("delay"))?;
    Ok(SpkDelay {
        delay_time: parse_i32_decimal(
            &require_child_text(node, "delayTime", &ctx.at("delay.delayTime"))?,
            &ctx.at("delay.delayTime"),
        )?,
        delay_time_delta: parse_i32_decimal(
            &require_child_text(node, "delayTimeDelta", &ctx.at("delay.delayTimeDelta"))?,
            &ctx.at("delay.delayTimeDelta"),
        )?,
    })
}

fn parse_event_descriptor_id(elem: &XmlNode, ctx: &ImportContext) -> ImportResult<Option<String>> {
    let id_tags: Vec<_> = children_of(elem)
        .iter()
        .filter(|child| child.tag == "Id")
        .collect();
    if id_tags.len() < 2 {
        return Err(ctx.at("Id.descriptor").diagnostic(
            "missing_required_field",
            "missing event descriptor <Id> (hex reference)",
        ));
    }
    if id_tags.len() > 2 {
        return Err(ctx.at("Id.descriptor").diagnostic(
            "ambiguous_structure",
            "duplicate descriptor <Id> fields",
        ));
    }
    match &id_tags[1].value {
        XmlNodeValue::Text(text) => {
            let (hex, _) = parse_hex_ref(text, &ctx.at("Id.descriptor"))?;
            Ok(Some(hex))
        }
        _ => Err(ctx.at("Id.descriptor").diagnostic(
            "invalid_field_value",
            "event descriptor <Id> must contain a hex reference",
        )),
    }
}

fn parse_play_event(
    elem: &XmlNode,
    ctx: &ImportContext,
) -> ImportResult<(SpkPlayEventBody, Option<String>)> {
    let event_descriptor_id_ref = parse_event_descriptor_id(elem, ctx)?;
    let common = parse_event_common(elem, ctx)?;
    let (_, resource_ref) = parse_hex_ref(
        &require_child_text(elem, "resourceRef", ctx)?,
        &ctx.at("resourceRef"),
    )?;
    Ok((
        SpkPlayEventBody {
            common,
            resource_ref,
            f_de_tune_delta: parse_f32(
                &require_child_text(elem, "fDeTuneDelta", ctx)?,
                &ctx.at("fDeTuneDelta"),
            )?,
            f_val_pitch_stat: parse_f32(
                &require_child_text(elem, "fValPitchStat", ctx)?,
                &ctx.at("fValPitchStat"),
            )?,
            f_fade_duration: parse_f32(
                &require_child_text(elem, "fFadeDuration", ctx)?,
                &ctx.at("fFadeDuration"),
            )?,
            e_fade_type: parse_u32_decimal(
                &require_child_text(elem, "eFadeType", ctx)?,
                &ctx.at("eFadeType"),
            )?,
        },
        event_descriptor_id_ref,
    ))
}

fn parse_switch_event(
    elem: &XmlNode,
    ctx: &ImportContext,
) -> ImportResult<(SpkSwitchEventBody, Option<String>)> {
    let event_descriptor_id_ref = parse_event_descriptor_id(elem, ctx)?;
    let common = parse_event_common(elem, ctx)?;
    let switch_type_id = parse_u32_decimal(
        &require_child_text(elem, "switchTypeId", ctx)?,
        &ctx.at("switchTypeId"),
    )?;
    let (_, default_event) = parse_hex_ref(
        &require_child_text(elem, "defaultEvent", ctx)?,
        &ctx.at("defaultEvent"),
    )?;
    let m_elements = parse_switch_event_elements(elem, ctx)?;
    Ok((
        SpkSwitchEventBody {
            common,
            switch_type_id,
            default_event,
            m_elements,
        },
        event_descriptor_id_ref,
    ))
}

fn parse_switch_event_elements(
    elem: &XmlNode,
    ctx: &ImportContext,
) -> ImportResult<Vec<SpkSwitchEventElement>> {
    let list_node = require_single_child(elem, "m_elements", &ctx.at("m_elements"))?;
    let mut elements = Vec::new();
    for (index, child) in children_of(list_node)
        .iter()
        .filter(|child| child.tag == "Elem")
        .enumerate()
    {
        let field = format!("m_elements[{index}]");
        let (_, event_ref) = parse_hex_ref(
            &require_child_text(child, "eventRef", &ctx.at(format!("{field}.eventRef")))?,
            &ctx.at(format!("{field}.eventRef")),
        )?;
        let switch_value_id = parse_u32_decimal(
            &require_child_text(child, "switchValueId", &ctx.at(format!("{field}.switchValueId")))?,
            &ctx.at(format!("{field}.switchValueId")),
        )?;
        elements.push(SpkSwitchEventElement {
            event_ref,
            switch_value_id,
        });
    }
    Ok(elements)
}

fn parse_multi_event(
    elem: &XmlNode,
    ctx: &ImportContext,
) -> ImportResult<(SpkMultiEventBody, Option<String>)> {
    let event_descriptor_id_ref = parse_event_descriptor_id(elem, ctx)?;
    let common = parse_event_common(elem, ctx)?;
    let list_node = require_single_child(elem, "m_events", &ctx.at("m_events"))?;
    let mut m_events = Vec::new();
    for (index, child) in children_of(list_node)
        .iter()
        .filter(|child| child.tag == "Elem")
        .enumerate()
    {
        let text = match &child.value {
            XmlNodeValue::Text(text) => text.clone(),
            _ => {
                return Err(ctx
                    .at(format!("m_events[{index}]"))
                    .diagnostic("invalid_field_value", "expected hex event reference"));
            }
        };
        let (_, event_ref) = parse_hex_ref(&text, &ctx.at(format!("m_events[{index}]")))?;
        m_events.push(event_ref);
    }
    Ok((
        SpkMultiEventBody {
            common,
            m_events,
        },
        event_descriptor_id_ref,
    ))
}

fn parse_stop_event(
    elem: &XmlNode,
    ctx: &ImportContext,
) -> ImportResult<(SpkStopEventBody, Option<String>)> {
    let event_descriptor_id_ref = parse_event_descriptor_id(elem, ctx)?;
    let common = parse_event_common(elem, ctx)?;
    let (_, u_evt) = parse_hex_ref(&require_child_text(elem, "uEvt", ctx)?, &ctx.at("uEvt"))?;
    Ok((
        SpkStopEventBody {
            common,
            u_evt,
            f_fade_duration: parse_f32(
                &require_child_text(elem, "fFadeDuration", ctx)?,
                &ctx.at("fFadeDuration"),
            )?,
            e_fade_type: parse_u32_decimal(
                &require_child_text(elem, "eFadeType", ctx)?,
                &ctx.at("eFadeType"),
            )?,
        },
        event_descriptor_id_ref,
    ))
}

fn parse_resource_descriptor(
    elem: &XmlNode,
    ctx: &ImportContext,
) -> ImportResult<(SpkResourceBody, String)> {
    let id_tags: Vec<_> = children_of(elem)
        .iter()
        .filter(|child| child.tag == "Id")
        .collect();
    if id_tags.len() < 2 {
        return Err(ctx.at("Id.descriptor").diagnostic(
            "missing_required_field",
            "missing resource descriptor <Id>",
        ));
    }
    if id_tags.len() > 2 {
        return Err(ctx.at("Id.descriptor").diagnostic(
            "ambiguous_structure",
            "duplicate descriptor <Id> fields",
        ));
    }
    let descriptor_id = match &id_tags[1].value {
        XmlNodeValue::Text(text) => parse_u32_decimal(text, &ctx.at("Id.descriptor"))?,
        _ => {
            return Err(ctx.at("Id.descriptor").diagnostic(
                "invalid_field_value",
                "resource descriptor <Id> must be decimal",
            ));
        }
    };

    let res_volume = parse_res_volume(elem, ctx)?;
    let b_localised = parse_bool(
        &require_child_text(elem, "bLocalised", ctx)?,
        &ctx.at("bLocalised"),
    )?;
    let global_limiter_info = parse_limiter(elem, "globalLimiterInfo", ctx)?;
    let per_sound_object_limiter_info = parse_limiter(elem, "perSoundObjectLimiterInfo", ctx)?;
    let e_type = parse_u32_decimal(&require_child_text(elem, "eType", ctx)?, &ctx.at("eType"))?;
    let p_resource = require_single_child(elem, "pResourceDesc", &ctx.at("pResourceDesc"))?;
    let nested_type = require_child_text(p_resource, "type", &ctx.at("pResourceDesc.type"))?;
    let nested = match nested_type.as_str() {
        "SampleResourceDescriptor" => {
            SpkNestedResourceBody::Sample(parse_sample_resource(p_resource, ctx)?)
        }
        "SwitchResourceDescriptor" => {
            SpkNestedResourceBody::Switch(parse_switch_resource(p_resource, ctx)?)
        }
        "UnknownResourceDescriptor" => {
            let discriminator = parse_hex_ref(
                &require_child_text(
                    p_resource,
                    "typeDiscriminator",
                    &ctx.at("pResourceDesc.typeDiscriminator"),
                )?,
                &ctx.at("pResourceDesc.typeDiscriminator"),
            )?
            .1;
            let raw = parse_hex_bytes(
                &require_child_text(p_resource, "rawPayload", &ctx.at("pResourceDesc.rawPayload"))?,
                &ctx.at("pResourceDesc.rawPayload"),
            )?;
            SpkNestedResourceBody::Unknown { discriminator, raw }
        }
        other => {
            return Err(ctx.at("pResourceDesc.type").diagnostic(
                "unsupported_nested_resource",
                format!("unsupported nested resource type: {other}"),
            ));
        }
    };

    Ok((
        SpkResourceBody {
            descriptor_id,
            res_volume,
            b_localised,
            global_limiter_info,
            per_sound_object_limiter_info,
            e_type,
            nested,
        },
        nested_type,
    ))
}

fn parse_res_volume(elem: &XmlNode, ctx: &ImportContext) -> ImportResult<SpkResVolume> {
    let node = require_single_child(elem, "resVolume", &ctx.at("resVolume"))?;
    let vol = require_single_child(node, "vol", &ctx.at("resVolume.vol"))?;
    Ok(SpkResVolume {
        m_rtpc: parse_u32_decimal(
            &require_child_text(vol, "m_rtpc", &ctx.at("resVolume.vol.m_rtpc"))?,
            &ctx.at("resVolume.vol.m_rtpc"),
        )?,
        m_volume_d_b: parse_f32(
            &require_child_text(vol, "m_volume_dB", &ctx.at("resVolume.vol.m_volume_dB"))?,
            &ctx.at("resVolume.vol.m_volume_dB"),
        )?,
        delta_d_b: parse_f32(
            &require_child_text(node, "delta_dB", &ctx.at("resVolume.delta_dB"))?,
            &ctx.at("resVolume.delta_dB"),
        )?,
        random_prob_dist: parse_u32_decimal(
            &require_child_text(node, "randomProbDist", &ctx.at("resVolume.randomProbDist"))?,
            &ctx.at("resVolume.randomProbDist"),
        )?,
    })
}

fn parse_emitter_specs(elem: &XmlNode, ctx: &ImportContext) -> ImportResult<Vec<u32>> {
    let list_node = match child_node(elem, "emitterSpecs") {
        Some(node) => node,
        None => {
            return Err(ctx
                .at("emitterSpecs")
                .diagnostic("missing_required_field", "missing <emitterSpecs>"));
        }
    };

    // When a single <Elem>hex</Elem> is nested under <emitterSpecs>, the XML parser may collapse
    // the list node to Text on <emitterSpecs> itself (see xml_well_formed::parse_nodes).
    if let XmlNodeValue::Text(text) = &list_node.value {
        let (_, value) = parse_hex_ref(text, &ctx.at("emitterSpecs[0]"))?;
        return Ok(vec![value]);
    }

    let mut specs = Vec::new();
    for (index, child) in children_of(list_node)
        .iter()
        .filter(|child| child.tag == "Elem")
        .enumerate()
    {
        let text = match &child.value {
            XmlNodeValue::Text(text) => text.clone(),
            _ => {
                return Err(ctx.at(format!("emitterSpecs[{index}]")).diagnostic(
                    "invalid_field_value",
                    "expected hex emitter spec reference",
                ));
            }
        };
        let (_, value) = parse_hex_ref(&text, &ctx.at(format!("emitterSpecs[{index}]")))?;
        specs.push(value);
    }
    Ok(specs)
}

fn parse_sample_resource(elem: &XmlNode, ctx: &ImportContext) -> ImportResult<SpkSampleResourceBody> {
    let emitter_specs = parse_emitter_specs(elem, ctx)?;
    Ok(SpkSampleResourceBody {
        emitter_specs,
        b_looping: parse_bool(
            &require_child_text(elem, "bLooping", ctx)?,
            &ctx.at("bLooping"),
        )?,
        b_tool: parse_bool(&require_child_text(elem, "bTool", ctx)?, &ctx.at("bTool"))?,
        b_is_notifying: parse_bool(
            &require_child_text(elem, "bIsNotifying", ctx)?,
            &ctx.at("bIsNotifying"),
        )?,
        ul_loop_byte: parse_u32_decimal(
            &require_child_text(elem, "ulLoopByte", ctx)?,
            &ctx.at("ulLoopByte"),
        )?,
        ul_loop_sample: parse_u32_decimal(
            &require_child_text(elem, "ulLoopSample", ctx)?,
            &ctx.at("ulLoopSample"),
        )?,
        ul_bit_rate: parse_u32_decimal(
            &require_child_text(elem, "ulBitRate", ctx)?,
            &ctx.at("ulBitRate"),
        )?,
        ul_res_notification_user_data: parse_u32_decimal(
            &require_child_text(elem, "ulResNotificationUserData", ctx)?,
            &ctx.at("ulResNotificationUserData"),
        )?,
        compression_format: parse_u32_decimal(
            &require_child_text(elem, "CompressionFormat", ctx)?,
            &ctx.at("CompressionFormat"),
        )?,
        ul_nb_channels: parse_u32_decimal(
            &require_child_text(elem, "ulNbChannels", ctx)?,
            &ctx.at("ulNbChannels"),
        )?,
        ul_freq: parse_u32_decimal(&require_child_text(elem, "ulFreq", ctx)?, &ctx.at("ulFreq"))?,
        st_tool_source_format: parse_tool_source_format(elem, ctx)?,
        st_wave_marker_list: parse_wave_marker_list(elem, ctx)?,
        auto_ducking_set_preset_event_id: parse_u32_decimal(
            &require_child_text(elem, "autoDuckingSetPresetEventId", ctx)?,
            &ctx.at("autoDuckingSetPresetEventId"),
        )?,
        bus_id: parse_u32_decimal(&require_child_text(elem, "busId", ctx)?, &ctx.at("busId"))?,
        platform_specific_properties: parse_platform_properties(elem, ctx)?,
        ul_attack_length_sample: parse_u32_decimal(
            &require_child_text(elem, "ulAttackLengthSample", ctx)?,
            &ctx.at("ulAttackLengthSample"),
        )?,
        ul_attack_length_byte: parse_u32_decimal(
            &require_child_text(elem, "ulAttackLengthByte", ctx)?,
            &ctx.at("ulAttackLengthByte"),
        )?,
        ul_loop_length_sample: parse_u32_decimal(
            &require_child_text(elem, "ulLoopLengthSample", ctx)?,
            &ctx.at("ulLoopLengthSample"),
        )?,
        ul_loop_length_byte: parse_u32_decimal(
            &require_child_text(elem, "ulLoopLengthByte", ctx)?,
            &ctx.at("ulLoopLengthByte"),
        )?,
    })
}

fn parse_tool_source_format(elem: &XmlNode, ctx: &ImportContext) -> ImportResult<SpkToolSourceFormat> {
    let node = require_single_child(elem, "stToolSourceFormat", &ctx.at("stToolSourceFormat"))?;
    let b_stream = parse_bool(
        &require_child_text(node, "bStream", &ctx.at("stToolSourceFormat.bStream"))?,
        &ctx.at("stToolSourceFormat.bStream"),
    )?;
    let (data_ref, streaming) = if b_stream {
        (
            None,
            Some(SpkStreamingSourceFormat {
                b_zero_latency: parse_bool(
                    &require_child_text(node, "bZeroLatency", &ctx.at("stToolSourceFormat.bZeroLatency"))?,
                    &ctx.at("stToolSourceFormat.bZeroLatency"),
                )?,
                zl_mem_part_in_bytes: parse_u32_decimal(
                    &require_child_text(node, "ZLMemPartInBytes", &ctx.at("stToolSourceFormat.ZLMemPartInBytes"))?,
                    &ctx.at("stToolSourceFormat.ZLMemPartInBytes"),
                )?,
                ul_offset_data: parse_u32_decimal(
                    &require_child_text(node, "ulOffsetData", &ctx.at("stToolSourceFormat.ulOffsetData"))?,
                    &ctx.at("stToolSourceFormat.ulOffsetData"),
                )?,
                data_id: parse_u32_decimal(
                    &require_child_text(node, "dataId", &ctx.at("stToolSourceFormat.dataId"))?,
                    &ctx.at("stToolSourceFormat.dataId"),
                )?,
                stream_ref: parse_hex_ref(
                    &require_child_text(node, "streamRef", &ctx.at("stToolSourceFormat.streamRef"))?,
                    &ctx.at("stToolSourceFormat.streamRef"),
                )?
                .1,
                u_snd_data_zero_latency_mem_part: parse_hex_ref(
                    &require_child_text(
                        node,
                        "uSndDataZeroLatencyMemPart",
                        &ctx.at("stToolSourceFormat.uSndDataZeroLatencyMemPart"),
                    )?,
                    &ctx.at("stToolSourceFormat.uSndDataZeroLatencyMemPart"),
                )?
                .1,
            }),
        )
    } else if let Some(data_ref_text) = child_text(node, "dataRef") {
        (
            Some(parse_hex_ref(&data_ref_text, &ctx.at("stToolSourceFormat.dataRef"))?.1),
            None,
        )
    } else {
        return Err(ctx.at("stToolSourceFormat.dataRef").diagnostic(
            "missing_required_field",
            "missing <dataRef> for non-streaming sample",
        ));
    };

    Ok(SpkToolSourceFormat {
        l_transfer_rate: parse_i32_decimal(
            &require_child_text(node, "lTransferRate", &ctx.at("stToolSourceFormat.lTransferRate"))?,
            &ctx.at("stToolSourceFormat.lTransferRate"),
        )?,
        ul_nb_bytes: parse_u32_decimal(
            &require_child_text(node, "ulNbBytes", &ctx.at("stToolSourceFormat.ulNbBytes"))?,
            &ctx.at("stToolSourceFormat.ulNbBytes"),
        )?,
        ul_nb_samples: parse_u32_decimal(
            &require_child_text(node, "ulNbSamples", &ctx.at("stToolSourceFormat.ulNbSamples"))?,
            &ctx.at("stToolSourceFormat.ulNbSamples"),
        )?,
        is_mtt_interlaced: parse_u32_decimal(
            &require_child_text(node, "isMTTInterlaced", &ctx.at("stToolSourceFormat.isMTTInterlaced"))?,
            &ctx.at("stToolSourceFormat.isMTTInterlaced"),
        )?,
        b_stream,
        data_ref,
        streaming,
    })
}

fn parse_wave_marker_list(elem: &XmlNode, ctx: &ImportContext) -> ImportResult<SpkWaveMarkerList> {
    let node = require_single_child(elem, "stWaveMarkerList", &ctx.at("stWaveMarkerList"))?;
    let string_pool_node =
        require_single_child(node, "stringPool", &ctx.at("stWaveMarkerList.stringPool"))?;
    let mut string_pool = Vec::new();
    for (index, child) in children_of(string_pool_node)
        .iter()
        .filter(|child| child.tag == "Elem")
        .enumerate()
    {
        let text = match &child.value {
            XmlNodeValue::Text(text) => text.clone(),
            _ => {
                return Err(ctx
                    .at(format!("stWaveMarkerList.stringPool[{index}]"))
                    .diagnostic("invalid_field_value", "expected string pool entry"));
            }
        };
        string_pool.push(text);
    }

    let markers_node =
        require_single_child(node, "m_waveMarkers", &ctx.at("stWaveMarkerList.m_waveMarkers"))?;
    let mut wave_markers = Vec::new();
    for (index, child) in children_of(markers_node)
        .iter()
        .filter(|child| child.tag == "Elem")
        .enumerate()
    {
        let text = match &child.value {
            XmlNodeValue::Text(text) => text.clone(),
            _ => {
                return Err(ctx
                    .at(format!("stWaveMarkerList.m_waveMarkers[{index}]"))
                    .diagnostic("invalid_field_value", "expected wave marker float"));
            }
        };
        wave_markers.push(parse_f32(
            &text,
            &ctx.at(format!("stWaveMarkerList.m_waveMarkers[{index}]")),
        )?);
    }

    Ok(SpkWaveMarkerList {
        string_pool,
        wave_markers,
    })
}

fn parse_platform_properties(
    elem: &XmlNode,
    ctx: &ImportContext,
) -> ImportResult<SpkPlatformSpecificProperties> {
    let node = require_single_child(elem, "platformSpecificProperties", &ctx.at("platformSpecificProperties"))?;
    let raw_size = child_text(node, "rawSize")
        .map(|value| parse_u32_decimal(&value, &ctx.at("platformSpecificProperties.rawSize")))
        .transpose()?;
    Ok(SpkPlatformSpecificProperties {
        size: parse_u32_decimal(
            &require_child_text(node, "size", &ctx.at("platformSpecificProperties.size"))?,
            &ctx.at("platformSpecificProperties.size"),
        )?,
        is_blob: parse_bool(
            &require_child_text(node, "isBlob", &ctx.at("platformSpecificProperties.isBlob"))?,
            &ctx.at("platformSpecificProperties.isBlob"),
        )?,
        unk1: parse_u32_decimal(
            &require_child_text(node, "unk1", &ctx.at("platformSpecificProperties.unk1"))?,
            &ctx.at("platformSpecificProperties.unk1"),
        )?,
        raw_size,
    })
}

fn parse_switch_resource(elem: &XmlNode, ctx: &ImportContext) -> ImportResult<SpkSwitchResourceBody> {
    let emitter_specs = parse_emitter_specs(elem, ctx)?;
    let list_node = require_single_child(elem, "m_elements", &ctx.at("m_elements"))?;
    let mut m_elements = Vec::new();
    for (index, child) in children_of(list_node)
        .iter()
        .filter(|child| child.tag == "Elem")
        .enumerate()
    {
        let field = format!("m_elements[{index}]");
        let resource_id = parse_u32_decimal(
            &require_child_text(child, "resourceId", &ctx.at(format!("{field}.resourceId")))?,
            &ctx.at(format!("{field}.resourceId")),
        )?;
        let switch_value_id = parse_u32_decimal(
            &require_child_text(child, "switchValueId", &ctx.at(format!("{field}.switchValueId")))?,
            &ctx.at(format!("{field}.switchValueId")),
        )?;
        m_elements.push(SpkSwitchResourceElement {
            resource_id,
            switch_value_id,
        });
    }
    Ok(SpkSwitchResourceBody {
        emitter_specs,
        m_elements,
        switch_type_id: parse_u32_decimal(
            &require_child_text(elem, "switchTypeId", &ctx.at("switchTypeId"))?,
            &ctx.at("switchTypeId"),
        )?,
        default_switch_value_id: parse_u32_decimal(
            &require_child_text(elem, "defaultSwitchValueId", &ctx.at("defaultSwitchValueId"))?,
            &ctx.at("defaultSwitchValueId"),
        )?,
        b_dynamic: parse_bool(
            &require_child_text(elem, "bDynamic", &ctx.at("bDynamic"))?,
            &ctx.at("bDynamic"),
        )?,
    })
}

fn derive_exportability(
    recognized_type: &str,
    nested_resource_type: Option<&str>,
    has_raw_payload: bool,
    has_decode_remainder: bool,
    decoded_present: bool,
) -> SpkObjectExportability {
    let mut reasons = Vec::new();
    let mut required_source_data = Vec::new();

    if recognized_type == "Unknown" || has_raw_payload {
        return SpkObjectExportability {
            status: SpkExportabilityStatus::BlockedUnsupportedObjectType,
            reasons: vec!["unsupported top-level object type".to_string()],
            required_source_data: if has_raw_payload {
                vec!["source object bytes".to_string()]
            } else {
                Vec::new()
            },
        };
    }

    if nested_resource_type == Some("UnknownResourceDescriptor") {
        return SpkObjectExportability {
            status: SpkExportabilityStatus::BlockedUnsupportedNestedResource,
            reasons: vec!["unsupported nested resource type".to_string()],
            required_source_data: vec!["nested resource source bytes".to_string()],
        };
    }

    if recognized_type == "SndData" {
        required_source_data.push("audio payload".to_string());
        reasons.push("audio payload is not represented completely in XML".to_string());
        return SpkObjectExportability {
            status: SpkExportabilityStatus::ExportableWithPreservedSourceData,
            reasons,
            required_source_data,
        };
    }

    if has_decode_remainder {
        required_source_data.push("decode remainder bytes".to_string());
        reasons.push("decode remainder requires source-backed preservation".to_string());
        return SpkObjectExportability {
            status: SpkExportabilityStatus::ExportableWithPreservedSourceData,
            reasons,
            required_source_data,
        };
    }

    if decoded_present {
        return SpkObjectExportability {
            status: SpkExportabilityStatus::Exportable,
            reasons,
            required_source_data,
        };
    }

    SpkObjectExportability {
        status: SpkExportabilityStatus::BlockedInvalidFieldValue,
        reasons: vec!["object body was not parsed".to_string()],
        required_source_data,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::spk_object::analyze_spk_objects;
    use crate::spk_xml::convert_spk_bytes_to_xml;
    use std::fs;
    use std::path::{Path, PathBuf};

    fn spk_reference_path(name: &str) -> PathBuf {
        Path::new("..")
            .join("docs")
            .join("SPK-XML_Tool")
            .join("references")
            .join(name)
    }

    fn load_reference_xml(name: &str) -> String {
        fs::read_to_string(spk_reference_path(name))
            .unwrap_or_else(|err| panic!("failed to read XML fixture {name}: {err}"))
    }

    fn load_reference_spk(name: &str) -> Vec<u8> {
        fs::read(spk_reference_path(name))
            .unwrap_or_else(|err| panic!("failed to read SPK fixture {name}: {err}"))
    }

    fn import_reference_xml(name: &str) -> SpkXmlImportReport {
        import_spk_xml(&load_reference_xml(name))
    }

    #[test]
    fn reference_0000462b_import_valid() {
        let report = import_reference_xml("0000462b.spk.xml");
        assert_eq!(report.overall_status, "valid");
        assert_eq!(report.object_count, 3);
        assert_eq!(report.blocked_count, 0);
        assert!(matches!(
            report.objects[0].exportability.status,
            SpkExportabilityStatus::ExportableWithPreservedSourceData
        ));
        assert!(matches!(
            report.objects[2].decoded,
            Some(SpkDecodedBody::PlayEvent(_))
        ));
    }

    #[test]
    fn reference_0004ea64_import_valid() {
        let report = import_reference_xml("0004ea64.spk.xml");
        assert_eq!(report.overall_status, "valid");
        assert!(matches!(
            report.objects[0].decoded,
            Some(SpkDecodedBody::SwitchEvent(_))
        ));
    }

    #[test]
    fn reference_51a918b9_import_valid() {
        let report = import_reference_xml("51a918b9.spk.xml");
        assert_eq!(report.overall_status, "valid");
        assert!(matches!(
            report.objects[0].decoded,
            Some(SpkDecodedBody::SwitchEvent(_))
        ));
    }

    #[test]
    fn reference_326931fb_import_preserves_logical_ids() {
        let report = import_reference_xml("326931fb.spk.xml");
        assert_eq!(report.overall_status, "valid");
        let play_body = match &report.objects[0].decoded {
            Some(SpkDecodedBody::PlayEvent(body)) => body,
            _ => panic!("expected play event"),
        };
        assert_eq!(format!("{:08x}", play_body.resource_ref), "f339c31e");
        let sample = match &report.objects[1].decoded {
            Some(SpkDecodedBody::Resource(body)) => match &body.nested {
                SpkNestedResourceBody::Sample(sample) => sample,
                _ => panic!("expected sample nested resource"),
            },
            _ => panic!("expected resource"),
        };
        assert_eq!(
            sample
                .st_tool_source_format
                .data_ref
                .map(|value| format!("{value:08x}")),
            Some("0d200c63".to_string())
        );
    }

    #[test]
    fn spk_to_xml_to_import_roundtrip_0000462b() {
        let spk = load_reference_spk("0000462b.spk");
        let xml = convert_spk_bytes_to_xml(&spk).expect("convert");
        let report = import_spk_xml(&xml);
        assert_eq!(report.overall_status, "valid");
        assert_eq!(report.object_count, 3);

        let analysis = analyze_spk_objects(&spk).expect("analyze");
        assert_eq!(report.object_count, analysis.objects.len());
        assert!(matches!(
            report.objects[2].decoded,
            Some(SpkDecodedBody::PlayEvent(_))
        ));
        let imported_sample = match &report.objects[1].decoded {
            Some(SpkDecodedBody::Resource(resource)) => match &resource.nested {
                SpkNestedResourceBody::Sample(sample) => sample,
                _ => panic!("expected sample nested resource"),
            },
            _ => panic!("expected resource object"),
        };
        assert_eq!(imported_sample.emitter_specs, vec![0x0002_267B]);
    }

    #[test]
    fn multi_event_generated_xml_imports() {
        let xml = convert_spk_bytes_to_xml(&load_reference_spk("00001655.spk")).expect("convert");
        let report = import_spk_xml(&xml);
        assert_eq!(report.overall_status, "valid");
        assert!(report.objects.iter().any(|object| {
            matches!(object.decoded, Some(SpkDecodedBody::MultiEvent(_)))
        }));
    }

    #[test]
    fn stop_event_generated_xml_imports() {
        let xml = convert_spk_bytes_to_xml(&load_reference_spk("0000418b.spk")).expect("convert");
        let report = import_spk_xml(&xml);
        assert_eq!(report.overall_status, "valid");
        assert!(report.objects.iter().any(|object| {
            matches!(object.decoded, Some(SpkDecodedBody::StopEvent(_)))
        }));
    }

    #[test]
    fn multi_event_reference_xml_imports() {
        let report = import_reference_xml("00001655.spk.xml");
        assert_eq!(report.overall_status, "valid");
        assert!(matches!(
            report.objects[0].decoded,
            Some(SpkDecodedBody::MultiEvent(_))
        ));
    }

    #[test]
    fn stop_event_reference_xml_imports() {
        let report = import_reference_xml("0000418b.spk.xml");
        assert_eq!(report.overall_status, "valid");
        assert!(matches!(
            report.objects[0].decoded,
            Some(SpkDecodedBody::StopEvent(_))
        ));
    }

    #[test]
    fn invalid_hex_id_blocks_with_field_path() {
        let xml = load_reference_xml("0004ea64.spk.xml").replace("0004ea64", "0010ZZ42");
        let report = import_spk_xml(&xml);
        assert_eq!(report.overall_status, "blocked");
        assert!(report.diagnostics.iter().any(|diag| {
            diag.message.contains("0010ZZ42") || diag.code == "invalid_field_value"
        }));
    }

    #[test]
    fn invalid_root_element_is_invalid() {
        let xml = "<NotRoot><Elem/></NotRoot>";
        let report = import_spk_xml(xml);
        assert_eq!(report.overall_status, "invalid");
        assert!(report.parse_error.is_some());
    }

    #[test]
    fn duplicate_required_field_is_ambiguous() {
        let mut xml = load_reference_xml("0000462b.spk.xml");
        xml = xml.replace("<type>SndData</type>", "<type>SndData</type><type>SndData</type>");
        let report = import_spk_xml(&xml);
        assert_eq!(report.overall_status, "blocked");
        assert!(report.diagnostics.iter().any(|diag| {
            diag.code == "ambiguous_structure" && diag.field_path.as_deref() == Some("type")
        }));
    }

    #[test]
    fn invalid_boolean_is_blocked() {
        let xml = load_reference_xml("0000462b.spk.xml")
            .replace("<bDynamic>true</bDynamic>", "<bDynamic>yes</bDynamic>");
        let report = import_spk_xml(&xml);
        assert_eq!(report.overall_status, "blocked");
        assert!(report
            .diagnostics
            .iter()
            .any(|diag| diag.code == "invalid_field_value"));
    }

    #[test]
    fn nan_float_is_blocked() {
        let xml = load_reference_xml("0000462b.spk.xml")
            .replace("<fValPitchStat>1</fValPitchStat>", "<fValPitchStat>NaN</fValPitchStat>");
        let report = import_spk_xml(&xml);
        assert_eq!(report.overall_status, "blocked");
        assert!(report.diagnostics.iter().any(|diag| {
            diag.field_path.as_deref() == Some("fValPitchStat")
        }));
    }

    #[test]
    fn unknown_top_level_is_not_fully_writable() {
        let xml = r#"<Root>
    <Elem>
        <unk1>1</unk1><unk2>2</unk2><unk3>3</unk3><unk4>4</unk4><unk5>5</unk5>
        <Id>1</Id>
        <type>Unknown</type>
        <typeDiscriminator>deadbeef</typeDiscriminator>
        <rawPayload>DEADBEEF</rawPayload>
    </Elem>
</Root>"#;
        let report = import_spk_xml(xml);
        assert_eq!(report.overall_status, "blocked");
        assert!(matches!(
            report.objects[0].exportability.status,
            SpkExportabilityStatus::BlockedUnsupportedObjectType
        ));
    }

    #[test]
    fn decode_remainder_requires_source_preservation() {
        let xml = r#"<Root>
    <Elem>
        <unk1>1</unk1><unk2>2</unk2><unk3>3</unk3><unk4>4</unk4><unk5>5</unk5>
        <Id>1</Id>
        <type>PlayEventDescriptor</type>
        <Id>00000001</Id>
        <eType>0</eType>
        <globalLimiterInfo><m_maxCount>1</m_maxCount><m_limitationRule>0</m_limitationRule></globalLimiterInfo>
        <perSoundObjectLimiterInfo><m_maxCount>1</m_maxCount><m_limitationRule>0</m_limitationRule></perSoundObjectLimiterInfo>
        <bDynamic>true</bDynamic><bLinkable>false</bLinkable><bSynthable>false</bSynthable>
        <applyVirtBehaviorWhenInaudible>0</applyVirtBehaviorWhenInaudible>
        <virtualizationLogic>0</virtualizationLogic><lPrio>0</lPrio>
        <delay><delayTime>0</delayTime><delayTimeDelta>0</delayTimeDelta></delay>
        <rtpcId>0</rtpcId><isLoopingChildResource>0</isLoopingChildResource>
        <tempoBPM>0</tempoBPM><tempoTimeSignature>0</tempoTimeSignature><playOnCue>0</playOnCue>
        <resourceRef>00000002</resourceRef>
        <fDeTuneDelta>0</fDeTuneDelta><fValPitchStat>1</fValPitchStat>
        <fFadeDuration>0</fFadeDuration><eFadeType>0</eFadeType>
        <decodeRemainder>01020304</decodeRemainder>
    </Elem>
</Root>"#;
        let report = import_spk_xml(xml);
        assert_eq!(report.overall_status, "valid");
        assert!(matches!(
            report.objects[0].exportability.status,
            SpkExportabilityStatus::ExportableWithPreservedSourceData
        ));
        assert!(report
            .objects[0]
            .exportability
            .required_source_data
            .iter()
            .any(|entry| entry.contains("remainder")));
    }

    #[test]
    fn unresolved_id_mapping_status_is_representable() {
        let exportability = SpkObjectExportability {
            status: SpkExportabilityStatus::BlockedUnresolvedIdMapping,
            reasons: vec!["unresolved ID mapping".to_string()],
            required_source_data: Vec::new(),
        };
        assert!(matches!(
            exportability.status,
            SpkExportabilityStatus::BlockedUnresolvedIdMapping
        ));
    }
}
