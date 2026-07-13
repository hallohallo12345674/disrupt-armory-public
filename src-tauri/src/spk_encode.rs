//! SPK descriptor/resource encoder (Roundtrip Step 4).
//!
//! Mirrors the binary layouts implemented in [`crate::spk_decode`] for writer-supported types.

use crate::hash;
use crate::spk_decode::{
    decode_object_payload, SpkDecodedBody, SpkDelay, SpkEventCommonFields, SpkLimiterInfo,
    SpkMultiEventBody, SpkNestedResourceBody, SpkPlatformSpecificProperties, SpkPlayEventBody,
    SpkResVolume, SpkResourceBody, SpkSampleResourceBody, SpkStopEventBody, SpkStreamingSourceFormat,
    SpkSwitchEventBody, SpkSwitchEventElement, SpkSwitchResourceBody,
    SpkToolSourceFormat, SpkWaveMarkerList,
};
use crate::spk_object::{
    read_common_header, SpkCommonHeader, SpkObjectKind, DISCRIMINATOR_MULTI_EVENT,
    DISCRIMINATOR_PLAY_EVENT, DISCRIMINATOR_RESOURCE, DISCRIMINATOR_SAMPLE_RESOURCE,
    DISCRIMINATOR_STOP_EVENT, DISCRIMINATOR_SWITCH_EVENT, DISCRIMINATOR_SWITCH_RESOURCE,
    SPK_OBJECT_HEADER_PREFIX, SPK_OBJECT_HEADER_SIZE, SPK_TYPE_DISCRIMINATOR_OFFSET,
};
use thiserror::Error;

const RESOURCE_LIMITER_BODY_OFFSET: usize = SPK_OBJECT_HEADER_SIZE + 16;

#[derive(Debug, Error, PartialEq, Eq)]
pub enum SpkEncodeError {
    #[error("unsupported object kind for encoding: {0:?}")]
    UnsupportedObjectKind(SpkObjectKind),

    #[error("decoded body does not match object kind {kind:?}")]
    BodyKindMismatch { kind: SpkObjectKind },

    #[error("unsupported nested resource type for encoding")]
    UnsupportedNestedResource,

    #[error("streaming source format missing for bStream=true")]
    MissingStreamingFields,

    #[error("dataRef missing for non-streaming stToolSourceFormat")]
    MissingDataRef,
}

#[derive(Debug, Clone)]
pub struct SpkEncodeObjectInput {
    pub kind: SpkObjectKind,
    pub common: SpkCommonHeader,
    pub body: SpkDecodedBody,
    /// When encoding ResourceDescriptor, preserve alternate bLocalised layout from source when known.
    pub resource_limiter_layout_b: Option<bool>,
}

pub fn detect_resource_limiter_layout_b(payload: &[u8]) -> bool {
    if payload.len() < RESOURCE_LIMITER_BODY_OFFSET + 4 {
        return false;
    }
    let peek = read_u32_at(payload, RESOURCE_LIMITER_BODY_OFFSET);
    peek > 1
}

pub fn encode_object_payload(input: &SpkEncodeObjectInput) -> Result<Vec<u8>, SpkEncodeError> {
    let mut payload = Vec::new();
    write_common_header(&mut payload, &input.common, &input.kind);

    match (&input.kind, &input.body) {
        (SpkObjectKind::PlayEventDescriptor, SpkDecodedBody::PlayEvent(body)) => {
            write_play_event_body(&mut payload, body);
            append_crc_trailer(&mut payload);
        }
        (SpkObjectKind::SwitchEventDescriptor, SpkDecodedBody::SwitchEvent(body)) => {
            write_switch_event_body(&mut payload, body);
            append_crc_trailer(&mut payload);
        }
        (SpkObjectKind::MultiEventDescriptor, SpkDecodedBody::MultiEvent(body)) => {
            write_multi_event_body(&mut payload, body);
        }
        (SpkObjectKind::StopEventDescriptor, SpkDecodedBody::StopEvent(body)) => {
            write_stop_event_body(&mut payload, body);
            append_crc_trailer(&mut payload);
        }
        (SpkObjectKind::ResourceDescriptor, SpkDecodedBody::Resource(body)) => {
            let layout_b = input
                .resource_limiter_layout_b
                .unwrap_or_else(|| body.global_limiter_info.m_max_count > 1);
            write_resource_body(&mut payload, body, layout_b)?;
        }
        (kind, _) => {
            return Err(SpkEncodeError::BodyKindMismatch { kind: kind.clone() });
        }
    }

    Ok(payload)
}

