//! Strukturierte SPK → XML-Serialisierung (Issue #79, Integration Schritt 4).
//! Robustheit und partielle Konvertierung (Issue #81, Integration Schritt 5).
//!
//! Baut auf [`crate::spk_object`] und [`crate::spk_decode`] auf.

use crate::models::SpkConvertDiagnostic;
use crate::spk_decode::{
    SpkDecodedBody, SpkDelay, SpkEventCommonFields, SpkLimiterInfo, SpkMultiEventBody,
    SpkNestedResourceBody, SpkPlayEventBody, SpkResVolume, SpkResourceBody, SpkSampleResourceBody,
    SpkStopEventBody, SpkSwitchEventBody, SpkSwitchResourceBody, SpkToolSourceFormat,
};
use crate::spk_object::{
    analyze_spk_objects, SpkObjectAnalysisReport, SpkObjectKind, SpkParsedObject,
    SPK_TYPE_DISCRIMINATOR_OFFSET,
};
use thiserror::Error;

#[derive(Debug, Error, PartialEq, Eq)]
pub enum SpkXmlError {
    #[error("failed to analyze SPK container: {0}")]
    Analyze(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SpkConversionResult {
    pub xml: String,
    pub overall_status: String,
    pub container_object_count: usize,
    pub serialized_object_count: usize,
    pub warnings: Vec<String>,
    pub diagnostics: Vec<SpkConvertDiagnostic>,
}

pub fn convert_spk_bytes_to_xml(data: &[u8]) -> Result<String, SpkXmlError> {
    Ok(convert_spk_bytes_to_xml_with_meta(data)?.xml)
}

pub fn convert_spk_report_to_xml_with_meta(
    report: &SpkObjectAnalysisReport,
    data: &[u8],
) -> SpkConversionResult {
    let container_object_count = report.objects.len();
    let serialization = serialize_spk_report(report, data);
    let mut warnings = report.warnings.clone();
    let diagnostics = serialization.diagnostics;

    for unknown in &report.unknown_types {
        warnings.push(format!(
            "unknown object type 0x{:08X} at index {} (id 0x{:08X}, offset 0x{:X})",
            unknown.discriminator, unknown.index, unknown.object_id, unknown.file_offset
        ));
    }

    let overall_status = if diagnostics.is_empty() {
        "success".to_string()
    } else if serialization.serialized_object_count > 0 {
        "partial".to_string()
    } else {
        "failed".to_string()
    };

    SpkConversionResult {
        container_object_count,
        serialized_object_count: serialization.serialized_object_count,
        xml: serialization.xml,
        warnings,
        diagnostics,
        overall_status,
    }
}

pub fn convert_spk_bytes_to_xml_with_meta(data: &[u8]) -> Result<SpkConversionResult, SpkXmlError> {
    let report = analyze_spk_objects(data).map_err(|err| SpkXmlError::Analyze(err.to_string()))?;
    Ok(convert_spk_report_to_xml_with_meta(&report, data))
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct SpkSerializationOutcome {
    pub xml: String,
    pub serialized_object_count: usize,
    pub diagnostics: Vec<SpkConvertDiagnostic>,
}

pub fn serialize_spk_report(report: &SpkObjectAnalysisReport, data: &[u8]) -> SpkSerializationOutcome {
    let mut writer = XmlWriter::new();
    writer.open_tag("Root");
    let mut diagnostics = Vec::new();
    let mut serialized_object_count = 0usize;

    for object in &report.objects {
        let object_diagnostics = serialize_object(&mut writer, object, data);
        if object_diagnostics.is_empty() {
            serialized_object_count += 1;
        } else {
            serialized_object_count += 1;
            diagnostics.extend(object_diagnostics);
        }
    }

    writer.close_tag("Root");
    SpkSerializationOutcome {
        xml: writer.finish(),
        serialized_object_count,
        diagnostics,
    }
}

fn serialize_object(
    writer: &mut XmlWriter,
    object: &SpkParsedObject,
    data: &[u8],
) -> Vec<SpkConvertDiagnostic> {
    let mut diagnostics = Vec::new();
    writer.open_tag("Elem");
    write_common_header(writer, object);

    match &object.kind {
        SpkObjectKind::SndData => {
            if let Some(SpkDecodedBody::SndData(_)) = object.decoded.as_ref() {
                writer.text_tag("type", "SndData");
            } else {
                writer.text_tag("type", "SndData");
                serialize_raw_payload(writer, object, data);
                diagnostics.push(diagnostic_for_object(
                    "missing_decoded_body",
                    "warning",
                    format!(
                        "object at index {} (id 0x{:08X}) has no decoded SndData body; raw payload preserved",
                        object.index, object.object_id
                    ),
                    object,
                    None,
                ));
            }
        }
        SpkObjectKind::PlayEventDescriptor => {
            writer.text_tag("type", "PlayEventDescriptor");
            if let Some(SpkDecodedBody::PlayEvent(play)) = object.decoded.as_ref() {
                serialize_play_event(writer, object.object_id, play);
            } else {
                serialize_raw_payload(writer, object, data);
                diagnostics.push(diagnostic_for_object(
                    "missing_decoded_body",
                    "warning",
                    format!(
                        "object at index {} (id 0x{:08X}) has no decoded PlayEvent body; raw payload preserved",
                        object.index, object.object_id
                    ),
                    object,
                    None,
                ));
            }
        }
        SpkObjectKind::SwitchEventDescriptor => {
            writer.text_tag("type", "SwitchEventDescriptor");
            if let Some(SpkDecodedBody::SwitchEvent(switch)) = object.decoded.as_ref() {
                serialize_switch_event(writer, object.object_id, switch);
            } else {
                serialize_raw_payload(writer, object, data);
                diagnostics.push(diagnostic_for_object(
                    "missing_decoded_body",
                    "warning",
                    format!(
                        "object at index {} (id 0x{:08X}) has no decoded SwitchEvent body; raw payload preserved",
                        object.index, object.object_id
                    ),
                    object,
                    None,
                ));
            }
        }
        SpkObjectKind::MultiEventDescriptor => {
            writer.text_tag("type", "MultiEventDescriptor");
            if let Some(SpkDecodedBody::MultiEvent(multi)) = object.decoded.as_ref() {
                serialize_multi_event(writer, object.object_id, multi);
            } else {
                serialize_raw_payload(writer, object, data);
                diagnostics.push(diagnostic_for_object(
                    "missing_decoded_body",
                    "warning",
                    format!(
                        "object at index {} (id 0x{:08X}) has no decoded MultiEvent body; raw payload preserved",
                        object.index, object.object_id
                    ),
                    object,
                    None,
                ));
            }
        }
        SpkObjectKind::StopEventDescriptor => {
            writer.text_tag("type", "StopEventDescriptor");
            if let Some(SpkDecodedBody::StopEvent(stop)) = object.decoded.as_ref() {
                serialize_stop_event(writer, object.object_id, stop);
            } else {
                serialize_raw_payload(writer, object, data);
                diagnostics.push(diagnostic_for_object(
                    "missing_decoded_body",
                    "warning",
                    format!(
                        "object at index {} (id 0x{:08X}) has no decoded StopEvent body; raw payload preserved",
                        object.index, object.object_id
                    ),
                    object,
                    None,
                ));
            }
        }
        SpkObjectKind::ResourceDescriptor => {
            writer.text_tag("type", "ResourceDescriptor");
            if let Some(SpkDecodedBody::Resource(resource)) = object.decoded.as_ref() {
                diagnostics.extend(serialize_resource_descriptor(writer, object, resource));
            } else {
                serialize_raw_payload(writer, object, data);
                diagnostics.push(diagnostic_for_object(
                    "missing_decoded_body",
                    "warning",
                    format!(
                        "object at index {} (id 0x{:08X}) has no decoded Resource body; raw payload preserved",
                        object.index, object.object_id
                    ),
                    object,
                    None,
                ));
            }
        }
        SpkObjectKind::Unknown { discriminator } => {
            writer.text_tag("type", "Unknown");
            writer.text_tag("typeDiscriminator", &format_hex_ref(*discriminator));
            serialize_raw_payload(writer, object, data);
            diagnostics.push(diagnostic_for_object(
                "unknown_object_type",
                "warning",
                format!(
                    "unknown object type 0x{discriminator:08X} at index {} (id 0x{:08X}, offset 0x{:X})",
                    object.index,
                    object.object_id,
                    object.payload_offset + SPK_TYPE_DISCRIMINATOR_OFFSET
                ),
                object,
                Some(*discriminator),
            ));
        }
    }

    diagnostics.extend(serialize_decode_remainder(writer, object));
    writer.close_tag("Elem");
    diagnostics
}

fn serialize_resource_descriptor(
    writer: &mut XmlWriter,
    object: &SpkParsedObject,
    resource: &SpkResourceBody,
) -> Vec<SpkConvertDiagnostic> {
    let mut diagnostics = Vec::new();
    writer.text_tag("Id", &format_decimal(resource.descriptor_id));
    serialize_res_volume(writer, &resource.res_volume);
    writer.text_tag("bLocalised", &format_bool(resource.b_localised));
    serialize_limiter(writer, "globalLimiterInfo", &resource.global_limiter_info);
    serialize_limiter(
        writer,
        "perSoundObjectLimiterInfo",
        &resource.per_sound_object_limiter_info,
    );
    writer.text_tag("eType", &format_decimal(resource.e_type));
    writer.open_tag("pResourceDesc");
    match &resource.nested {
        SpkNestedResourceBody::Sample(sample) => {
            serialize_sample_resource(writer, sample);
        }
        SpkNestedResourceBody::Switch(switch) => {
            serialize_switch_resource(writer, switch);
        }
        SpkNestedResourceBody::Unknown { discriminator, raw } => {
            writer.text_tag("type", "UnknownResourceDescriptor");
            writer.text_tag("typeDiscriminator", &format_hex_ref(*discriminator));
            writer.text_tag("rawPayload", &format_hex(raw));
            diagnostics.push(diagnostic_for_object(
                "unknown_resource_type",
                "warning",
                format!(
                    "unknown nested resource discriminator 0x{discriminator:08X} at object index {} (id 0x{:08X})",
                    object.index, object.object_id
                ),
                object,
                Some(*discriminator),
            ));
        }
    }
    writer.close_tag("pResourceDesc");
    diagnostics
}

fn serialize_raw_payload(writer: &mut XmlWriter, object: &SpkParsedObject, data: &[u8]) {
    let payload = object_payload_slice(data, object);
    if !payload.is_empty() {
        writer.text_tag("rawPayload", &format_hex(payload));
    }
}

fn should_surface_decode_remainder(object: &SpkParsedObject) -> bool {
    object.decoded.is_none() || matches!(object.kind, SpkObjectKind::Unknown { .. })
}

fn serialize_decode_remainder(
    writer: &mut XmlWriter,
    object: &SpkParsedObject,
) -> Vec<SpkConvertDiagnostic> {
    let remainder = &object.decode_meta.remainder;
    if remainder.is_empty() || !should_surface_decode_remainder(object) {
        return Vec::new();
    }

    writer.text_tag("decodeRemainder", &format_hex(remainder));
    vec![SpkConvertDiagnostic {
        code: "object_consumed_fewer_bytes".to_string(),
        severity: "warning".to_string(),
        message: format!(
            "object at index {} (id 0x{:08X}) consumed {} bytes, {} byte(s) remain undeclared in decode",
            object.index,
            object.object_id,
            object.decode_meta.consumed_bytes,
            remainder.len()
        ),
        object_index: Some(object.index),
        object_id: Some(object.object_id),
        file_offset: Some(object.payload_offset),
        discriminator: match object.kind {
            SpkObjectKind::Unknown { discriminator } => Some(discriminator),
            _ => Some(object.common.type_discriminator),
        },
        consumed_bytes: Some(object.decode_meta.consumed_bytes),
        remaining_bytes: Some(remainder.len()),
    }]
}

fn object_payload_slice<'a>(data: &'a [u8], object: &SpkParsedObject) -> &'a [u8] {
    let start = object.payload_offset;
    let end = start.saturating_add(object.object_size as usize).min(data.len());
    if start >= data.len() || start >= end {
        &[]
    } else {
        &data[start..end]
    }
}

fn diagnostic_for_object(
    code: &str,
    severity: &str,
    message: String,
    object: &SpkParsedObject,
    discriminator: Option<u32>,
) -> SpkConvertDiagnostic {
    SpkConvertDiagnostic {
        code: code.to_string(),
        severity: severity.to_string(),
        message,
        object_index: Some(object.index),
        object_id: Some(object.object_id),
        file_offset: Some(object.payload_offset),
        discriminator,
        consumed_bytes: Some(object.decode_meta.consumed_bytes),
        remaining_bytes: if object.decode_meta.remainder.is_empty() {
            None
        } else {
            Some(object.decode_meta.remainder.len())
        },
    }
}

fn write_common_header(writer: &mut XmlWriter, object: &SpkParsedObject) {
    let common = &object.common;
    writer.text_tag("unk1", &format_decimal(common.unk1));
    writer.text_tag("unk2", &format_decimal(common.unk2));
    writer.text_tag("unk3", &format_decimal(common.unk3));
    writer.text_tag("unk4", &format_decimal(common.unk4));
    writer.text_tag("unk5", &format_decimal(common.unk5));
    writer.text_tag("Id", &format_decimal(object.object_id));
}

fn serialize_play_event(writer: &mut XmlWriter, object_id: u32, play: &SpkPlayEventBody) {
    writer.text_tag("Id", &format_hex_ref(object_id));
    serialize_event_common(writer, &play.common);
    writer.text_tag("resourceRef", &format_hex_ref(play.resource_ref));
    writer.text_tag("fDeTuneDelta", &format_float(play.f_de_tune_delta));
    writer.text_tag("fValPitchStat", &format_float(play.f_val_pitch_stat));
    writer.text_tag("fFadeDuration", &format_float(play.f_fade_duration));
    writer.text_tag("eFadeType", &format_decimal(play.e_fade_type));
}

fn serialize_switch_event(writer: &mut XmlWriter, object_id: u32, switch: &SpkSwitchEventBody) {
    writer.text_tag("Id", &format_hex_ref(object_id));
    serialize_event_common(writer, &switch.common);
    writer.text_tag("switchTypeId", &format_decimal(switch.switch_type_id));
    writer.text_tag("defaultEvent", &format_hex_ref(switch.default_event));
    writer.open_tag("m_elements");
    for element in &switch.m_elements {
        writer.open_tag("Elem");
        writer.text_tag("eventRef", &format_hex_ref(element.event_ref));
        writer.text_tag("switchValueId", &format_decimal(element.switch_value_id));
        writer.close_tag("Elem");
    }
    writer.close_tag("m_elements");
}

fn serialize_multi_event(writer: &mut XmlWriter, object_id: u32, multi: &SpkMultiEventBody) {
    writer.text_tag("Id", &format_hex_ref(object_id));
    serialize_event_common(writer, &multi.common);
    writer.open_tag("m_events");
    for event_ref in &multi.m_events {
        writer.text_tag("Elem", &format_hex_ref(*event_ref));
    }
    writer.close_tag("m_events");
}

fn serialize_stop_event(writer: &mut XmlWriter, object_id: u32, stop: &SpkStopEventBody) {
    writer.text_tag("Id", &format_hex_ref(object_id));
    serialize_event_common(writer, &stop.common);
    writer.text_tag("uEvt", &format_hex_ref(stop.u_evt));
    writer.text_tag("fFadeDuration", &format_float(stop.f_fade_duration));
    writer.text_tag("eFadeType", &format_decimal(stop.e_fade_type));
}

fn serialize_event_common(writer: &mut XmlWriter, common: &SpkEventCommonFields) {
    writer.text_tag("eType", &format_decimal(common.e_type));
    serialize_limiter(writer, "globalLimiterInfo", &common.global_limiter_info);
    serialize_limiter(
        writer,
        "perSoundObjectLimiterInfo",
        &common.per_sound_object_limiter_info,
    );
    writer.text_tag("bDynamic", &format_bool(common.b_dynamic));
    writer.text_tag("bLinkable", &format_bool(common.b_linkable));
    writer.text_tag("bSynthable", &format_bool(common.b_synthable));
    writer.text_tag(
        "applyVirtBehaviorWhenInaudible",
        &format_decimal(common.apply_virt_behavior_when_inaudible),
    );
    writer.text_tag(
        "virtualizationLogic",
        &format_decimal(common.virtualization_logic),
    );
    writer.text_tag("lPrio", &format_decimal_i32(common.l_prio));
    serialize_delay(writer, &common.delay);
    writer.text_tag("rtpcId", &format_decimal(common.rtpc_id));
    writer.text_tag(
        "isLoopingChildResource",
        &format_decimal(common.is_looping_child_resource),
    );
    writer.text_tag("tempoBPM", &format_decimal(common.tempo_bpm));
    writer.text_tag(
        "tempoTimeSignature",
        &format_decimal(common.tempo_time_signature),
    );
    writer.text_tag("playOnCue", &format_decimal(common.play_on_cue));
}

fn serialize_res_volume(writer: &mut XmlWriter, volume: &SpkResVolume) {
    writer.open_tag("resVolume");
    writer.open_tag("vol");
    writer.text_tag("m_rtpc", &format_decimal(volume.m_rtpc));
    writer.text_tag("m_volume_dB", &format_float(volume.m_volume_d_b));
    writer.close_tag("vol");
    writer.text_tag("delta_dB", &format_float(volume.delta_d_b));
    writer.text_tag("randomProbDist", &format_decimal(volume.random_prob_dist));
    writer.close_tag("resVolume");
}

fn serialize_limiter(writer: &mut XmlWriter, tag: &str, limiter: &SpkLimiterInfo) {
    writer.open_tag(tag);
    writer.text_tag("m_maxCount", &format_decimal(limiter.m_max_count));
    writer.text_tag("m_limitationRule", &format_decimal(limiter.m_limitation_rule));
    writer.close_tag(tag);
}

fn serialize_delay(writer: &mut XmlWriter, delay: &SpkDelay) {
    writer.open_tag("delay");
    writer.text_tag("delayTime", &format_decimal_i32(delay.delay_time));
    writer.text_tag("delayTimeDelta", &format_decimal_i32(delay.delay_time_delta));
    writer.close_tag("delay");
}

fn serialize_sample_resource(writer: &mut XmlWriter, sample: &SpkSampleResourceBody) {
    writer.text_tag("type", "SampleResourceDescriptor");
    serialize_emitter_specs(writer, &sample.emitter_specs);
    writer.text_tag("bLooping", &format_bool(sample.b_looping));
    writer.text_tag("bTool", &format_bool(sample.b_tool));
    writer.text_tag("bIsNotifying", &format_bool(sample.b_is_notifying));
    writer.text_tag("ulLoopByte", &format_decimal(sample.ul_loop_byte));
    writer.text_tag("ulLoopSample", &format_decimal(sample.ul_loop_sample));
    writer.text_tag("ulBitRate", &format_decimal(sample.ul_bit_rate));
    writer.text_tag(
        "ulResNotificationUserData",
        &format_decimal(sample.ul_res_notification_user_data),
    );
    writer.text_tag("CompressionFormat", &format_decimal(sample.compression_format));
    writer.text_tag("ulNbChannels", &format_decimal(sample.ul_nb_channels));
    writer.text_tag("ulFreq", &format_decimal(sample.ul_freq));
    serialize_tool_source_format(writer, &sample.st_tool_source_format);
    serialize_wave_marker_list(writer, &sample.st_wave_marker_list);
    writer.text_tag(
        "autoDuckingSetPresetEventId",
        &format_decimal(sample.auto_ducking_set_preset_event_id),
    );
    writer.text_tag("busId", &format_decimal(sample.bus_id));
    serialize_platform_properties(writer, &sample.platform_specific_properties);
    writer.text_tag(
        "ulAttackLengthSample",
        &format_decimal(sample.ul_attack_length_sample),
    );
    writer.text_tag(
        "ulAttackLengthByte",
        &format_decimal(sample.ul_attack_length_byte),
    );
    writer.text_tag(
        "ulLoopLengthSample",
        &format_decimal(sample.ul_loop_length_sample),
    );
    writer.text_tag("ulLoopLengthByte", &format_decimal(sample.ul_loop_length_byte));
}

fn serialize_switch_resource(writer: &mut XmlWriter, switch: &SpkSwitchResourceBody) {
    writer.text_tag("type", "SwitchResourceDescriptor");
    serialize_emitter_specs(writer, &switch.emitter_specs);
    writer.open_tag("m_elements");
    for element in &switch.m_elements {
        writer.open_tag("Elem");
        writer.text_tag("resourceId", &format_decimal(element.resource_id));
        writer.text_tag("switchValueId", &format_decimal(element.switch_value_id));
        writer.close_tag("Elem");
    }
    writer.close_tag("m_elements");
    writer.text_tag("switchTypeId", &format_decimal(switch.switch_type_id));
    writer.text_tag(
        "defaultSwitchValueId",
        &format_decimal(switch.default_switch_value_id),
    );
    writer.text_tag("bDynamic", &format_bool(switch.b_dynamic));
}

fn serialize_emitter_specs(writer: &mut XmlWriter, specs: &[u32]) {
    if specs.is_empty() {
        writer.empty_tag("emitterSpecs");
        return;
    }
    writer.open_tag("emitterSpecs");
    for value in specs {
        writer.text_tag("Elem", &format_hex_ref(*value));
    }
    writer.close_tag("emitterSpecs");
}

fn serialize_tool_source_format(writer: &mut XmlWriter, format: &SpkToolSourceFormat) {
    writer.open_tag("stToolSourceFormat");
    writer.text_tag("lTransferRate", &format_decimal_i32(format.l_transfer_rate));
    writer.text_tag("ulNbBytes", &format_decimal(format.ul_nb_bytes));
    writer.text_tag("ulNbSamples", &format_decimal(format.ul_nb_samples));
    writer.text_tag("isMTTInterlaced", &format_decimal(format.is_mtt_interlaced));
    writer.text_tag("bStream", &format_bool(format.b_stream));
    if let Some(streaming) = &format.streaming {
        writer.text_tag("bZeroLatency", &format_bool(streaming.b_zero_latency));
        writer.text_tag(
            "ZLMemPartInBytes",
            &format_decimal(streaming.zl_mem_part_in_bytes),
        );
        writer.text_tag("ulOffsetData", &format_decimal(streaming.ul_offset_data));
        writer.text_tag("dataId", &format_decimal(streaming.data_id));
        writer.text_tag("streamRef", &format_hex_ref(streaming.stream_ref));
        writer.text_tag(
            "uSndDataZeroLatencyMemPart",
            &format_hex_ref(streaming.u_snd_data_zero_latency_mem_part),
        );
    } else if let Some(data_ref) = format.data_ref {
        writer.text_tag("dataRef", &format_hex_ref(data_ref));
    }
    writer.close_tag("stToolSourceFormat");
}

fn serialize_wave_marker_list(writer: &mut XmlWriter, markers: &crate::spk_decode::SpkWaveMarkerList) {
    writer.open_tag("stWaveMarkerList");
    if markers.string_pool.is_empty() {
        writer.empty_tag("stringPool");
    } else {
        writer.open_tag("stringPool");
        for entry in &markers.string_pool {
            writer.text_tag("Elem", entry);
        }
        writer.close_tag("stringPool");
    }
    if markers.wave_markers.is_empty() {
        writer.empty_tag("m_waveMarkers");
    } else {
        writer.open_tag("m_waveMarkers");
        for marker in &markers.wave_markers {
            writer.text_tag("Elem", &format_float(*marker));
        }
        writer.close_tag("m_waveMarkers");
    }
    writer.close_tag("stWaveMarkerList");
}

fn serialize_platform_properties(
    writer: &mut XmlWriter,
    props: &crate::spk_decode::SpkPlatformSpecificProperties,
) {
    writer.open_tag("platformSpecificProperties");
    writer.text_tag("size", &format_decimal(props.size));
    writer.text_tag("isBlob", &format_bool(props.is_blob));
    writer.text_tag("unk1", &format_decimal(props.unk1));
    if let Some(raw_size) = props.raw_size {
        writer.text_tag("rawSize", &format_decimal(raw_size));
    }
    writer.close_tag("platformSpecificProperties");
}

fn format_hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02X}")).collect()
}

