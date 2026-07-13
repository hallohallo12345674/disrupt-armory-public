//! Bekannte SPK-Descriptor- und Resource-Typen dekodieren (Issue #78, Integration Schritt 3).
//!
//! Baut auf [`crate::spk_object`] und [`crate::spk_container`] auf.

use crate::hash;
use crate::spk_container::{read_f32_le, read_i32_le, read_u32_le};
use crate::spk_object::{
    classify_nested_resource_type, DISCRIMINATOR_SAMPLE_RESOURCE, DISCRIMINATOR_SWITCH_RESOURCE,
    SPK_OBJECT_HEADER_SIZE, SPK_TYPE_DISCRIMINATOR_OFFSET, SpkNestedResourceKind, SpkObjectKind,
};
use thiserror::Error;

pub const SPK_SND_DATA_HEADER_SIZE: usize = 28;
pub const SPK_SND_DATA_UNK5: u32 = 0x3000_0000;

const OGG_SIGNATURE: &[u8; 4] = b"OggS";

const DESCRIPTOR_BODY_START: usize = SPK_OBJECT_HEADER_SIZE;
const DESCRIPTOR_CRC_TRAILER_SIZE: usize = 4;

pub(crate) const PLAY_EVENT_CRC_MISMATCH_PREFIX: &str = "play_event_crc32_mismatch";
pub(crate) const SWITCH_EVENT_CRC_MISMATCH_PREFIX: &str = "switch_event_crc32_mismatch";
pub(crate) const STOP_EVENT_CRC_MISMATCH_PREFIX: &str = "stop_event_crc32_mismatch";

pub(crate) fn format_descriptor_crc_mismatch_warning(
    prefix: &str,
    stored_crc: u32,
    calculated_crc: u32,
    crc_offset: usize,
) -> String {
    format!(
        "{prefix}: stored=0x{stored_crc:08X} calculated=0x{calculated_crc:08X} crc_offset=0x{crc_offset:X}"
    )
}

pub(crate) fn format_play_event_crc_mismatch_warning(
    stored_crc: u32,
    calculated_crc: u32,
    crc_offset: usize,
) -> String {
    format_descriptor_crc_mismatch_warning(
        PLAY_EVENT_CRC_MISMATCH_PREFIX,
        stored_crc,
        calculated_crc,
        crc_offset,
    )
}

pub(crate) fn format_switch_event_crc_mismatch_warning(
    stored_crc: u32,
    calculated_crc: u32,
    crc_offset: usize,
) -> String {
    format_descriptor_crc_mismatch_warning(
        SWITCH_EVENT_CRC_MISMATCH_PREFIX,
        stored_crc,
        calculated_crc,
        crc_offset,
    )
}

pub(crate) fn format_stop_event_crc_mismatch_warning(
    stored_crc: u32,
    calculated_crc: u32,
    crc_offset: usize,
) -> String {
    format_descriptor_crc_mismatch_warning(
        STOP_EVENT_CRC_MISMATCH_PREFIX,
        stored_crc,
        calculated_crc,
        crc_offset,
    )
}