pub fn encode_object_from_source_payload(
    kind: &SpkObjectKind,
    source_payload: &[u8],
    body: &SpkDecodedBody,
) -> Result<Vec<u8>, SpkEncodeError> {
    let common = if matches!(kind, SpkObjectKind::SndData) {
        return Err(SpkEncodeError::UnsupportedObjectKind(kind.clone()));
    } else {
        read_common_header(source_payload).map_err(|_| SpkEncodeError::UnsupportedObjectKind(kind.clone()))?
    };

    let resource_limiter_layout_b = if matches!(kind, SpkObjectKind::ResourceDescriptor) {
        Some(detect_resource_limiter_layout_b(source_payload))
    } else {
        None
    };

    encode_object_payload(&SpkEncodeObjectInput {
        kind: kind.clone(),
        common,
        body: body.clone(),
        resource_limiter_layout_b,
    })
}

fn write_common_header(buf: &mut Vec<u8>, common: &SpkCommonHeader, kind: &SpkObjectKind) {
    write_u32(buf, common.prefix);
    write_u32(buf, common.unk1);
    write_u32(buf, common.unk2);
    write_u32(buf, common.unk3);
    write_u32(buf, common.unk4);
    write_u32(buf, common.unk5);
    write_u32(buf, common.field_at_18);
    write_u32(buf, type_discriminator_for_kind(kind));
    write_u32(buf, common.id);
}

fn type_discriminator_for_kind(kind: &SpkObjectKind) -> u32 {
    match kind {
        SpkObjectKind::PlayEventDescriptor => DISCRIMINATOR_PLAY_EVENT,
        SpkObjectKind::SwitchEventDescriptor => DISCRIMINATOR_SWITCH_EVENT,
        SpkObjectKind::MultiEventDescriptor => DISCRIMINATOR_MULTI_EVENT,
        SpkObjectKind::StopEventDescriptor => DISCRIMINATOR_STOP_EVENT,
        SpkObjectKind::ResourceDescriptor => DISCRIMINATOR_RESOURCE,
        SpkObjectKind::SndData => 0,
        SpkObjectKind::Unknown { discriminator } => *discriminator,
    }
}

fn write_play_event_body(buf: &mut Vec<u8>, body: &SpkPlayEventBody) {
    write_event_common_fields(buf, &body.common);
    write_u32(buf, body.resource_ref);
    write_f32(buf, body.f_de_tune_delta);
    write_f32(buf, body.f_val_pitch_stat);
    write_f32(buf, body.f_fade_duration);
    write_u32(buf, body.e_fade_type);
}

fn write_switch_event_body(buf: &mut Vec<u8>, body: &SpkSwitchEventBody) {
    write_event_common_fields(buf, &body.common);
    write_u32(buf, body.switch_type_id);
    write_u32(buf, body.default_event);
    write_u32(buf, body.m_elements.len() as u32);
    for element in &body.m_elements {
        write_u32(buf, element.event_ref);
        write_u32(buf, element.switch_value_id);
    }
}

fn write_multi_event_body(buf: &mut Vec<u8>, body: &SpkMultiEventBody) {
    write_event_common_fields(buf, &body.common);
    write_u32(buf, body.m_events.len() as u32);
    for event_ref in &body.m_events {
        write_u32(buf, *event_ref);
    }
}