fn format_decimal(value: u32) -> String {
    value.to_string()
}

fn format_decimal_i32(value: i32) -> String {
    value.to_string()
}

fn format_hex_ref(value: u32) -> String {
    format!("{value:08x}")
}

fn format_bool(value: bool) -> String {
    if value {
        "true".to_string()
    } else {
        "false".to_string()
    }
}

fn format_float(value: f32) -> String {
    if value.fract() == 0.0 && value.is_finite() {
        format_decimal_i32(value as i32)
    } else {
        value.to_string()
    }
}

struct XmlWriter {
    output: String,
    indent: usize,
}

impl XmlWriter {
    fn new() -> Self {
        Self {
            output: String::new(),
            indent: 0,
        }
    }

    fn finish(self) -> String {
        self.output
    }

    fn write_indent(&mut self) {
        for _ in 0..self.indent {
            self.output.push_str("    ");
        }
    }

    fn open_tag(&mut self, name: &str) {
        self.write_indent();
        self.output.push('<');
        self.output.push_str(name);
        self.output.push_str(">\n");
        self.indent += 1;
    }

    fn close_tag(&mut self, name: &str) {
        self.indent -= 1;
        self.write_indent();
        self.output.push_str("</");
        self.output.push_str(name);
        self.output.push_str(">\n");
    }