fn finish_descriptor_with_crc_trailer(
    payload: &[u8],
    mut cursor: DecodeCursor<'_>,
    mismatch_prefix: &str,
) -> Result<SpkDecodeMeta, SpkDecodeError> {
    let crc_region_end = cursor.consumed();
    cursor.ensure_available(DESCRIPTOR_CRC_TRAILER_SIZE)?;
    let crc_offset = crc_region_end;
    let stored_crc = read_u32_le(payload, crc_offset).map_err(|_| SpkDecodeError::UnexpectedEndOfPayload {
        offset: crc_offset,
        needed: DESCRIPTOR_CRC_TRAILER_SIZE,
    })?;
    let calculated_crc = hash::crc32_bytes(&payload[SPK_TYPE_DISCRIMINATOR_OFFSET..crc_region_end]);

    if stored_crc == calculated_crc {
        cursor.skip(DESCRIPTOR_CRC_TRAILER_SIZE)?;
        Ok(cursor.finish())
    } else {
        let mut meta = cursor.finish();
        meta.warnings.push(format_descriptor_crc_mismatch_warning(
            mismatch_prefix,
            stored_crc,
            calculated_crc,
            crc_offset,
        ));
        Ok(meta)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct SpkDecodeMeta {
    pub consumed_bytes: usize,
    pub remainder: Vec<u8>,
    pub warnings: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SpkSndDataHeader {
    pub prefix: u32,
    pub unk1: u32,
    pub unk2: u32,
    pub unk3: u32,
    pub unk4: u32,
    pub unk5: u32,
    pub field_at_18: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SpkAudioFormatHint {
    Ogg,
    Unknown,
}

#[derive(Debug, Clone, PartialEq)]
pub struct SpkSndDataBody {
    pub header: SpkSndDataHeader,
    pub audio_payload: Vec<u8>,
    pub detected_format: SpkAudioFormatHint,
}

#[derive(Debug, Clone, PartialEq)]
pub struct SpkResVolume {
    pub m_rtpc: u32,
    pub m_volume_d_b: f32,
    pub delta_d_b: f32,
    pub random_prob_dist: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SpkLimiterInfo {
    pub m_max_count: u32,
    pub m_limitation_rule: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SpkDelay {
    pub delay_time: i32,
    pub delay_time_delta: i32,
}

#[derive(Debug, Clone, PartialEq)]
pub struct SpkEventCommonFields {
    pub e_type: u32,
    pub global_limiter_info: SpkLimiterInfo,
    pub per_sound_object_limiter_info: SpkLimiterInfo,
    pub b_dynamic: bool,
    pub b_linkable: bool,
    pub b_synthable: bool,
    pub apply_virt_behavior_when_inaudible: u32,
    pub virtualization_logic: u32,
    pub l_prio: i32,
    pub delay: SpkDelay,
    pub rtpc_id: u32,
    pub is_looping_child_resource: u32,
    pub tempo_bpm: u32,
    pub tempo_time_signature: u32,
    pub play_on_cue: u32,
}

#[derive(Debug, Clone, PartialEq)]
pub struct SpkPlayEventBody {
    pub common: SpkEventCommonFields,
    pub resource_ref: u32,
    pub f_de_tune_delta: f32,
    pub f_val_pitch_stat: f32,
    pub f_fade_duration: f32,
    pub e_fade_type: u32,
}

#[derive(Debug, Clone, PartialEq)]
pub struct SpkStopEventBody {
    pub common: SpkEventCommonFields,
    pub u_evt: u32,
    pub f_fade_duration: f32,
    pub e_fade_type: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SpkSwitchEventElement {
    pub event_ref: u32,
    pub switch_value_id: u32,
}

#[derive(Debug, Clone, PartialEq)]
pub struct SpkSwitchEventBody {
    pub common: SpkEventCommonFields,
    pub switch_type_id: u32,
    pub default_event: u32,
    pub m_elements: Vec<SpkSwitchEventElement>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct SpkMultiEventBody {
    pub common: SpkEventCommonFields,
    pub m_events: Vec<u32>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct SpkStreamingSourceFormat {
    pub b_zero_latency: bool,
    pub zl_mem_part_in_bytes: u32,
    pub ul_offset_data: u32,
    pub data_id: u32,
    pub stream_ref: u32,
    pub u_snd_data_zero_latency_mem_part: u32,
}

#[derive(Debug, Clone, PartialEq)]
pub struct SpkToolSourceFormat {
    pub l_transfer_rate: i32,
    pub ul_nb_bytes: u32,
    pub ul_nb_samples: u32,
    pub is_mtt_interlaced: u32,
    pub b_stream: bool,
    pub data_ref: Option<u32>,
    pub streaming: Option<SpkStreamingSourceFormat>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct SpkWaveMarkerList {
    pub string_pool: Vec<String>,
    pub wave_markers: Vec<f32>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SpkPlatformSpecificProperties {
    pub size: u32,
    pub is_blob: bool,
    pub unk1: u32,
    /// Populated only when separately decoded; never invented as a default.
    pub raw_size: Option<u32>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct SpkSampleResourceBody {
    pub emitter_specs: Vec<u32>,
    pub b_looping: bool,
    pub b_tool: bool,
    pub b_is_notifying: bool,
    pub ul_loop_byte: u32,
    pub ul_loop_sample: u32,
    pub ul_bit_rate: u32,
    pub ul_res_notification_user_data: u32,
    pub compression_format: u32,
    pub ul_nb_channels: u32,
    pub ul_freq: u32,
    pub st_tool_source_format: SpkToolSourceFormat,
    pub st_wave_marker_list: SpkWaveMarkerList,
    pub auto_ducking_set_preset_event_id: u32,
    pub bus_id: u32,
    pub platform_specific_properties: SpkPlatformSpecificProperties,
    pub ul_attack_length_sample: u32,
    pub ul_attack_length_byte: u32,
    pub ul_loop_length_sample: u32,
    pub ul_loop_length_byte: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SpkSwitchResourceElement {
    pub resource_id: u32,
    pub switch_value_id: u32,
}

#[derive(Debug, Clone, PartialEq)]
pub struct SpkSwitchResourceBody {
    pub emitter_specs: Vec<u32>,
    pub m_elements: Vec<SpkSwitchResourceElement>,
    pub switch_type_id: u32,
    pub default_switch_value_id: u32,
    pub b_dynamic: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub enum SpkNestedResourceBody {
    Sample(SpkSampleResourceBody),
    Switch(SpkSwitchResourceBody),
    Unknown {
        discriminator: u32,
        raw: Vec<u8>,
    },
}

#[derive(Debug, Clone, PartialEq)]
pub struct SpkResourceBody {
    pub descriptor_id: u32,
    pub res_volume: SpkResVolume,
    pub b_localised: bool,
    pub global_limiter_info: SpkLimiterInfo,
    pub per_sound_object_limiter_info: SpkLimiterInfo,
    pub e_type: u32,
    pub nested: SpkNestedResourceBody,
}

#[derive(Debug, Clone, PartialEq)]
pub enum SpkDecodedBody {
    SndData(SpkSndDataBody),
    PlayEvent(SpkPlayEventBody),
    SwitchEvent(SpkSwitchEventBody),
    MultiEvent(SpkMultiEventBody),
    StopEvent(SpkStopEventBody),
    Resource(SpkResourceBody),
}

#[derive(Debug, Error, PartialEq, Eq)]
pub enum SpkDecodeError {
    #[error("unexpected end of payload at offset 0x{offset:X} (needed {needed} more bytes)")]
    UnexpectedEndOfPayload {
        offset: usize,
        needed: usize,
    },

    #[error("invalid list count {count} in {context}: would need {needed} bytes, {available} available")]
    InvalidListCount {
        count: u32,
        needed: usize,
        available: usize,
        context: &'static str,
    },

    #[error("decode would exceed declared object size: consumed {consumed}, object size {object_size}")]
    WouldExceedObjectSize {
        consumed: usize,
        object_size: u32,
    },

    #[error("unknown nested resource discriminator 0x{discriminator:08X}")]
    UnknownNestedResource { discriminator: u32 },
}

struct DecodeCursor<'a> {
    data: &'a [u8],
    pos: usize,
    object_size: usize,
}

impl<'a> DecodeCursor<'a> {
    fn new(data: &'a [u8], object_size: usize) -> Self {
        Self {
            data,
            pos: 0,
            object_size,
        }
    }

    fn remaining(&self) -> usize {
        self.data.len().saturating_sub(self.pos)
    }

    fn consumed(&self) -> usize {
        self.pos
    }

    fn ensure_available(&self, needed: usize) -> Result<(), SpkDecodeError> {
        if self.pos + needed > self.data.len() {
            return Err(SpkDecodeError::UnexpectedEndOfPayload {
                offset: self.pos,
                needed,
            });
        }
        if self.pos + needed > self.object_size {
            return Err(SpkDecodeError::WouldExceedObjectSize {
                consumed: self.pos + needed,
                object_size: self.object_size as u32,
            });
        }
        Ok(())
    }

    fn read_u32(&mut self) -> Result<u32, SpkDecodeError> {
        self.ensure_available(4)?;
        let value = read_u32_le(self.data, self.pos).map_err(|_| SpkDecodeError::UnexpectedEndOfPayload {
            offset: self.pos,
            needed: 4,
        })?;
        self.pos += 4;
        Ok(value)
    }

    fn read_i32(&mut self) -> Result<i32, SpkDecodeError> {
        self.ensure_available(4)?;
        let value = read_i32_le(self.data, self.pos).map_err(|_| SpkDecodeError::UnexpectedEndOfPayload {
            offset: self.pos,
            needed: 4,
        })?;
        self.pos += 4;
        Ok(value)
    }

    fn read_f32(&mut self) -> Result<f32, SpkDecodeError> {
        self.ensure_available(4)?;
        let value = read_f32_le(self.data, self.pos).map_err(|_| SpkDecodeError::UnexpectedEndOfPayload {
            offset: self.pos,
            needed: 4,
        })?;
        self.pos += 4;
        Ok(value)
    }

    fn read_bool_u32(&mut self) -> Result<bool, SpkDecodeError> {
        Ok(self.read_u32()? != 0)
    }

    fn skip(&mut self, len: usize) -> Result<(), SpkDecodeError> {
        self.ensure_available(len)?;
        self.pos += len;
        Ok(())
    }

    fn read_u32_list(&mut self, context: &'static str) -> Result<Vec<u32>, SpkDecodeError> {
        let count = self.read_u32()?;
        let needed = count as usize * 4;
        if needed > self.remaining() {
            return Err(SpkDecodeError::InvalidListCount {
                count,
                needed,
                available: self.remaining(),
                context,
            });
        }
        let mut values = Vec::with_capacity(count as usize);
        for _ in 0..count {
            values.push(self.read_u32()?);
        }
        Ok(values)
    }

    fn read_pairs(
        &mut self,
        context: &'static str,
    ) -> Result<Vec<(u32, u32)>, SpkDecodeError> {
        let count = self.read_u32()?;
        let needed = count as usize * 8;
        if needed > self.remaining() {
            return Err(SpkDecodeError::InvalidListCount {
                count,
                needed,
                available: self.remaining(),
                context,
            });
        }
        let mut pairs = Vec::with_capacity(count as usize);
        for _ in 0..count {
            pairs.push((self.read_u32()?, self.read_u32()?));
        }
        Ok(pairs)
    }

    fn finish(self) -> SpkDecodeMeta {
        let consumed = self.consumed();
        let remainder = if self.pos < self.data.len() {
            self.data[self.pos..].to_vec()
        } else {
            Vec::new()
        };
        SpkDecodeMeta {
            consumed_bytes: consumed,
            remainder,
            warnings: Vec::new(),
        }
    }
}

pub fn apply_object_size_diagnostics(meta: &mut SpkDecodeMeta, object_size: usize) {
    if meta.consumed_bytes > object_size {
        meta.warnings.push(format!(
            "object consumed more bytes than declared: consumed {}, object size {}",
            meta.consumed_bytes, object_size
        ));
    } else if meta.consumed_bytes < object_size && !meta.remainder.is_empty() {
        meta.warnings.push(format!(
            "object consumed fewer bytes than declared: consumed {}, object size {}, remaining {}",
            meta.consumed_bytes,
            object_size,
            meta.remainder.len()
        ));
    }
}

pub fn read_snd_data_header(payload: &[u8]) -> Result<SpkSndDataHeader, SpkDecodeError> {
    if payload.len() < SPK_SND_DATA_HEADER_SIZE {
        return Err(SpkDecodeError::UnexpectedEndOfPayload {
            offset: 0,
            needed: SPK_SND_DATA_HEADER_SIZE,
        });
    }
    Ok(SpkSndDataHeader {
        prefix: read_u32_at(payload, 0x00)?,
        unk1: read_u32_at(payload, 0x04)?,
        unk2: read_u32_at(payload, 0x08)?,
        unk3: read_u32_at(payload, 0x0C)?,
        unk4: read_u32_at(payload, 0x10)?,
        unk5: read_u32_at(payload, 0x14)?,
        field_at_18: read_u32_at(payload, 0x18)?,
    })
}

pub fn decode_object_payload(
    kind: &SpkObjectKind,
    payload: &[u8],
    object_size: u32,
) -> (Option<SpkDecodedBody>, SpkDecodeMeta) {
    let object_size = object_size as usize;
    let payload = if payload.len() > object_size {
        &payload[..object_size]
    } else {
        payload
    };

    match kind {
        SpkObjectKind::SndData => decode_snd_data(payload, object_size),
        SpkObjectKind::PlayEventDescriptor => decode_play_event(payload, object_size),
        SpkObjectKind::SwitchEventDescriptor => decode_switch_event(payload, object_size),
        SpkObjectKind::MultiEventDescriptor => decode_multi_event(payload, object_size),
        SpkObjectKind::StopEventDescriptor => decode_stop_event(payload, object_size),
        SpkObjectKind::ResourceDescriptor => decode_resource(payload, object_size),
        SpkObjectKind::Unknown { .. } => {
            let meta = SpkDecodeMeta {
                consumed_bytes: 0,
                remainder: payload.to_vec(),
                warnings: Vec::new(),
            };
            (None, meta)
        }
    }
}

fn decode_snd_data(payload: &[u8], object_size: usize) -> (Option<SpkDecodedBody>, SpkDecodeMeta) {
    match decode_snd_data_inner(payload, object_size) {
        Ok((body, meta)) => (Some(SpkDecodedBody::SndData(body)), meta),
        Err(err) => {
            let meta = SpkDecodeMeta {
                consumed_bytes: 0,
                remainder: payload.to_vec(),
                warnings: vec![err.to_string()],
            };
            (None, meta)
        }
    }
}

fn decode_snd_data_inner(
    payload: &[u8],
    object_size: usize,
) -> Result<(SpkSndDataBody, SpkDecodeMeta), SpkDecodeError> {
    let header = read_snd_data_header(payload)?;
    if header.unk5 != SPK_SND_DATA_UNK5 {
        return Err(SpkDecodeError::UnexpectedEndOfPayload {
            offset: 0,
            needed: SPK_SND_DATA_HEADER_SIZE,
        });
    }

    let audio_len = object_size.saturating_sub(SPK_SND_DATA_HEADER_SIZE);
    if payload.len() < SPK_SND_DATA_HEADER_SIZE + audio_len {
        return Err(SpkDecodeError::UnexpectedEndOfPayload {
            offset: SPK_SND_DATA_HEADER_SIZE,
            needed: audio_len,
        });
    }

    let audio_payload = payload[SPK_SND_DATA_HEADER_SIZE..SPK_SND_DATA_HEADER_SIZE + audio_len].to_vec();
    let detected_format = if audio_payload.len() >= 4 && audio_payload[..4] == *OGG_SIGNATURE {
        SpkAudioFormatHint::Ogg
    } else {
        SpkAudioFormatHint::Unknown
    };

    let mut meta = SpkDecodeMeta {
        consumed_bytes: SPK_SND_DATA_HEADER_SIZE + audio_len,
        remainder: if SPK_SND_DATA_HEADER_SIZE + audio_len < payload.len() {
            payload[SPK_SND_DATA_HEADER_SIZE + audio_len..].to_vec()
        } else {
            Vec::new()
        },
        warnings: Vec::new(),
    };
    apply_object_size_diagnostics(&mut meta, object_size);

    Ok((
        SpkSndDataBody {
            header,
            audio_payload,
            detected_format,
        },
        meta,
    ))
}

fn decode_play_event(payload: &[u8], object_size: usize) -> (Option<SpkDecodedBody>, SpkDecodeMeta) {
    match decode_play_event_inner(payload, object_size) {
        Ok((body, meta)) => (Some(SpkDecodedBody::PlayEvent(body)), meta),
        Err(err) => (
            None,
            SpkDecodeMeta {
                consumed_bytes: 0,
                remainder: payload.to_vec(),
                warnings: vec![err.to_string()],
            },
        ),
    }
}

fn decode_play_event_inner(
    payload: &[u8],
    object_size: usize,
) -> Result<(SpkPlayEventBody, SpkDecodeMeta), SpkDecodeError> {
    let mut cursor = DecodeCursor::new(payload, object_size);
    cursor.skip(DESCRIPTOR_BODY_START)?;
    let common = read_event_common_fields(&mut cursor)?;
    let body = SpkPlayEventBody {
        resource_ref: cursor.read_u32()?,
        f_de_tune_delta: cursor.read_f32()?,
        f_val_pitch_stat: cursor.read_f32()?,
        f_fade_duration: cursor.read_f32()?,
        e_fade_type: cursor.read_u32()?,
        common,
    };

    let mut meta = finish_descriptor_with_crc_trailer(payload, cursor, PLAY_EVENT_CRC_MISMATCH_PREFIX)?;
    apply_object_size_diagnostics(&mut meta, object_size);
    Ok((body, meta))
}

fn decode_stop_event(payload: &[u8], object_size: usize) -> (Option<SpkDecodedBody>, SpkDecodeMeta) {
    match decode_stop_event_inner(payload, object_size) {
        Ok((body, meta)) => (Some(SpkDecodedBody::StopEvent(body)), meta),
        Err(err) => (
            None,
            SpkDecodeMeta {
                consumed_bytes: 0,
                remainder: payload.to_vec(),
                warnings: vec![err.to_string()],
            },
        ),
    }
}

fn decode_stop_event_inner(
    payload: &[u8],
    object_size: usize,
) -> Result<(SpkStopEventBody, SpkDecodeMeta), SpkDecodeError> {
    let mut cursor = DecodeCursor::new(payload, object_size);
    cursor.skip(DESCRIPTOR_BODY_START)?;
    let common = read_event_common_fields(&mut cursor)?;
    let body = SpkStopEventBody {
        common,
        u_evt: cursor.read_u32()?,
        f_fade_duration: cursor.read_f32()?,
        e_fade_type: cursor.read_u32()?,
    };

    let mut meta = finish_descriptor_with_crc_trailer(payload, cursor, STOP_EVENT_CRC_MISMATCH_PREFIX)?;
    apply_object_size_diagnostics(&mut meta, object_size);
    Ok((body, meta))
}

fn decode_switch_event(payload: &[u8], object_size: usize) -> (Option<SpkDecodedBody>, SpkDecodeMeta) {
    match decode_switch_event_inner(payload, object_size) {
        Ok((body, meta)) => (Some(SpkDecodedBody::SwitchEvent(body)), meta),
        Err(err) => (
            None,
            SpkDecodeMeta {
                consumed_bytes: 0,
                remainder: payload.to_vec(),
                warnings: vec![err.to_string()],
            },
        ),
    }
}

fn decode_switch_event_inner(
    payload: &[u8],
    object_size: usize,
) -> Result<(SpkSwitchEventBody, SpkDecodeMeta), SpkDecodeError> {
    let mut cursor = DecodeCursor::new(payload, object_size);
    cursor.skip(DESCRIPTOR_BODY_START)?;
    let common = read_event_common_fields(&mut cursor)?;
    let switch_type_id = cursor.read_u32()?;
    let default_event = cursor.read_u32()?;
    let pairs = cursor.read_pairs("SwitchEventDescriptor.m_elements")?;
    let m_elements = pairs
        .into_iter()
        .map(|(event_ref, switch_value_id)| SpkSwitchEventElement {
            event_ref,
            switch_value_id,
        })
        .collect();

    let body = SpkSwitchEventBody {
        common,
        switch_type_id,
        default_event,
        m_elements,
    };
    let mut meta = finish_descriptor_with_crc_trailer(payload, cursor, SWITCH_EVENT_CRC_MISMATCH_PREFIX)?;
    apply_object_size_diagnostics(&mut meta, object_size);
    Ok((body, meta))
}

fn decode_multi_event(payload: &[u8], object_size: usize) -> (Option<SpkDecodedBody>, SpkDecodeMeta) {
    match decode_multi_event_inner(payload, object_size) {
        Ok((body, meta)) => (Some(SpkDecodedBody::MultiEvent(body)), meta),
        Err(err) => (
            None,
            SpkDecodeMeta {
                consumed_bytes: 0,
                remainder: payload.to_vec(),
                warnings: vec![err.to_string()],
            },
        ),
    }
}

fn decode_multi_event_inner(
    payload: &[u8],
    object_size: usize,
) -> Result<(SpkMultiEventBody, SpkDecodeMeta), SpkDecodeError> {
    let mut cursor = DecodeCursor::new(payload, object_size);
    cursor.skip(DESCRIPTOR_BODY_START)?;
    let common = read_event_common_fields(&mut cursor)?;
    let m_events = cursor.read_u32_list("MultiEventDescriptor.m_events")?;
    let body = SpkMultiEventBody { common, m_events };
    let mut meta = cursor.finish();
    apply_object_size_diagnostics(&mut meta, object_size);
    Ok((body, meta))
}

fn read_event_common_fields(cursor: &mut DecodeCursor<'_>) -> Result<SpkEventCommonFields, SpkDecodeError> {
    Ok(SpkEventCommonFields {
        e_type: cursor.read_u32()?,
        global_limiter_info: read_limiter_info(cursor)?,
        per_sound_object_limiter_info: read_limiter_info(cursor)?,
        b_dynamic: cursor.read_bool_u32()?,
        b_linkable: cursor.read_bool_u32()?,
        b_synthable: cursor.read_bool_u32()?,
        apply_virt_behavior_when_inaudible: cursor.read_u32()?,
        virtualization_logic: cursor.read_u32()?,
        l_prio: cursor.read_i32()?,
        delay: SpkDelay {
            delay_time: cursor.read_i32()?,
            delay_time_delta: cursor.read_i32()?,
        },
        rtpc_id: cursor.read_u32()?,
        is_looping_child_resource: cursor.read_u32()?,
        tempo_bpm: cursor.read_u32()?,
        tempo_time_signature: cursor.read_u32()?,
        play_on_cue: cursor.read_u32()?,
    })
}

fn read_limiter_info(cursor: &mut DecodeCursor<'_>) -> Result<SpkLimiterInfo, SpkDecodeError> {
    Ok(SpkLimiterInfo {
        m_max_count: cursor.read_u32()?,
        m_limitation_rule: cursor.read_u32()?,
    })
}

fn decode_resource(payload: &[u8], object_size: usize) -> (Option<SpkDecodedBody>, SpkDecodeMeta) {
    match decode_resource_inner(payload, object_size) {
        Ok((body, meta)) => (Some(SpkDecodedBody::Resource(body)), meta),
        Err(err) => (
            None,
            SpkDecodeMeta {
                consumed_bytes: 0,
                remainder: payload.to_vec(),
                warnings: vec![err.to_string()],
            },
        ),
    }
}

fn decode_resource_inner(
    payload: &[u8],
    object_size: usize,
) -> Result<(SpkResourceBody, SpkDecodeMeta), SpkDecodeError> {
    let descriptor_id = read_u32_at(payload, 0x20)?;
    let mut cursor = DecodeCursor::new(payload, object_size);
    cursor.skip(DESCRIPTOR_BODY_START)?;

    let res_volume = SpkResVolume {
        m_rtpc: cursor.read_u32()?,
        m_volume_d_b: cursor.read_f32()?,
        delta_d_b: cursor.read_f32()?,
        random_prob_dist: cursor.read_u32()?,
    };

    let (b_localised, global_limiter_info, per_sound_object_limiter_info, b_localised_inferred) =
        read_resource_limiters(&mut cursor)?;
    let e_type = cursor.read_u32()?;

    let nested_start = cursor.consumed();
    if nested_start > payload.len() {
        return Err(SpkDecodeError::UnexpectedEndOfPayload {
            offset: nested_start,
            needed: 4,
        });
    }

    let discriminator = read_u32_at(payload, nested_start)?;
    let nested = match classify_nested_resource_type(discriminator) {
        SpkNestedResourceKind::SampleResourceDescriptor => {
            SpkNestedResourceBody::Sample(decode_sample_resource(&mut cursor)?)
        }
        SpkNestedResourceKind::SwitchResourceDescriptor => {
            SpkNestedResourceBody::Switch(decode_switch_resource(&mut cursor)?)
        }
        SpkNestedResourceKind::Unknown { discriminator } => {
            let raw = payload[cursor.consumed()..].to_vec();
            cursor.pos = object_size.min(payload.len());
            SpkNestedResourceBody::Unknown { discriminator, raw }
        }
        SpkNestedResourceKind::NotFound => {
            let raw = payload[cursor.consumed()..].to_vec();
            cursor.pos = object_size.min(payload.len());
            SpkNestedResourceBody::Unknown {
                discriminator,
                raw,
            }
        }
    };

    let mut meta = cursor.finish();
    apply_object_size_diagnostics(&mut meta, object_size);
    if b_localised_inferred {
        meta.warnings.push(
            "bLocalised layout inferred from alternate limiter header; value may be ambiguous"
                .to_string(),
        );
    }
    if let SpkNestedResourceBody::Unknown { discriminator, .. } = &nested {
        meta.warnings
            .push(format!("unknown nested resource discriminator 0x{discriminator:08X}"));
    }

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
        meta,
    ))
}

fn read_resource_limiters(
    cursor: &mut DecodeCursor<'_>,
) -> Result<(bool, SpkLimiterInfo, SpkLimiterInfo, bool), SpkDecodeError> {
    let peek = cursor.read_u32()?;
    if peek <= 1 {
        let b_localised = peek != 0;
        let global = read_limiter_info(cursor)?;
        let per = read_limiter_info(cursor)?;
        Ok((b_localised, global, per, false))
    } else {
        let global = SpkLimiterInfo {
            m_max_count: peek,
            m_limitation_rule: cursor.read_u32()?,
        };
        let b_localised = cursor.read_u32()? != 0;
        let per = read_limiter_info(cursor)?;
        Ok((b_localised, global, per, true))
    }
}

fn decode_sample_resource(cursor: &mut DecodeCursor<'_>) -> Result<SpkSampleResourceBody, SpkDecodeError> {
    let discriminator = cursor.read_u32()?;
    if discriminator != DISCRIMINATOR_SAMPLE_RESOURCE {
        return Err(SpkDecodeError::UnknownNestedResource { discriminator });
    }

    let emitter_specs = cursor.read_u32_list("SampleResourceDescriptor.emitterSpecs")?;

    Ok(SpkSampleResourceBody {
        emitter_specs,
        b_looping: cursor.read_bool_u32()?,
        b_tool: cursor.read_bool_u32()?,
        b_is_notifying: cursor.read_bool_u32()?,
        ul_loop_byte: cursor.read_u32()?,
        ul_loop_sample: cursor.read_u32()?,
        ul_bit_rate: cursor.read_u32()?,
        ul_res_notification_user_data: cursor.read_u32()?,
        compression_format: cursor.read_u32()?,
        ul_nb_channels: cursor.read_u32()?,
        ul_freq: cursor.read_u32()?,
        st_tool_source_format: decode_tool_source_format(cursor)?,
        st_wave_marker_list: decode_wave_marker_list(cursor)?,
        auto_ducking_set_preset_event_id: cursor.read_u32()?,
        bus_id: cursor.read_u32()?,
        platform_specific_properties: SpkPlatformSpecificProperties {
            size: cursor.read_u32()?,
            is_blob: cursor.read_bool_u32()?,
            unk1: cursor.read_u32()?,
            raw_size: None,
        },
        ul_attack_length_sample: cursor.read_u32()?,
        ul_attack_length_byte: cursor.read_u32()?,
        ul_loop_length_sample: cursor.read_u32()?,
        ul_loop_length_byte: cursor.read_u32()?,
    })
}

fn decode_tool_source_format(
    cursor: &mut DecodeCursor<'_>,
) -> Result<SpkToolSourceFormat, SpkDecodeError> {
    let l_transfer_rate = cursor.read_i32()?;
    let ul_nb_bytes = cursor.read_u32()?;
    let ul_nb_samples = cursor.read_u32()?;
    let is_mtt_interlaced = cursor.read_u32()?;
    let b_stream = cursor.read_bool_u32()?;

    let (data_ref, streaming) = if b_stream {
        (
            None,
            Some(SpkStreamingSourceFormat {
                b_zero_latency: cursor.read_bool_u32()?,
                zl_mem_part_in_bytes: cursor.read_u32()?,
                ul_offset_data: cursor.read_u32()?,
                data_id: cursor.read_u32()?,
                stream_ref: cursor.read_u32()?,
                u_snd_data_zero_latency_mem_part: cursor.read_u32()?,
            }),
        )
    } else {
        (Some(cursor.read_u32()?), None)
    };

    Ok(SpkToolSourceFormat {
        l_transfer_rate,
        ul_nb_bytes,
        ul_nb_samples,
        is_mtt_interlaced,
        b_stream,
        data_ref,
        streaming,
    })
}

fn decode_wave_marker_list(cursor: &mut DecodeCursor<'_>) -> Result<SpkWaveMarkerList, SpkDecodeError> {
    let string_pool_byte_length = cursor.read_u32()?;
    if string_pool_byte_length > cursor.remaining() as u32 {
        return Err(SpkDecodeError::InvalidListCount {
            count: string_pool_byte_length,
            needed: string_pool_byte_length as usize,
            available: cursor.remaining(),
            context: "SampleResourceDescriptor.stWaveMarkerList.stringPool",
        });
    }

    let pool_start = cursor.consumed();
    cursor.skip(string_pool_byte_length as usize)?;
    let pool_bytes = &cursor.data[pool_start..cursor.consumed()];
    let string_pool = parse_null_terminated_string_pool(pool_bytes);

    let aligned_pos = align_offset_to_4(cursor.consumed());
    let padding = aligned_pos - cursor.consumed();
    cursor.skip(padding)?;

    let wave_marker_count = cursor.read_u32()?;
    let needed = wave_marker_count as usize * 4;
    if needed > cursor.remaining() {
        return Err(SpkDecodeError::InvalidListCount {
            count: wave_marker_count,
            needed,
            available: cursor.remaining(),
            context: "SampleResourceDescriptor.stWaveMarkerList.m_waveMarkers",
        });
    }

    let mut wave_markers = Vec::with_capacity(wave_marker_count as usize);
    for _ in 0..wave_marker_count {
        wave_markers.push(cursor.read_f32()?);
    }

    Ok(SpkWaveMarkerList {
        string_pool,
        wave_markers,
    })
}

fn align_offset_to_4(offset: usize) -> usize {
    (offset + 3) & !3
}

fn parse_null_terminated_string_pool(bytes: &[u8]) -> Vec<String> {
    if bytes.is_empty() {
        return Vec::new();
    }

    let mut strings = Vec::new();
    let mut start = 0;
    for (index, byte) in bytes.iter().enumerate() {
        if *byte == 0 {
            strings.push(String::from_utf8_lossy(&bytes[start..index]).into_owned());
            start = index + 1;
        }
    }
    strings
}

fn decode_switch_resource(cursor: &mut DecodeCursor<'_>) -> Result<SpkSwitchResourceBody, SpkDecodeError> {
    let discriminator = cursor.read_u32()?;
    if discriminator != DISCRIMINATOR_SWITCH_RESOURCE {
        return Err(SpkDecodeError::UnknownNestedResource { discriminator });
    }

    let emitter_specs = cursor.read_u32_list("SwitchResourceDescriptor.emitterSpecs")?;
    let pairs = cursor.read_pairs("SwitchResourceDescriptor.m_elements")?;
    let m_elements = pairs
        .into_iter()
        .map(|(resource_id, switch_value_id)| SpkSwitchResourceElement {
            resource_id,
            switch_value_id,
        })
        .collect();

    Ok(SpkSwitchResourceBody {
        emitter_specs,
        m_elements,
        switch_type_id: cursor.read_u32()?,
        default_switch_value_id: cursor.read_u32()?,
        b_dynamic: cursor.read_bool_u32()?,
    })
}

fn read_u32_at(payload: &[u8], offset: usize) -> Result<u32, SpkDecodeError> {
    read_u32_le(payload, offset).map_err(|_| SpkDecodeError::UnexpectedEndOfPayload {
        offset,
        needed: 4,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::spk_object::{analyze_spk_objects, DISCRIMINATOR_RESOURCE, SPK_OBJECT_HEADER_PREFIX};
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

    fn analyze_reference(name: &str) -> crate::spk_object::SpkObjectAnalysisReport {
        let data = load_reference_spk(name);
        analyze_spk_objects(&data)
            .unwrap_or_else(|err| panic!("failed to analyze reference SPK {name}: {err}"))
    }

    fn decoded_body<'a>(
        report: &'a crate::spk_object::SpkObjectAnalysisReport,
        index: usize,
    ) -> &'a SpkDecodedBody {
        report.objects[index]
            .decoded
            .as_ref()
            .expect("expected decoded body")
    }

    #[test]
    fn snd_data_payload_size_and_ogg() {
        let report = analyze_reference("0000462b.spk");
        let body = decoded_body(&report, 0);
        let SpkDecodedBody::SndData(snd) = body else {
            panic!("expected SndData");
        };

        assert_eq!(snd.audio_payload.len(), 24845);
        assert_eq!(snd.detected_format, SpkAudioFormatHint::Ogg);
        assert_eq!(snd.header.unk5, SPK_SND_DATA_UNK5);
        assert_eq!(report.objects[0].decode_meta.consumed_bytes, 24873);
        assert!(report.objects[0].decode_meta.remainder.is_empty());
    }

    #[test]
    fn sample_resource_fields_462b() {
        let report = analyze_reference("0000462b.spk");
        let body = decoded_body(&report, 1);
        let SpkDecodedBody::Resource(resource) = body else {
            panic!("expected Resource");
        };
        let SpkNestedResourceBody::Sample(sample) = &resource.nested else {
            panic!("expected SampleResource");
        };

        assert!(!resource.b_localised);
        assert_eq!(resource.e_type, 1);
        assert!(sample.b_looping);
        assert!(sample.b_tool);
        assert!(!sample.b_is_notifying);
        assert_eq!(sample.compression_format, 4);
        assert_eq!(sample.ul_nb_channels, 1);
        assert_eq!(sample.ul_freq, 44100);
        assert_eq!(sample.st_tool_source_format.ul_nb_bytes, 24845);
        assert_eq!(sample.st_tool_source_format.data_ref, Some(0x0000_4617));
        assert_eq!(sample.ul_loop_length_sample, 85248);
        assert_eq!(sample.ul_loop_length_byte, 24845);
        assert_eq!(sample.emitter_specs, vec![0x0002_267B]);
        assert_eq!(sample.bus_id, 11183);
    }

    #[test]
    fn play_event_fields_462b() {
        let report = analyze_reference("0000462b.spk");
        let body = decoded_body(&report, 2);
        let SpkDecodedBody::PlayEvent(play) = body else {
            panic!("expected PlayEvent");
        };

        assert_eq!(play.common.l_prio, 30);
        assert_eq!(play.common.virtualization_logic, 3);
        assert_eq!(play.common.is_looping_child_resource, 1);
        assert_eq!(play.resource_ref, 0x0000_4621);
        assert_eq!(play.f_de_tune_delta, 0.0);
        assert_eq!(play.f_val_pitch_stat, 1.0);
        assert_eq!(play.f_fade_duration, 0.0);
        assert_eq!(play.e_fade_type, 0);
        assert!(play.common.b_dynamic);
    }

    #[test]
    fn switch_event_elements_ea64() {
        let report = analyze_reference("0004ea64.spk");
        let body = decoded_body(&report, 0);
        let SpkDecodedBody::SwitchEvent(switch) = body else {
            panic!("expected SwitchEvent");
        };

        assert_eq!(switch.switch_type_id, 17227);
        assert_eq!(switch.default_event, 0x0004_EAA6);
        assert_eq!(switch.m_elements.len(), 4);
        assert_eq!(switch.m_elements[0].event_ref, 0x0011_0BC7);
        assert_eq!(switch.m_elements[0].switch_value_id, 17228);
        assert_eq!(switch.m_elements[3].switch_value_id, 1211638);
    }

    #[test]
    fn switch_event_diff_ea64_51a9() {
        let ea64 = analyze_reference("0004ea64.spk");
        let b9 = analyze_reference("51a918b9.spk");

        let SpkDecodedBody::SwitchEvent(ea64_switch) = decoded_body(&ea64, 0) else {
            panic!("expected SwitchEvent");
        };
        let SpkDecodedBody::SwitchEvent(b9_switch) = decoded_body(&b9, 0) else {
            panic!("expected SwitchEvent");
        };

        let ea64_ids: Vec<u32> = ea64_switch
            .m_elements
            .iter()
            .map(|e| e.switch_value_id)
            .collect();
        let b9_ids: Vec<u32> = b9_switch
            .m_elements
            .iter()
            .map(|e| e.switch_value_id)
            .collect();
        assert_eq!(ea64_ids, b9_ids);

        let ea64_refs: Vec<u32> = ea64_switch.m_elements.iter().map(|e| e.event_ref).collect();
        let b9_refs: Vec<u32> = b9_switch.m_elements.iter().map(|e| e.event_ref).collect();
        assert_ne!(ea64_refs, b9_refs);
        assert_eq!(b9_refs, vec![0x933B_99D6; 4]);
        assert_eq!(b9_switch.default_event, 0x933B_99D6);
    }

    #[test]
    fn switch_resource_14_elements() {
        let report = analyze_reference("0004ea64.spk");
        let switch_resource = report
            .objects
            .iter()
            .find(|object| {
                matches!(
                    object.decoded.as_ref(),
                    Some(SpkDecodedBody::Resource(SpkResourceBody {
                        nested: SpkNestedResourceBody::Switch(_),
                        ..
                    }))
                )
            })
            .expect("expected SwitchResource");

        let SpkDecodedBody::Resource(resource) = switch_resource.decoded.as_ref().unwrap() else {
            panic!("expected Resource");
        };
        let SpkNestedResourceBody::Switch(switch) = &resource.nested else {
            panic!("expected Switch nested");
        };

        assert_eq!(resource.e_type, 3);
        assert_eq!(switch.m_elements.len(), 14);
        assert_eq!(switch.m_elements[0].resource_id, 1091443);
        assert_eq!(switch.m_elements[0].switch_value_id, 1103252);
        assert_eq!(switch.switch_type_id, 1103251);
        assert_eq!(switch.default_switch_value_id, 1103260);
        assert!(!switch.b_dynamic);
    }

    #[test]
    fn sample_variants_stereo_48k_cf2() {
        let report = analyze_reference("0004ea64.spk");
        let sample_resource = report
            .objects
            .iter()
            .find(|object| object.object_id == 1091443)
            .expect("expected resource 1091443");

        let SpkDecodedBody::Resource(resource) = sample_resource.decoded.as_ref().unwrap() else {
            panic!("expected Resource");
        };
        let SpkNestedResourceBody::Sample(sample) = &resource.nested else {
            panic!("expected Sample");
        };

        assert_eq!(sample.ul_nb_channels, 2);
        assert_eq!(sample.ul_freq, 48000);
        assert_eq!(sample.compression_format, 2);
        assert!(!sample.b_looping);
    }

    #[test]
    fn all_reference_spks_decode() {
        for name in [
            "0000462b.spk",
            "0004ea64.spk",
            "326931fb.spk",
            "51a918b9.spk",
            "000deb12.spk",
            "0001a4a2.spk",
            "000226ab.spk",
            "0004d660.spk",
            "00127cef.spk",
            "00128654.spk",
        ] {
            let report = analyze_reference(name);
            assert!(!report.objects.is_empty(), "{name} should have objects");
            for object in &report.objects {
                if matches!(object.kind, SpkObjectKind::Unknown { .. }) {
                    assert!(object.decoded.is_none());
                } else {
                    assert!(
                        object.decoded.is_some(),
                        "{name} object {} should decode",
                        object.index
                    );
                }
            }
        }
    }

    #[test]
    fn bytes_consumed_lte_object_size() {
        for name in [
            "0000462b.spk",
            "0004ea64.spk",
            "326931fb.spk",
            "51a918b9.spk",
            "000deb12.spk",
            "0001a4a2.spk",
            "000226ab.spk",
            "0004d660.spk",
            "00127cef.spk",
            "00128654.spk",
        ] {
            let report = analyze_reference(name);
            for object in &report.objects {
                assert!(
                    object.decode_meta.consumed_bytes <= object.object_size as usize,
                    "{name} object {} consumed too many bytes",
                    object.index
                );
            }
        }
    }

    #[test]
    fn invalid_list_count_returns_error() {
        let mut payload = vec![0u8; 128];
        write_resource_test_header(&mut payload, DISCRIMINATOR_RESOURCE);
        payload[0x48..0x4C].copy_from_slice(&1u32.to_le_bytes());
        payload[0x4C..0x50].copy_from_slice(&DISCRIMINATOR_SAMPLE_RESOURCE.to_le_bytes());
        payload[0x50..0x54].copy_from_slice(&100u32.to_le_bytes());

        let (_, meta) = decode_object_payload(
            &SpkObjectKind::ResourceDescriptor,
            &payload,
            payload.len() as u32,
        );
        assert!(!meta.warnings.is_empty());
        assert!(meta.warnings[0].contains("invalid list count"));
    }

    #[test]
    fn unknown_nested_resource_continues() {
        let mut payload = vec![0u8; 96];
        write_resource_test_header(&mut payload, DISCRIMINATOR_RESOURCE);
        payload[0x48..0x4C].copy_from_slice(&1u32.to_le_bytes());
        payload[0x4C..0x50].copy_from_slice(&0xDEAD_BEEFu32.to_le_bytes());
        payload[0x50..0x54].copy_from_slice(&[0xAA, 0xBB, 0xCC, 0xDD]);

        let (decoded, meta) = decode_object_payload(
            &SpkObjectKind::ResourceDescriptor,
            &payload,
            payload.len() as u32,
        );
        let Some(SpkDecodedBody::Resource(resource)) = decoded else {
            panic!("expected resource decode");
        };
        let SpkNestedResourceBody::Unknown { discriminator, raw } = resource.nested else {
            panic!("expected unknown nested");
        };
        assert_eq!(discriminator, 0xDEAD_BEEF);
        assert!(!raw.is_empty());
        assert!(meta.warnings.iter().any(|w| w.contains("unknown nested")));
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

    fn sample_bodies(
        report: &crate::spk_object::SpkObjectAnalysisReport,
    ) -> Vec<&SpkSampleResourceBody> {
        report
            .objects
            .iter()
            .filter_map(|object| {
                let SpkDecodedBody::Resource(resource) = object.decoded.as_ref()? else {
                    return None;
                };
                let SpkNestedResourceBody::Sample(sample) = &resource.nested else {
                    return None;
                };
                Some(sample)
            })
            .collect()
    }

    fn assert_issue86_samples_fully_consumed(name: &str) {
        let report = analyze_reference(name);
        for object in &report.objects {
            let Some(decoded) = &object.decoded else {
                continue;
            };
            let SpkDecodedBody::Resource(resource) = decoded else {
                continue;
            };
            let SpkNestedResourceBody::Sample(_) = &resource.nested else {
                continue;
            };
            assert!(
                object.decode_meta.remainder.is_empty(),
                "{name} sample object {} has remainder {:?}",
                object.index,
                object.decode_meta.remainder
            );
            assert_eq!(
                object.decode_meta.consumed_bytes,
                object.object_size as usize,
                "{name} sample object {} should fully consume payload",
                object.index
            );
        }
    }

    #[test]
    fn parse_null_terminated_string_pool_cases() {
        assert!(parse_null_terminated_string_pool(&[]).is_empty());
        assert_eq!(parse_null_terminated_string_pool(&[0]), vec!["".to_string()]);
        assert_eq!(
            parse_null_terminated_string_pool(&[0, 0]),
            vec!["", ""].into_iter().map(str::to_string).collect::<Vec<_>>()
        );
        assert_eq!(
            parse_null_terminated_string_pool(b"Coins\0"),
            vec!["Coins".to_string()]
        );
        assert_eq!(
            parse_null_terminated_string_pool(b"PICKUPSPAWN\0"),
            vec!["PICKUPSPAWN".to_string()]
        );
    }

    #[test]
    fn issue86_reference_spks_fully_consume_sample_resources() {
        for name in [
            "000deb12.spk",
            "0001a4a2.spk",
            "000226ab.spk",
            "0004d660.spk",
            "00127cef.spk",
            "00128654.spk",
        ] {
            assert_issue86_samples_fully_consumed(name);
        }
    }

    #[test]
    fn wave_marker_list_variants_000deb12() {
        let report = analyze_reference("000deb12.spk");
        let samples = sample_bodies(&report);
        assert_eq!(samples.len(), 3);

        assert_eq!(samples[0].st_wave_marker_list.string_pool, vec!["".to_string()]);
        assert_eq!(samples[0].st_wave_marker_list.wave_markers.len(), 1);
        assert!(!samples[0].st_tool_source_format.b_stream);

        assert_eq!(
            samples[1].st_wave_marker_list.string_pool,
            vec!["", ""].into_iter().map(str::to_string).collect::<Vec<_>>()
        );
        assert_eq!(samples[1].st_wave_marker_list.wave_markers.len(), 2);

        assert!(samples[2].st_wave_marker_list.string_pool.is_empty());
        assert!(samples[2].st_wave_marker_list.wave_markers.is_empty());
    }

    #[test]
    fn wave_marker_list_streaming_empty_0001a4a2() {
        let report = analyze_reference("0001a4a2.spk");
        let samples = sample_bodies(&report);
        assert_eq!(samples.len(), 1);
        let sample = samples[0];
        assert!(sample.st_tool_source_format.b_stream);
        let streaming = sample
            .st_tool_source_format
            .streaming
            .as_ref()
            .expect("streaming fields");
        assert_eq!(streaming.stream_ref, 0x0001_A496);
        assert_eq!(streaming.data_id, 107_670);
        assert!(sample.st_wave_marker_list.string_pool.is_empty());
        assert!(sample.st_wave_marker_list.wave_markers.is_empty());
    }

    #[test]
    fn wave_marker_list_named_string_000226ab() {
        let report = analyze_reference("000226ab.spk");
        let samples = sample_bodies(&report);
        assert_eq!(samples.len(), 1);
        assert_eq!(
            samples[0].st_wave_marker_list.string_pool,
            vec!["Coins".to_string()]
        );
        assert_eq!(samples[0].st_wave_marker_list.wave_markers.len(), 1);
    }

    #[test]
    fn wave_marker_list_named_string_0004d660() {
        let report = analyze_reference("0004d660.spk");
        let samples = sample_bodies(&report);
        assert_eq!(samples.len(), 1);
        assert_eq!(
            samples[0].st_wave_marker_list.string_pool,
            vec!["PICKUPSPAWN".to_string()]
        );
        assert_eq!(samples[0].st_wave_marker_list.wave_markers.len(), 1);
        assert_eq!(samples[0].st_wave_marker_list.wave_markers[0], 0.0);
    }

    #[test]
    fn wave_marker_list_streaming_empty_string_00127cef() {
        let report = analyze_reference("00127cef.spk");
        let samples = sample_bodies(&report);
        assert_eq!(samples.len(), 1);
        let sample = samples[0];
        assert!(sample.st_tool_source_format.b_stream);
        assert_eq!(sample.st_wave_marker_list.string_pool, vec!["".to_string()]);
        assert_eq!(sample.st_wave_marker_list.wave_markers.len(), 1);
        assert_eq!(sample.st_wave_marker_list.wave_markers[0], 0.0);
    }

    #[test]
    fn wave_marker_list_large_pool_00128654() {
        let report = analyze_reference("00128654.spk");
        let samples = sample_bodies(&report);
        assert_eq!(samples.len(), 1);
        let markers = &samples[0].st_wave_marker_list;
        assert_eq!(markers.string_pool.len(), 15);
        assert_eq!(markers.string_pool[0], "Marker 16");
        assert_eq!(markers.string_pool[14], "Marker 15");
        assert_eq!(markers.wave_markers.len(), 15);
        assert_eq!(markers.wave_markers[0], 0.0);
    }

    #[test]
    fn localized_sample_resource_326931fb() {
        let report = analyze_reference("326931fb.spk");
        let body = decoded_body(&report, 1);
        let SpkDecodedBody::Resource(resource) = body else {
            panic!("expected Resource");
        };
        assert!(resource.b_localised);
        let SpkNestedResourceBody::Sample(sample) = &resource.nested else {
            panic!("expected Sample");
        };
        assert_eq!(sample.st_tool_source_format.data_ref, Some(0x264F_7E99));
    }

    fn play_event_objects<'a>(
        report: &'a crate::spk_object::SpkObjectAnalysisReport,
    ) -> Vec<&'a crate::spk_object::SpkParsedObject> {
        report
            .objects
            .iter()
            .filter(|object| matches!(object.kind, crate::spk_object::SpkObjectKind::PlayEventDescriptor))
            .collect()
    }

    #[test]
    fn play_event_crc_trailer_reference_spks() {
        let cases = [
            "0001a4a2.spk",
            "000226ab.spk",
            "0004d660.spk",
            "00127cef.spk",
            "00128654.spk",
            "000deb12.spk",
        ];

        for name in cases {
            let report = analyze_reference(name);
            let play_events = play_event_objects(&report);
            assert!(
                !play_events.is_empty(),
                "expected at least one PlayEventDescriptor in {name}"
            );

            for object in play_events {
                assert!(
                    object.decoded.is_some(),
                    "expected decoded PlayEvent body in {name} at index {}",
                    object.index
                );
                assert!(
                    object.decode_meta.remainder.is_empty(),
                    "expected empty remainder for PlayEvent in {name} at index {}",
                    object.index
                );
                assert_eq!(
                    object.decode_meta.consumed_bytes,
                    object.object_size as usize,
                    "expected full consumption for PlayEvent in {name} at index {}",
                    object.index
                );
                assert!(
                    object
                        .decode_meta
                        .warnings
                        .iter()
                        .all(|warning| !warning.starts_with(PLAY_EVENT_CRC_MISMATCH_PREFIX)),
                    "unexpected CRC mismatch warning in {name} at index {}: {:?}",
                    object.index,
                    object.decode_meta.warnings
                );
            }
        }
    }

    #[test]
    fn play_event_crc_known_values() {
        use crate::hash::crc32_bytes;
        use crate::spk_object::SPK_TYPE_DISCRIMINATOR_OFFSET;

        let cases = [
            ("0001a4a2.spk", 0xA38B_C2D5),
            ("000226ab.spk", 0x8FF1_6D59),
            ("0004d660.spk", 0xEA5B_F342),
            ("00127cef.spk", 0x2733_378E),
            ("00128654.spk", 0x018C_0B87),
            ("000deb12.spk", 0x5366_7EB0),
        ];

        for (name, expected_crc) in cases {
            let data = load_reference_spk(name);
            let report = analyze_reference(name);
            let play_events = play_event_objects(&report);
            assert_eq!(play_events.len(), 1, "expected one PlayEvent in {name}");

            let object = play_events[0];
            let payload_start = object.payload_offset;
            let payload_end = payload_start + object.object_size as usize;
            let payload = &data[payload_start..payload_end];
            let crc_region_end = payload.len() - DESCRIPTOR_CRC_TRAILER_SIZE;
            let stored_crc = read_u32_le(payload, crc_region_end).expect("crc trailer");
            let calculated_crc =
                crc32_bytes(&payload[SPK_TYPE_DISCRIMINATOR_OFFSET..crc_region_end]);

            assert_eq!(
                stored_crc, expected_crc,
                "stored CRC mismatch in {name}"
            );
            assert_eq!(
                calculated_crc, expected_crc,
                "calculated CRC mismatch in {name}"
            );
            assert_eq!(stored_crc, calculated_crc, "CRC validation failed in {name}");
        }
    }

    fn switch_event_objects<'a>(
        report: &'a crate::spk_object::SpkObjectAnalysisReport,
    ) -> Vec<&'a crate::spk_object::SpkParsedObject> {
        report
            .objects
            .iter()
            .filter(|object| matches!(object.kind, crate::spk_object::SpkObjectKind::SwitchEventDescriptor))
            .collect()
    }

    #[test]
    fn switch_event_crc_trailer_reference_spks() {
        let cases = [
            "00018079.spk",
            "0001707c.spk",
            "001277a6.spk",
            "0010a8f4.spk",
            "0004eacc.spk",
            "000b22a9.spk",
        ];

        for name in cases {
            let report = analyze_reference(name);
            let switch_events = switch_event_objects(&report);
            assert!(
                !switch_events.is_empty(),
                "expected at least one SwitchEventDescriptor in {name}"
            );

            for object in switch_events {
                assert!(
                    object.decoded.is_some(),
                    "expected decoded SwitchEvent body in {name} at index {}",
                    object.index
                );
                assert!(
                    object.decode_meta.remainder.is_empty(),
                    "expected empty remainder for SwitchEvent in {name} at index {}",
                    object.index
                );
                assert_eq!(
                    object.decode_meta.consumed_bytes,
                    object.object_size as usize,
                    "expected full consumption for SwitchEvent in {name} at index {}",
                    object.index
                );
                assert!(
                    object
                        .decode_meta
                        .warnings
                        .iter()
                        .all(|warning| !warning.starts_with(SWITCH_EVENT_CRC_MISMATCH_PREFIX)),
                    "unexpected CRC mismatch warning in {name} at index {}: {:?}",
                    object.index,
                    object.decode_meta.warnings
                );
            }
        }
    }

    #[test]
    fn switch_event_crc_known_values() {
        use crate::hash::crc32_bytes;
        use crate::spk_object::SPK_TYPE_DISCRIMINATOR_OFFSET;

        let cases = [
            ("00018079.spk", 0xB1C8_3FD4),
            ("0001707c.spk", 0xCD9B_FF7B),
            ("001277a6.spk", 0x1DBB_2AB5),
            ("0010a8f4.spk", 0x6CA2_4B52),
            ("0004eacc.spk", 0x60A7_8EB8),
            ("000b22a9.spk", 0x8DAC_31A6),
        ];

        for (name, expected_crc) in cases {
            let data = load_reference_spk(name);
            let report = analyze_reference(name);
            let switch_events = switch_event_objects(&report);
            assert_eq!(switch_events.len(), 1, "expected one SwitchEvent in {name}");

            let object = switch_events[0];
            let payload_start = object.payload_offset;
            let payload_end = payload_start + object.object_size as usize;
            let payload = &data[payload_start..payload_end];
            let crc_region_end = payload.len() - DESCRIPTOR_CRC_TRAILER_SIZE;
            let stored_crc = read_u32_le(payload, crc_region_end).expect("crc trailer");
            let calculated_crc =
                crc32_bytes(&payload[SPK_TYPE_DISCRIMINATOR_OFFSET..crc_region_end]);

            assert_eq!(
                stored_crc, expected_crc,
                "stored CRC mismatch in {name}"
            );
            assert_eq!(
                calculated_crc, expected_crc,
                "calculated CRC mismatch in {name}"
            );
            assert_eq!(stored_crc, calculated_crc, "CRC validation failed in {name}");
        }
    }

    fn stop_event_objects<'a>(
        report: &'a crate::spk_object::SpkObjectAnalysisReport,
    ) -> Vec<&'a crate::spk_object::SpkParsedObject> {
        report
            .objects
            .iter()
            .filter(|object| {
                matches!(
                    object.kind,
                    crate::spk_object::SpkObjectKind::StopEventDescriptor
                )
            })
            .collect()
    }

    const STOP_EVENT_DESCRIPTOR_SIZE: usize = 124;

    #[test]
    fn stop_event_crc_trailer_reference_spks() {
        let cases = [
            "0000438f.spk",
            "00001594.spk",
            "00001601.spk",
            "00001c30.spk",
            "000015c2.spk",
            "0000418b.spk",
        ];

        for name in cases {
            let report = analyze_reference(name);
            let stop_events = stop_event_objects(&report);
            assert_eq!(
                stop_events.len(),
                1,
                "expected one StopEventDescriptor in {name}"
            );

            let object = stop_events[0];
            assert_eq!(
                object.object_size as usize,
                STOP_EVENT_DESCRIPTOR_SIZE,
                "unexpected object size in {name}"
            );
            assert!(
                object.decoded.is_some(),
                "expected decoded StopEvent body in {name}"
            );
            assert!(
                object.decode_meta.remainder.is_empty(),
                "expected empty remainder for StopEvent in {name}"
            );
            assert_eq!(
                object.decode_meta.consumed_bytes,
                STOP_EVENT_DESCRIPTOR_SIZE,
                "expected full consumption for StopEvent in {name}"
            );
            assert!(
                object
                    .decode_meta
                    .warnings
                    .iter()
                    .all(|warning| !warning.starts_with(STOP_EVENT_CRC_MISMATCH_PREFIX)),
                "unexpected CRC mismatch warning in {name}: {:?}",
                object.decode_meta.warnings
            );
        }
    }

    #[test]
    fn stop_event_crc_known_values() {
        use crate::hash::crc32_bytes;
        use crate::spk_object::SPK_TYPE_DISCRIMINATOR_OFFSET;

        let cases = [
            ("0000438f.spk", 0x26A4_1C74),
            ("00001594.spk", 0x7238_E154),
            ("00001601.spk", 0xF682_3D5E),
            ("00001c30.spk", 0xDF1E_77FA),
            ("000015c2.spk", 0x554E_2611),
            ("0000418b.spk", 0x564C_4CFF),
        ];

        for (name, expected_crc) in cases {
            let data = load_reference_spk(name);
            let report = analyze_reference(name);
            let stop_events = stop_event_objects(&report);
            assert_eq!(stop_events.len(), 1, "expected one StopEvent in {name}");

            let object = stop_events[0];
            let payload_start = object.payload_offset;
            let payload_end = payload_start + object.object_size as usize;
            let payload = &data[payload_start..payload_end];
            let crc_region_end = payload.len() - DESCRIPTOR_CRC_TRAILER_SIZE;
            let stored_crc = read_u32_le(payload, crc_region_end).expect("crc trailer");
            let calculated_crc =
                crc32_bytes(&payload[SPK_TYPE_DISCRIMINATOR_OFFSET..crc_region_end]);

            assert_eq!(
                stored_crc, expected_crc,
                "stored CRC mismatch in {name}"
            );
            assert_eq!(
                calculated_crc, expected_crc,
                "calculated CRC mismatch in {name}"
            );
            assert_eq!(stored_crc, calculated_crc, "CRC validation failed in {name}");
        }
    }

    #[test]
    fn stop_event_reference_field_values() {
        let cases: [(&str, u32, f32); 6] = [
            ("0000438f.spk", 0x0000_438E, 0.0),
            ("00001594.spk", 0x0000_158F, 4.0),
            ("00001601.spk", 0x0000_15FF, 1.5),
            ("00001c30.spk", 0x0000_1C2F, 0.0),
            ("000015c2.spk", 0x0000_15B5, 0.19999699),
            ("0000418b.spk", 0x0000_4189, 2.0),
        ];

        for (name, expected_u_evt, expected_fade) in cases {
            let report = analyze_reference(name);
            let stop_events = stop_event_objects(&report);
            assert_eq!(stop_events.len(), 1, "expected one StopEvent in {name}");

            let SpkDecodedBody::StopEvent(stop) = stop_events[0].decoded.as_ref().unwrap() else {
                panic!("expected StopEvent body in {name}");
            };
            assert_eq!(stop.u_evt, expected_u_evt, "uEvt mismatch in {name}");
            assert_eq!(
                stop.f_fade_duration, expected_fade,
                "fFadeDuration mismatch in {name}"
            );
            assert_eq!(stop.e_fade_type, 0, "eFadeType mismatch in {name}");
        }
    }

    fn multi_event_objects<'a>(
        report: &'a crate::spk_object::SpkObjectAnalysisReport,
    ) -> Vec<&'a crate::spk_object::SpkParsedObject> {
        report
            .objects
            .iter()
            .filter(|object| {
                matches!(
                    object.kind,
                    crate::spk_object::SpkObjectKind::MultiEventDescriptor
                )
            })
            .collect()
    }

    const MULTI_EVENT_DESCRIPTOR_BASE_SIZE: usize = 112;

    #[test]
    fn multi_event_reference_spks() {
        let cases: [(&str, usize, &[u32]); 6] = [
            ("00001623.spk", 116, &[0x0000_161D]),
            (
                "00001655.spk",
                120,
                &[0x0000_1654, 0x0001_7176],
            ),
            (
                "000043a6.spk",
                124,
                &[0x0000_4399, 0x0000_4390, 0x0003_A6FA],
            ),
            (
                "0000246d.spk",
                128,
                &[
                    0x0000_245B,
                    0x0000_245C,
                    0x0000_4127,
                    0x0002_228D,
                ],
            ),
            (
                "00004165.spk",
                140,
                &[
                    0x0000_4162,
                    0x0000_4161,
                    0x0002_37B0,
                    0x0001_B3B7,
                    0x0002_37A3,
                    0x0011_9808,
                    0x0011_9813,
                ],
            ),
            (
                "001288d8.spk",
                216,
                &[
                    0x0012_88C9,
                    0x0012_88CA,
                    0x0012_88CB,
                    0x0012_88CC,
                    0x0012_88CD,
                    0x0012_88CE,
                    0x0012_88CF,
                    0x0012_88D1,
                    0x0012_88D2,
                    0x0012_88D3,
                    0x0012_88D4,
                    0x0012_88D5,
                    0x0012_88D6,
                    0x0012_88D7,
                    0x0012_88E8,
                    0x0012_88E9,
                    0x0012_893A,
                    0x0012_8939,
                    0x0012_8938,
                    0x0012_8937,
                    0x0012_8936,
                    0x0012_8935,
                    0x0012_8934,
                    0x0012_8933,
                    0x0012_8932,
                    0x0012_8941,
                ],
            ),
        ];

        for (name, expected_size, expected_events) in cases {
            let report = analyze_reference(name);
            let multi_events = multi_event_objects(&report);
            assert_eq!(
                multi_events.len(),
                1,
                "expected one MultiEventDescriptor in {name}"
            );

            let object = multi_events[0];
            assert_eq!(
                object.object_size as usize,
                expected_size,
                "unexpected object size in {name}"
            );
            assert_eq!(
                MULTI_EVENT_DESCRIPTOR_BASE_SIZE + 4 * expected_events.len(),
                expected_size,
                "size formula mismatch in {name}"
            );
            assert!(
                object.decoded.is_some(),
                "expected decoded MultiEvent body in {name}"
            );
            assert!(
                object.decode_meta.remainder.is_empty(),
                "expected empty remainder for MultiEvent in {name}"
            );
            assert!(
                object.decode_meta.warnings.is_empty(),
                "unexpected warnings for MultiEvent in {name}: {:?}",
                object.decode_meta.warnings
            );
            assert_eq!(
                object.decode_meta.consumed_bytes,
                expected_size,
                "expected full consumption for MultiEvent in {name}"
            );

            let SpkDecodedBody::MultiEvent(multi) = object.decoded.as_ref().unwrap() else {
                panic!("expected MultiEvent body in {name}");
            };
            assert_eq!(
                multi.m_events, expected_events,
                "unexpected m_events in {name}"
            );
        }
    }
}