fn write_stop_event_body(buf: &mut Vec<u8>, body: &SpkStopEventBody) {
    write_event_common_fields(buf, &body.common);
    write_u32(buf, body.u_evt);
    write_f32(buf, body.f_fade_duration);
    write_u32(buf, body.e_fade_type);
}

fn write_event_common_fields(buf: &mut Vec<u8>, common: &SpkEventCommonFields) {
    write_u32(buf, common.e_type);
    write_limiter_info(buf, &common.global_limiter_info);
    write_limiter_info(buf, &common.per_sound_object_limiter_info);
    write_bool_u32(buf, common.b_dynamic);
    write_bool_u32(buf, common.b_linkable);
    write_bool_u32(buf, common.b_synthable);
    write_u32(buf, common.apply_virt_behavior_when_inaudible);
    write_u32(buf, common.virtualization_logic);
    write_i32(buf, common.l_prio);
    write_delay(buf, &common.delay);
    write_u32(buf, common.rtpc_id);
    write_u32(buf, common.is_looping_child_resource);
    write_u32(buf, common.tempo_bpm);
    write_u32(buf, common.tempo_time_signature);
    write_u32(buf, common.play_on_cue);
}

fn write_resource_body(
    buf: &mut Vec<u8>,
    body: &SpkResourceBody,
    layout_b: bool,
) -> Result<(), SpkEncodeError> {
    write_res_volume(buf, &body.res_volume);
    write_resource_limiters(
        buf,
        body.b_localised,
        &body.global_limiter_info,
        &body.per_sound_object_limiter_info,
        layout_b,
    );
    write_u32(buf, body.e_type);
    write_nested_resource(buf, &body.nested)
}

fn write_nested_resource(buf: &mut Vec<u8>, nested: &SpkNestedResourceBody) -> Result<(), SpkEncodeError> {
    match nested {
        SpkNestedResourceBody::Sample(sample) => write_sample_resource(buf, sample),
        SpkNestedResourceBody::Switch(switch) => write_switch_resource(buf, switch),
        SpkNestedResourceBody::Unknown { .. } => Err(SpkEncodeError::UnsupportedNestedResource),
    }
}

fn write_sample_resource(buf: &mut Vec<u8>, sample: &SpkSampleResourceBody) -> Result<(), SpkEncodeError> {
    write_u32(buf, DISCRIMINATOR_SAMPLE_RESOURCE);
    write_u32_list(buf, &sample.emitter_specs);
    write_bool_u32(buf, sample.b_looping);
    write_bool_u32(buf, sample.b_tool);
    write_bool_u32(buf, sample.b_is_notifying);
    write_u32(buf, sample.ul_loop_byte);
    write_u32(buf, sample.ul_loop_sample);
    write_u32(buf, sample.ul_bit_rate);
    write_u32(buf, sample.ul_res_notification_user_data);
    write_u32(buf, sample.compression_format);
    write_u32(buf, sample.ul_nb_channels);
    write_u32(buf, sample.ul_freq);
    write_tool_source_format(buf, &sample.st_tool_source_format)?;
    write_wave_marker_list(buf, &sample.st_wave_marker_list);
    write_u32(buf, sample.auto_ducking_set_preset_event_id);
    write_u32(buf, sample.bus_id);
    write_platform_properties(buf, &sample.platform_specific_properties);
    write_u32(buf, sample.ul_attack_length_sample);
    write_u32(buf, sample.ul_attack_length_byte);
    write_u32(buf, sample.ul_loop_length_sample);
    write_u32(buf, sample.ul_loop_length_byte);
    Ok(())
}