    fn empty_tag(&mut self, name: &str) {
        self.write_indent();
        self.output.push('<');
        self.output.push_str(name);
        self.output.push_str("/>\n");
    }

    fn text_tag(&mut self, name: &str, value: &str) {
        self.write_indent();
        self.output.push('<');
        self.output.push_str(name);
        self.output.push('>');
        self.output.push_str(&escape_xml_text(value));
        self.output.push_str("</");
        self.output.push_str(name);
        self.output.push_str(">\n");
    }
}

fn escape_xml_text(value: &str) -> String {
    let mut escaped = String::with_capacity(value.len());
    for ch in value.chars() {
        match ch {
            '&' => escaped.push_str("&amp;"),
            '<' => escaped.push_str("&lt;"),
            '>' => escaped.push_str("&gt;"),
            '"' => escaped.push_str("&quot;"),
            '\'' => escaped.push_str("&apos;"),
            other => escaped.push(other),
        }
    }
    escaped
}

/// Validates that SPK converter XML output is well-formed and has a `<Root>` element.
pub fn validate_spk_xml_well_formed(xml: &str) -> Result<(), String> {
    let nodes = xml_well_formed::parse_xml_document(xml)?;
    if !nodes.iter().any(|node| node.tag == "Root") {
        return Err("missing Root element".to_string());
    }
    Ok(())
}