fn write_switch_resource(buf: &mut Vec<u8>, switch: &SpkSwitchResourceBody) -> Result<(), SpkEncodeError> {
    write_u32(buf, DISCRIMINATOR_SWITCH_RESOURCE);
    write_u32_list(buf, &switch.emitter_specs);
    write_u32(buf, switch.m_elements.len() as u32);
    for element in &switch.m_elements {
        write_u32(buf, element.resource_id);
        write_u32(buf, element.switch_value_id);
    }
    write_u32(buf, switch.switch_type_id);
    write_u32(buf, switch.default_switch_value_id);
    write_bool_u32(buf, switch.b_dynamic);
    Ok(())
}

fn write_tool_source_format(
    buf: &mut Vec<u8>,
    format: &SpkToolSourceFormat,
) -> Result<(), SpkEncodeError> {
    write_i32(buf, format.l_transfer_rate);
    write_u32(buf, format.ul_nb_bytes);
    write_u32(buf, format.ul_nb_samples);
    write_u32(buf, format.is_mtt_interlaced);
    write_bool_u32(buf, format.b_stream);
    if format.b_stream {
        let streaming = format
            .streaming
            .as_ref()
            .ok_or(SpkEncodeError::MissingStreamingFields)?;
        write_streaming_source_format(buf, streaming);
    } else {
        let data_ref = format
            .data_ref
            .ok_or(SpkEncodeError::MissingDataRef)?;
        write_u32(buf, data_ref);
    }
    Ok(())
}

fn write_streaming_source_format(buf: &mut Vec<u8>, streaming: &SpkStreamingSourceFormat) {
    write_bool_u32(buf, streaming.b_zero_latency);
    write_u32(buf, streaming.zl_mem_part_in_bytes);
    write_u32(buf, streaming.ul_offset_data);
    write_u32(buf, streaming.data_id);
    write_u32(buf, streaming.stream_ref);
    write_u32(buf, streaming.u_snd_data_zero_latency_mem_part);
}

fn write_wave_marker_list(buf: &mut Vec<u8>, markers: &SpkWaveMarkerList) {
    let pool_bytes = build_string_pool_bytes(&markers.string_pool);
    write_u32(buf, pool_bytes.len() as u32);
    buf.extend_from_slice(&pool_bytes);
    let aligned_len = align_up_4(buf.len());
    if aligned_len > buf.len() {
        buf.resize(aligned_len, 0);
    }
    write_u32(buf, markers.wave_markers.len() as u32);
    for marker in &markers.wave_markers {
        write_f32(buf, *marker);
    }
}

fn build_string_pool_bytes(strings: &[String]) -> Vec<u8> {
    if strings.is_empty() {
        return Vec::new();
    }
    let mut bytes = Vec::new();
    for value in strings {
        bytes.extend_from_slice(value.as_bytes());
        bytes.push(0);
    }
    bytes
}

fn write_platform_properties(buf: &mut Vec<u8>, props: &SpkPlatformSpecificProperties) {
    write_u32(buf, props.size);
    write_bool_u32(buf, props.is_blob);
    write_u32(buf, props.unk1);
}

fn write_res_volume(buf: &mut Vec<u8>, volume: &SpkResVolume) {
    write_u32(buf, volume.m_rtpc);
    write_f32(buf, volume.m_volume_d_b);
    write_f32(buf, volume.delta_d_b);
    write_u32(buf, volume.random_prob_dist);
}

fn write_resource_limiters(
    buf: &mut Vec<u8>,
    b_localised: bool,
    global: &SpkLimiterInfo,
    per: &SpkLimiterInfo,
    layout_b: bool,
) {
    if layout_b {
        write_u32(buf, global.m_max_count);
        write_u32(buf, global.m_limitation_rule);
        write_u32(buf, b_localised as u32);
        write_limiter_info(buf, per);
    } else {
        write_u32(buf, b_localised as u32);
        write_limiter_info(buf, global);
        write_limiter_info(buf, per);
    }
}