pub(crate) mod xml_well_formed {
    #[derive(Debug, Clone, PartialEq, Eq)]
    pub enum XmlNodeValue {
        Text(String),
        Children(Vec<XmlNode>),
    }

    #[derive(Debug, Clone, PartialEq, Eq)]
    pub struct XmlNode {
        pub tag: String,
        pub value: XmlNodeValue,
    }

    #[derive(Debug, Clone, PartialEq, Eq)]
    enum XmlToken {
        Open(String),
        Close(String),
        Empty(String),
        Text(String),
    }

    pub fn parse_xml_document(xml: &str) -> Result<Vec<XmlNode>, String> {
        let tokens = tokenize_xml(xml)?;
        let (nodes, consumed) = parse_nodes(&tokens, 0, None)?;
        if consumed != tokens.len() {
            return Err("unexpected trailing tokens after root".to_string());
        }
        Ok(nodes)
    }

    fn parse_nodes(
        tokens: &[XmlToken],
        start: usize,
        until_close: Option<&str>,
    ) -> Result<(Vec<XmlNode>, usize), String> {
        let mut nodes = Vec::new();
        let mut index = start;

        while index < tokens.len() {
            match &tokens[index] {
                XmlToken::Open(tag) => {
                    index += 1;
                    let (children, next) = parse_nodes(tokens, index, Some(tag))?;
                    index = next;
                    let value = if children.len() == 1 {
                        if let XmlNodeValue::Text(text) = &children[0].value {
                            XmlNodeValue::Text(text.clone())
                        } else {
                            XmlNodeValue::Children(children)
                        }
                    } else {
                        XmlNodeValue::Children(children)
                    };
                    nodes.push(XmlNode {
                        tag: tag.clone(),
                        value,
                    });
                }
                XmlToken::Empty(tag) => {
                    nodes.push(XmlNode {
                        tag: tag.clone(),
                        value: XmlNodeValue::Children(Vec::new()),
                    });
                    index += 1;
                }
                XmlToken::Text(text) => {
                    nodes.push(XmlNode {
                        tag: String::new(),
                        value: XmlNodeValue::Text(text.clone()),
                    });
                    index += 1;
                }
                XmlToken::Close(tag) => {
                    if let Some(expected) = until_close {
                        if tag != expected {
                            return Err(format!(
                                "closing tag </{tag}> does not match opening <{expected}>"
                            ));
                        }
                        return Ok((nodes, index + 1));
                    }
                    return Err(format!("unexpected closing tag </{tag}>"));
                }
            }
        }

        if let Some(expected) = until_close {
            return Err(format!("unclosed tag <{expected}>"));
        }

        Ok((nodes, index))
    }

    fn tokenize_xml(xml: &str) -> Result<Vec<XmlToken>, String> {
        let mut tokens = Vec::new();
        let mut index = 0;
        let bytes = xml.as_bytes();

        while index < bytes.len() {
            if bytes[index].is_ascii_whitespace() {
                index += 1;
                continue;
            }
            if bytes[index] != b'<' {
                let start = index;
                while index < bytes.len() && bytes[index] != b'<' {
                    index += 1;
                }
                let text = std::str::from_utf8(&bytes[start..index])
                    .map_err(|_| "invalid utf-8 in text".to_string())?
                    .trim();
                if !text.is_empty() {
                    tokens.push(XmlToken::Text(text.to_string()));
                }
                continue;
            }

            let close = bytes[index + 1] == b'/';
            let tag_start = if close { index + 2 } else { index + 1 };
            let tag_end = bytes[tag_start..]
                .iter()
                .position(|byte| *byte == b'>' || *byte == b' ' || *byte == b'/')
                .ok_or_else(|| "unterminated tag".to_string())?
                + tag_start;
            let mut tag = String::from_utf8(bytes[tag_start..tag_end].to_vec())
                .map_err(|_| "invalid utf-8 in tag".to_string())?;

            let mut cursor = tag_end;
            while cursor < bytes.len() && bytes[cursor].is_ascii_whitespace() {
                cursor += 1;
            }
            let self_closing = bytes[cursor] == b'/';
            if self_closing {
                cursor += 1;
            }
            if bytes[cursor] != b'>' {
                return Err(format!("malformed tag for {tag}"));
            }
            cursor += 1;

            if close {
                tokens.push(XmlToken::Close(tag));
            } else if self_closing {
                if tag.ends_with('/') {
                    tag.pop();
                }
                tokens.push(XmlToken::Empty(tag));
            } else {
                tokens.push(XmlToken::Open(tag));
            }
            index = cursor;
        }

        Ok(tokens)
    }
}

#[cfg(test)]
mod tests {
    use super::xml_well_formed::{parse_xml_document, XmlNode, XmlNodeValue};
    use super::*;
    use crate::spk_container::{parse_spk_container, SPK_MAGIC};
    use crate::spk_object::{
        analyze_spk_container_objects, DISCRIMINATOR_PLAY_EVENT, DISCRIMINATOR_RESOURCE,
        SPK_OBJECT_HEADER_PREFIX,
    };
    use std::collections::BTreeMap;
    use std::fs;
    use std::path::{Path, PathBuf};

    fn spk_reference_path(name: &str) -> PathBuf {
        Path::new("..")
            .join("docs")
            .join("SPK-XML_Tool")
            .join("references")
            .join(name)
    }

    fn load_reference_spk(name: &str) -> Vec<u8> {
        let path = spk_reference_path(name);
        fs::read(&path).unwrap_or_else(|err| panic!("failed to read SPK fixture {name}: {err}"))
    }

    fn load_reference_xml(name: &str) -> String {
        let path = spk_reference_path(name);
        fs::read_to_string(&path)
            .unwrap_or_else(|err| panic!("failed to read XML fixture {name}: {err}"))
    }

    fn convert_reference_spk(name: &str) -> String {
        convert_spk_bytes_to_xml(&load_reference_spk(name))
            .unwrap_or_else(|err| panic!("failed to convert SPK {name}: {err}"))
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

    fn child_map(node: &XmlNode) -> BTreeMap<&str, &XmlNode> {
        let mut map = BTreeMap::new();
        for child in children_of(node) {
            map.insert(child.tag.as_str(), child);
        }
        map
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

    fn child_children<'a>(node: &'a XmlNode, tag: &str) -> Option<&'a [XmlNode]> {
        children_of(node)
            .iter()
            .find(|child| child.tag == tag)
            .and_then(|child| match &child.value {
                XmlNodeValue::Children(children) => Some(children.as_slice()),
                XmlNodeValue::Text(_) => None,
            })
    }