fn write_limiter_info(buf: &mut Vec<u8>, limiter: &SpkLimiterInfo) {
    write_u32(buf, limiter.m_max_count);
    write_u32(buf, limiter.m_limitation_rule);
}

fn write_delay(buf: &mut Vec<u8>, delay: &SpkDelay) {
    write_i32(buf, delay.delay_time);
    write_i32(buf, delay.delay_time_delta);
}

fn write_u32_list(buf: &mut Vec<u8>, values: &[u32]) {
    write_u32(buf, values.len() as u32);
    for value in values {
        write_u32(buf, *value);
    }
}

fn append_crc_trailer(buf: &mut Vec<u8>) {
    let crc_region_end = buf.len();
    let crc = hash::crc32_bytes(&buf[SPK_TYPE_DISCRIMINATOR_OFFSET..crc_region_end]);
    write_u32(buf, crc);
}

fn write_u32(buf: &mut Vec<u8>, value: u32) {
    buf.extend_from_slice(&value.to_le_bytes());
}

fn write_i32(buf: &mut Vec<u8>, value: i32) {
    buf.extend_from_slice(&value.to_le_bytes());
}

fn write_f32(buf: &mut Vec<u8>, value: f32) {
    buf.extend_from_slice(&value.to_le_bytes());
}

fn write_bool_u32(buf: &mut Vec<u8>, value: bool) {
    write_u32(buf, if value { 1 } else { 0 });
}

fn read_u32_at(payload: &[u8], offset: usize) -> u32 {
    u32::from_le_bytes([
        payload[offset],
        payload[offset + 1],
        payload[offset + 2],
        payload[offset + 3],
    ])
}