    fn find_child_node<'a>(node: &'a XmlNode, tag: &str) -> Option<&'a XmlNode> {
        children_of(node).iter().find(|child| child.tag == tag)
    }

    fn nested_resource_type(elem: &XmlNode) -> Option<String> {
        let p_resource = find_child_node(elem, "pResourceDesc")?;
        child_text(p_resource, "type")
    }

    fn normalize_scalar(value: &str) -> String {
        if let Ok(int_value) = value.parse::<i64>() {
            return int_value.to_string();
        }
        if let Ok(float_value) = value.parse::<f32>() {
            if float_value.fract() == 0.0 && float_value.is_finite() {
                return (float_value as i64).to_string();
            }
            return float_value.to_string();
        }
        value.to_string()
    }

    fn assert_nodes_semantically_equal(
        generated: &[XmlNode],
        reference: &[XmlNode],
        ignore_tags: &[&str],
    ) {
        assert_eq!(
            generated.len(),
            reference.len(),
            "top-level Elem count mismatch"
        );

        for (gen_elem, ref_elem) in generated.iter().zip(reference.iter()) {
            assert_eq!(gen_elem.tag, "Elem");
            assert_eq!(ref_elem.tag, "Elem");
            assert_nodes_equal(gen_elem, ref_elem, ignore_tags);
        }
    }

    fn assert_nodes_equal(generated: &XmlNode, reference: &XmlNode, ignore_tags: &[&str]) {
        assert_eq!(generated.tag, reference.tag, "tag mismatch");

        match (&generated.value, &reference.value) {
            (XmlNodeValue::Text(gen), XmlNodeValue::Text(reference)) => {
                assert_eq!(
                    normalize_scalar(gen),
                    normalize_scalar(reference),
                    "text mismatch for <{}>",
                    generated.tag
                );
            }
            (XmlNodeValue::Children(gen_children), XmlNodeValue::Children(ref_children)) => {
                let gen_filtered: Vec<_> = gen_children
                    .iter()
                    .filter(|child| !ignore_tags.contains(&child.tag.as_str()))
                    .collect();
                let ref_filtered: Vec<_> = ref_children
                    .iter()
                    .filter(|child| !ignore_tags.contains(&child.tag.as_str()))
                    .collect();
                assert_eq!(
                    gen_filtered.len(),
                    ref_filtered.len(),
                    "child count mismatch under <{}>",
                    generated.tag
                );
                for (gen_child, ref_child) in gen_filtered.iter().zip(ref_filtered.iter()) {
                    assert_eq!(
                        gen_child.tag, ref_child.tag,
                        "child tag mismatch under <{}>",
                        generated.tag
                    );
                    assert_nodes_equal(gen_child, ref_child, ignore_tags);
                }
            }
            _ => panic!("structure mismatch for <{}>", generated.tag),
        }
    }

    fn parse_and_get_elems(xml: &str) -> Vec<XmlNode> {
        let nodes = parse_xml_document(xml).expect("generated XML should be well-formed");
        find_root_children(&nodes)
            .expect("Root children")
            .iter()
            .filter(|node| node.tag == "Elem")
            .cloned()
            .collect()
    }

    fn assert_semantic_xml_eq(generated_xml: &str, reference_xml: &str) {
        let generated_elems = parse_and_get_elems(generated_xml);
        let reference_elems = parse_and_get_elems(reference_xml);
        assert_nodes_semantically_equal(&generated_elems, &reference_elems, &[]);
    }

    fn assert_semantic_xml_eq_ignoring(generated_xml: &str, reference_xml: &str, ignore: &[&str]) {
        let generated_elems = parse_and_get_elems(generated_xml);
        let reference_elems = parse_and_get_elems(reference_xml);
        assert_nodes_semantically_equal(&generated_elems, &reference_elems, ignore);
    }

    #[test]
    fn reference_0000462b_semantic_xml_match() {
        let generated = convert_reference_spk("0000462b.spk");
        let reference = load_reference_xml("0000462b.spk.xml");
        assert_semantic_xml_eq_ignoring(&generated, &reference, &["rawSize"]);
    }

    #[test]
    fn reference_0004ea64_semantic_xml_match() {
        let generated = convert_reference_spk("0004ea64.spk");
        let reference = load_reference_xml("0004ea64.spk.xml");
        assert_semantic_xml_eq_ignoring(&generated, &reference, &["rawSize"]);
    }

    #[test]
    fn reference_51a918b9_semantic_xml_match() {
        let generated = convert_reference_spk("51a918b9.spk");
        let reference = load_reference_xml("51a918b9.spk.xml");
        assert_semantic_xml_eq_ignoring(&generated, &reference, &["rawSize"]);
    }

    #[test]
    fn reference_issue90_multi_event_spks_semantic_xml_match() {
        for name in [
            "00001623.spk",
            "00001655.spk",
            "000043a6.spk",
            "0000246d.spk",
            "00004165.spk",
            "001288d8.spk",
        ] {
            let generated = convert_reference_spk(name);
            let reference = load_reference_xml(&format!("{name}.xml"));
            assert_semantic_xml_eq(&generated, &reference);
        }
    }

    #[test]
    fn reference_issue91_stop_event_spks_semantic_xml_match() {
        for name in [
            "0000438f.spk",
            "00001594.spk",
            "00001601.spk",
            "00001c30.spk",
            "000015c2.spk",
            "0000418b.spk",
        ] {
            let generated = convert_reference_spk(name);
            let reference = load_reference_xml(&format!("{name}.xml"));
            assert_semantic_xml_eq(&generated, &reference);
        }
    }

    #[test]
    fn reference_issue86_spks_semantic_xml_match() {
        for name in [
            "000deb12.spk",
            "0001a4a2.spk",
            "000226ab.spk",
            "0004d660.spk",
            "00127cef.spk",
            "00128654.spk",
        ] {
            let generated = convert_reference_spk(name);
            let reference = load_reference_xml(&format!("{name}.xml"));
            validate_spk_xml_well_formed(&generated)
                .unwrap_or_else(|err| panic!("{name} generated XML must be well-formed: {err}"));

            let generated_elems = parse_and_get_elems(&generated);
            let reference_elems = parse_and_get_elems(&reference);
            assert_eq!(
                generated_elems.len(),
                reference_elems.len(),
                "{name} top-level Elem count mismatch"
            );
            for (gen_elem, ref_elem) in generated_elems.iter().zip(reference_elems.iter()) {
                if nested_resource_type(ref_elem).as_deref()
                    != Some("SampleResourceDescriptor")
                {
                    continue;
                }
                assert_nodes_equal(gen_elem, ref_elem, &["rawSize"]);
            }
        }
    }

    #[test]
    fn reference_326931fb_well_formed_without_id_mapping() {
        let generated = convert_reference_spk("326931fb.spk");
        parse_xml_document(&generated).expect("326931fb generated XML must be well-formed");

        let reference = load_reference_xml("326931fb.spk.xml");
        let ignore = &[
            "Id",
            "resourceRef",
            "dataRef",
            "resVolume",
            "m_volume_dB",
            "rawSize",
        ];
        assert_semantic_xml_eq_ignoring(&generated, &reference, ignore);

        let generated_elems = parse_and_get_elems(&generated);
        let play = &generated_elems[0];
        assert_eq!(child_text(play, "resourceRef").as_deref(), Some("9449df18"));

        let resource = &generated_elems[1];
        let p_resource = find_child_node(resource, "pResourceDesc").expect("pResourceDesc");
        let tool_format = find_child_node(p_resource, "stToolSourceFormat").expect("tool format");
        let data_ref = child_text(tool_format, "dataRef").expect("dataRef");
        assert_eq!(data_ref, "264f7e99");

        let reference_elems = parse_and_get_elems(&reference);
        let ref_play = &reference_elems[0];
        assert_eq!(child_text(ref_play, "resourceRef").as_deref(), Some("f339c31e"));
    }

    #[test]
    fn switch_event_diff_ea64_51a9_in_xml() {
        let ea64 = convert_reference_spk("0004ea64.spk");
        let b9 = convert_reference_spk("51a918b9.spk");

        let ea64_elems = parse_and_get_elems(&ea64);
        let b9_elems = parse_and_get_elems(&b9);

        let ea64_switch = &ea64_elems[0];
        let b9_switch = &b9_elems[0];

        let ea64_elements = child_children(ea64_switch, "m_elements").expect("ea64 m_elements");
        let b9_elements = child_children(b9_switch, "m_elements").expect("b9 m_elements");

        let ea64_switch_ids: Vec<String> = ea64_elements
            .iter()
            .map(|elem| child_text(elem, "switchValueId").expect("switchValueId"))
            .collect();
        let b9_switch_ids: Vec<String> = b9_elements
            .iter()
            .map(|elem| child_text(elem, "switchValueId").expect("switchValueId"))
            .collect();
        assert_eq!(ea64_switch_ids, b9_switch_ids);

        let ea64_refs: Vec<String> = ea64_elements
            .iter()
            .map(|elem| child_text(elem, "eventRef").expect("eventRef"))
            .collect();
        let b9_refs: Vec<String> = b9_elements
            .iter()
            .map(|elem| child_text(elem, "eventRef").expect("eventRef"))
            .collect();
        assert_ne!(ea64_refs, b9_refs);
        assert_eq!(b9_refs, vec!["933b99d6"; 4]);
        assert_eq!(
            child_text(b9_switch, "defaultEvent").as_deref(),
            Some("933b99d6")
        );
    }

    #[test]
    fn snd_data_has_no_audio_payload_in_xml() {
        let generated = convert_reference_spk("0000462b.spk");
        assert!(!generated.contains("OggS"));
        let elems = parse_and_get_elems(&generated);
        let snd = &elems[0];
        assert_eq!(child_text(snd, "type").as_deref(), Some("SndData"));
        assert_eq!(child_map(snd).len(), 7);
    }

    #[test]
    fn switch_resource_has_14_elements_in_ea64_xml() {
        let generated = convert_reference_spk("0004ea64.spk");
        let elems = parse_and_get_elems(&generated);
        let switch_resource = elems
            .iter()
            .find(|elem| nested_resource_type(elem).as_deref() == Some("SwitchResourceDescriptor"))
            .expect("switch resource");
        let p_resource = find_child_node(switch_resource, "pResourceDesc").expect("pResourceDesc");
        let elements = child_children(p_resource, "m_elements").expect("m_elements");
        assert_eq!(elements.len(), 14);
    }

    #[test]
    fn sample_resource_has_empty_wave_marker_list() {
        let generated = convert_reference_spk("0000462b.spk");
        assert!(generated.contains("<stWaveMarkerList>"));
        assert!(generated.contains("<stringPool/>"));
        assert!(generated.contains("<m_waveMarkers/>"));
    }

    #[test]
    fn localized_flag_326931fb() {
        let generated = convert_reference_spk("326931fb.spk");
        let elems = parse_and_get_elems(&generated);
        let resource = &elems[1];
        assert_eq!(child_text(resource, "bLocalised").as_deref(), Some("true"));
    }

    #[test]
    fn non_localized_flag_462b() {
        let generated = convert_reference_spk("0000462b.spk");
        let elems = parse_and_get_elems(&generated);
        let resource = &elems[1];
        assert_eq!(child_text(resource, "bLocalised").as_deref(), Some("false"));
    }

    #[test]
    fn format_helpers() {
        assert_eq!(format_decimal(17953), "17953");
        assert_eq!(format_hex_ref(0x0000_462B), "0000462b");
        assert_eq!(format_float(1.0), "1");
        assert_eq!(format_float(-20.0), "-20");
        assert_eq!(format_hex(&[0xDE, 0xAD]), "DEAD");
    }

    #[test]
    fn convert_with_meta_returns_object_count_and_xml() {
        let data = load_reference_spk("0000462b.spk");
        let result = convert_spk_bytes_to_xml_with_meta(&data).expect("conversion should succeed");
        assert!(!result.xml.is_empty());
        assert!(result.container_object_count > 0);
        assert_eq!(result.serialized_object_count, result.container_object_count);
        assert_eq!(result.overall_status, "success");
        parse_xml_document(&result.xml).expect("generated XML must be well-formed");
    }

    #[test]
    fn unknown_object_type_produces_partial_xml() {
        let mut data = vec![0u8; 96];
        data[0..4].copy_from_slice(&SPK_MAGIC.to_le_bytes());
        data[4..8].copy_from_slice(&2u32.to_le_bytes());
        data[8..12].copy_from_slice(&0x1111_1111u32.to_le_bytes());
        data[12..16].copy_from_slice(&0x2222_2222u32.to_le_bytes());

        let first_size_offset = 16;
        data[first_size_offset..first_size_offset + 4].copy_from_slice(&36u32.to_le_bytes());
        let first_payload = first_size_offset + 4;
        write_test_header(&mut data[first_payload..first_payload + 36], DISCRIMINATOR_PLAY_EVENT);

        let second_size_offset = first_payload + 36;
        data[second_size_offset..second_size_offset + 4].copy_from_slice(&36u32.to_le_bytes());
        let second_payload = second_size_offset + 4;
        write_test_header(&mut data[second_payload..second_payload + 36], 0xDEAD_BEEF);

        let result = convert_spk_bytes_to_xml_with_meta(&data).expect("partial conversion");
        assert_eq!(result.overall_status, "partial");
        assert_eq!(result.container_object_count, 2);
        assert_eq!(result.serialized_object_count, 2);
        assert!(result.diagnostics.iter().any(|d| d.code == "unknown_object_type"));
        let elems = parse_and_get_elems(&result.xml);
        assert_eq!(elems.len(), 2);
        assert_eq!(child_text(&elems[1], "type").as_deref(), Some("Unknown"));
        assert!(child_text(&elems[1], "rawPayload").is_some());
    }

    #[test]
    fn unknown_nested_resource_produces_partial_xml() {
        let mut payload = vec![0u8; 96];
        write_resource_test_header(&mut payload, DISCRIMINATOR_RESOURCE);
        payload[0x48..0x4C].copy_from_slice(&1u32.to_le_bytes());
        payload[0x4C..0x50].copy_from_slice(&0xDEAD_BEEFu32.to_le_bytes());
        payload[0x50..0x54].copy_from_slice(&[0xAA, 0xBB, 0xCC, 0xDD]);

        let mut data = vec![0u8; 16 + payload.len()];
        data[0..4].copy_from_slice(&SPK_MAGIC.to_le_bytes());
        data[4..8].copy_from_slice(&1u32.to_le_bytes());
        data[8..12].copy_from_slice(&0x1234_5678u32.to_le_bytes());
        data[12..16].copy_from_slice(&(payload.len() as u32).to_le_bytes());
        data[16..16 + payload.len()].copy_from_slice(&payload);

        let result = convert_spk_bytes_to_xml_with_meta(&data).expect("partial conversion");
        assert_eq!(result.overall_status, "partial");
        assert!(result
            .diagnostics
            .iter()
            .any(|d| d.code == "unknown_resource_type"));
        assert!(result.xml.contains("UnknownResourceDescriptor"));
    }

    #[test]
    fn invalid_magic_still_fails() {
        let data = vec![0u8; 16];
        let err = convert_spk_bytes_to_xml_with_meta(&data).expect_err("invalid magic");
        assert!(matches!(err, SpkXmlError::Analyze(_)));
    }

    #[test]
    fn payload_too_small_object_serializes_as_unknown() {
        let mut data = vec![0u8; 36];
        data[0..4].copy_from_slice(&SPK_MAGIC.to_le_bytes());
        data[4..8].copy_from_slice(&1u32.to_le_bytes());
        data[8..12].copy_from_slice(&0x0000_00ABu32.to_le_bytes());
        data[12..16].copy_from_slice(&20u32.to_le_bytes());

        let container = parse_spk_container(&data).expect("container should parse");
        let report = analyze_spk_container_objects(&data, &container.objects);
        let outcome = serialize_spk_report(&report, &data);
        assert_eq!(outcome.serialized_object_count, 1);
        assert!(outcome.diagnostics.iter().any(|d| d.code == "unknown_object_type"));
    }

    #[test]
    fn reference_spks_end_to_end_well_formed() {
        for name in [
            "0000462b.spk",
            "0004ea64.spk",
            "51a918b9.spk",
            "326931fb.spk",
            "000deb12.spk",
            "0001a4a2.spk",
            "000226ab.spk",
            "0004d660.spk",
            "00127cef.spk",
            "00128654.spk",
        ] {
            let data = load_reference_spk(name);
            let result =
                convert_spk_bytes_to_xml_with_meta(&data).unwrap_or_else(|err| {
                    panic!("failed to convert reference SPK {name}: {err}")
                });
            validate_spk_xml_well_formed(&result.xml)
                .unwrap_or_else(|err| panic!("{name} XML not well-formed: {err}"));
        }
    }

    #[test]
    fn reference_spks_conversion_is_reproducible() {
        for name in [
            "0000462b.spk",
            "0004ea64.spk",
            "51a918b9.spk",
            "326931fb.spk",
            "000deb12.spk",
            "0001a4a2.spk",
            "000226ab.spk",
            "0004d660.spk",
            "00127cef.spk",
            "00128654.spk",
        ] {
            let data = load_reference_spk(name);
            let first = convert_spk_bytes_to_xml_with_meta(&data)
                .unwrap_or_else(|err| panic!("first conversion failed for {name}: {err}"));
            let second = convert_spk_bytes_to_xml_with_meta(&data)
                .unwrap_or_else(|err| panic!("second conversion failed for {name}: {err}"));
            assert_eq!(
                first.xml, second.xml,
                "conversion output must be reproducible for {name}"
            );
            assert_eq!(first.overall_status, second.overall_status);
        }
    }

    #[test]
    fn reference_supported_spks_reference_field_integrity() {
        for name in ["0000462b.spk", "0004ea64.spk", "51a918b9.spk"] {
            let generated = convert_reference_spk(name);
            let reference = load_reference_xml(&format!("{name}.xml"));
            assert_semantic_xml_eq_ignoring(&generated, &reference, &["rawSize"]);
            validate_spk_xml_well_formed(&generated).expect("generated XML must be well-formed");

            let generated_elems = parse_and_get_elems(&generated);
            let reference_elems = parse_and_get_elems(&reference);
            for (gen_elem, ref_elem) in generated_elems.iter().zip(reference_elems.iter()) {
                for field in [
                    "resourceRef",
                    "eventRef",
                    "resourceId",
                    "switchValueId",
                    "defaultEvent",
                    "defaultSwitchValueId",
                ] {
                    assert_eq!(
                        child_text(gen_elem, field),
                        child_text(ref_elem, field),
                        "{field} mismatch in {name}"
                    );
                }
            }
        }
    }

    #[test]
    fn save_roundtrip_validates_written_xml() {
        let xml = convert_reference_spk("0000462b.spk");
        let dir = std::env::temp_dir().join(format!(
            "spk_save_roundtrip_{}",
            std::process::id()
        ));
        std::fs::create_dir_all(&dir).expect("temp dir");
        let path = dir.join("roundtrip.xml");
        std::fs::write(&path, xml.as_bytes()).expect("write temp xml");
        let written = std::fs::read_to_string(&path).expect("read back temp xml");
        validate_spk_xml_well_formed(&written).expect("saved xml must be well-formed");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn reference_326931fb_no_panic_end_to_end() {
        let data = load_reference_spk("326931fb.spk");
        let result = convert_spk_bytes_to_xml_with_meta(&data)
            .expect("326931fb conversion must not fail at container level");
        assert!(
            result.overall_status == "success" || result.overall_status == "partial",
            "unexpected status: {}",
            result.overall_status
        );
        validate_spk_xml_well_formed(&result.xml).expect("326931fb XML must be well-formed");

        let generated_elems = parse_and_get_elems(&result.xml);
        let play = &generated_elems[0];
        assert_eq!(child_text(play, "resourceRef").as_deref(), Some("9449df18"));
    }

    #[test]
    fn validate_spk_xml_well_formed_rejects_malformed_input() {
        let err = validate_spk_xml_well_formed("<Root><Elem></Root>").expect_err("malformed");
        assert!(!err.is_empty());
    }

    fn write_test_header(payload: &mut [u8], type_discriminator: u32) {
        payload[0..4].copy_from_slice(&SPK_OBJECT_HEADER_PREFIX.to_le_bytes());
        payload[4..8].copy_from_slice(&1u32.to_le_bytes());
        payload[8..12].copy_from_slice(&2u32.to_le_bytes());
        payload[12..16].copy_from_slice(&3u32.to_le_bytes());
        payload[16..20].copy_from_slice(&4u32.to_le_bytes());
        payload[20..24].copy_from_slice(&5u32.to_le_bytes());
        payload[24..28].copy_from_slice(&2u32.to_le_bytes());
        payload[28..32].copy_from_slice(&type_discriminator.to_le_bytes());
        payload[32..36].copy_from_slice(&0x1234_5678u32.to_le_bytes());
    }

    fn write_resource_test_header(payload: &mut [u8], type_discriminator: u32) {
        payload[0..4].copy_from_slice(&SPK_OBJECT_HEADER_PREFIX.to_le_bytes());
        payload[4..8].copy_from_slice(&1u32.to_le_bytes());
        payload[8..12].copy_from_slice(&2u32.to_le_bytes());
        payload[12..16].copy_from_slice(&3u32.to_le_bytes());
        payload[16..20].copy_from_slice(&4u32.to_le_bytes());
        payload[20..24].copy_from_slice(&5u32.to_le_bytes());
        payload[24..28].copy_from_slice(&2u32.to_le_bytes());
        payload[28..32].copy_from_slice(&type_discriminator.to_le_bytes());
        payload[32..36].copy_from_slice(&0x1234_5678u32.to_le_bytes());
        payload[36..40].copy_from_slice(&0x1234_5678u32.to_le_bytes());
        payload[0x14..0x18].copy_from_slice(&0x2000_0000u32.to_le_bytes());
    }
}