fn align_up_4(offset: usize) -> usize {
    (offset + 3) & !3
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::spk_object::analyze_spk_objects;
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
        fs::read(spk_reference_path(name))
            .unwrap_or_else(|err| panic!("failed to read SPK fixture {name}: {err}"))
    }

    fn analyze_reference(name: &str) -> crate::spk_object::SpkObjectAnalysisReport {
        let data = load_reference_spk(name);
        analyze_spk_objects(&data)
            .unwrap_or_else(|err| panic!("failed to analyze reference SPK {name}: {err}"))
    }

    fn reencode_and_decode(
        kind: &SpkObjectKind,
        source_payload: &[u8],
        body: &SpkDecodedBody,
        object_size: u32,
    ) -> (SpkDecodedBody, crate::spk_decode::SpkDecodeMeta) {
        let encoded = encode_object_from_source_payload(kind, source_payload, body)
            .unwrap_or_else(|err| panic!("encode failed: {err:?}"));
        assert_eq!(
            encoded.len(),
            object_size as usize,
            "encoded payload size mismatch"
        );
        let (decoded, meta) = decode_object_payload(kind, &encoded, object_size);
        (
            decoded.expect("expected decoded body after re-encode"),
            meta,
        )
    }

    #[test]
    fn reference_spks_reencode_roundtrip_semantics() {
        for name in [
            "0000462b.spk",
            "0004ea64.spk",
            "51a918b9.spk",
            "326931fb.spk",
            "00001655.spk",
            "0000418b.spk",
            "000deb12.spk",
            "0001a4a2.spk",
            "000226ab.spk",
            "0004d660.spk",
            "00127cef.spk",
            "00128654.spk",
        ] {
            let data = load_reference_spk(name);
            let report = analyze_reference(name);
            for object in &report.objects {
                if matches!(object.kind, SpkObjectKind::SndData | SpkObjectKind::Unknown { .. }) {
                    continue;
                }
                let Some(body) = &object.decoded else {
                    continue;
                };
                if let SpkDecodedBody::Resource(resource) = body {
                    if matches!(resource.nested, SpkNestedResourceBody::Unknown { .. }) {
                        continue;
                    }
                }
                let source_payload = &data[object.payload_offset
                    ..object.payload_offset + object.object_size as usize];
                let (roundtripped, meta) =
                    reencode_and_decode(&object.kind, source_payload, body, object.object_size);
                assert_eq!(
                    &roundtripped, body,
                    "{name} object {} semantic mismatch after re-encode",
                    object.index
                );
                assert!(
                    meta.remainder.is_empty(),
                    "{name} object {} has remainder after re-encode: {:?}",
                    object.index,
                    meta.remainder
                );
                assert_eq!(
                    meta.consumed_bytes,
                    object.object_size as usize,
                    "{name} object {} consumption mismatch",
                    object.index
                );
            }
        }
    }

    #[test]
    fn changed_play_event_float_reencode_differs_only_in_field() {
        let data = load_reference_spk("0000462b.spk");
        let report = analyze_reference("0000462b.spk");
        let object = &report.objects[2];
        let SpkDecodedBody::PlayEvent(mut play) = object.decoded.clone().unwrap() else {
            panic!("expected play event");
        };
        play.f_val_pitch_stat = 0.8;
        let source_payload =
            &data[object.payload_offset..object.payload_offset + object.object_size as usize];
        let encoded =
            encode_object_from_source_payload(&object.kind, source_payload, &SpkDecodedBody::PlayEvent(play.clone()))
                .expect("encode changed play event");
        assert_ne!(
            encoded,
            source_payload.to_vec(),
            "changed field should alter payload"
        );
        let (decoded, meta) =
            decode_object_payload(&object.kind, &encoded, encoded.len() as u32);
        let SpkDecodedBody::PlayEvent(roundtripped) = decoded.expect("decoded play event") else {
            panic!("expected play event body");
        };
        assert_eq!(roundtripped.f_val_pitch_stat, 0.8);
        assert!(meta.remainder.is_empty());
    }

    #[test]
    fn common_header_size_is_36_bytes_before_body() {
        let report = analyze_reference("0000462b.spk");
        let object = &report.objects[2];
        let body = object.decoded.as_ref().unwrap();
        let data = load_reference_spk("0000462b.spk");
        let source_payload =
            &data[object.payload_offset..object.payload_offset + object.object_size as usize];
        let encoded =
            encode_object_from_source_payload(&object.kind, source_payload, body).expect("encode");
        assert!(encoded.len() >= SPK_OBJECT_HEADER_SIZE);
        assert_eq!(&encoded[..4], &SPK_OBJECT_HEADER_PREFIX.to_le_bytes());
        assert_eq!(
            encoded[SPK_TYPE_DISCRIMINATOR_OFFSET..SPK_TYPE_DISCRIMINATOR_OFFSET + 4],
            DISCRIMINATOR_PLAY_EVENT.to_le_bytes()
        );
    }

    #[test]
    fn switch_event_variable_element_count_recomputed() {
        let data = load_reference_spk("0004ea64.spk");
        let report = analyze_reference("0004ea64.spk");
        let object = &report.objects[0];
        let SpkDecodedBody::SwitchEvent(mut switch_event) = object.decoded.clone().unwrap() else {
            panic!("expected switch event");
        };
        switch_event.m_elements.push(SpkSwitchEventElement {
            event_ref: 0x1234_5678,
            switch_value_id: 0x9ABC_DEF0,
        });
        let source_payload =
            &data[object.payload_offset..object.payload_offset + object.object_size as usize];
        let encoded = encode_object_from_source_payload(
            &object.kind,
            source_payload,
            &SpkDecodedBody::SwitchEvent(switch_event.clone()),
        )
        .expect("encode expanded switch event");
        assert!(encoded.len() > source_payload.len());
        let (decoded, _) =
            decode_object_payload(&object.kind, &encoded, encoded.len() as u32);
        let SpkDecodedBody::SwitchEvent(roundtripped) = decoded.expect("decoded switch") else {
            panic!("expected switch body");
        };
        assert_eq!(roundtripped.m_elements.len(), switch_event.m_elements.len());
    }
}
