//! Gemeinsame SPK-Objektstruktur und Typ-Erkennung (Issue #77, Integration Schritt 2).
//!
//! Baut auf [`crate::spk_container`] auf: liest den bestätigten Objektanfang,
//! klassifiziert bekannte Typ-Discriminators und sammelt Diagnosen für unbekannte Typen.

use crate::spk_container::{parse_spk_container, read_u32_le, SpkContainerError, SpkObjectEntry};
use crate::spk_decode::{
    decode_object_payload, read_snd_data_header, SpkDecodeMeta, SpkDecodedBody, SPK_SND_DATA_HEADER_SIZE,
    SPK_SND_DATA_UNK5,
};
use thiserror::Error;

pub const SPK_OBJECT_HEADER_PREFIX: u32 = 0x0003_2A02;
pub const SPK_OBJECT_HEADER_SIZE: usize = 36;

pub const DISCRIMINATOR_SWITCH_EVENT: u32 = 0x8AE1_8554;
pub const DISCRIMINATOR_RESOURCE: u32 = 0x17CE_46D9;
pub const DISCRIMINATOR_PLAY_EVENT: u32 = 0x5CDC_52AB;
pub const DISCRIMINATOR_MULTI_EVENT: u32 = 0x014B_E188;
pub const DISCRIMINATOR_STOP_EVENT: u32 = 0xC9EF_FBDD;
pub const DISCRIMINATOR_SAMPLE_RESOURCE: u32 = 0x93B1_ECE5;
pub const DISCRIMINATOR_SWITCH_RESOURCE: u32 = 0x599C_81FA;

const TYPE_DISCRIMINATOR_OFFSET: usize = 0x1C;
pub(crate) const SPK_TYPE_DISCRIMINATOR_OFFSET: usize = TYPE_DISCRIMINATOR_OFFSET;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SpkCommonHeader {
    pub prefix: u32,
    pub unk1: u32,
    pub unk2: u32,
    pub unk3: u32,
    pub unk4: u32,
    pub unk5: u32,
    pub field_at_18: u32,
    pub type_discriminator: u32,
    pub id: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SpkObjectKind {
    SndData,
    SwitchEventDescriptor,
    ResourceDescriptor,
    PlayEventDescriptor,
    MultiEventDescriptor,
    StopEventDescriptor,
    Unknown { discriminator: u32 },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SpkNestedResourceKind {
    SampleResourceDescriptor,
    SwitchResourceDescriptor,
    Unknown { discriminator: u32 },
    NotFound,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SpkNestedResourceInfo {
    pub kind: SpkNestedResourceKind,
    pub offset_in_payload: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SpkUnknownTypeDiagnostic {
    pub index: u32,
    pub object_id: u32,
    pub file_offset: usize,
    pub discriminator: u32,
}

#[derive(Debug, Clone, PartialEq)]
pub struct SpkParsedObject {
    pub index: u32,
    pub object_id: u32,
    pub payload_offset: usize,
    pub object_size: u32,
    pub common: SpkCommonHeader,
    pub kind: SpkObjectKind,
    pub nested_resource: Option<SpkNestedResourceInfo>,
    pub decoded: Option<SpkDecodedBody>,
    pub decode_meta: SpkDecodeMeta,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct SpkObjectAnalysisReport {
    pub objects: Vec<SpkParsedObject>,
    pub unknown_types: Vec<SpkUnknownTypeDiagnostic>,
    pub warnings: Vec<String>,
}

#[derive(Debug, Error, PartialEq, Eq)]
pub enum SpkObjectError {
    #[error(
        "object payload too small at index {index} (id 0x{object_id:08X}, offset 0x{payload_offset:X}): needed {needed}, available {available}"
    )]
    PayloadTooSmall {
        index: u32,
        object_id: u32,
        payload_offset: usize,
        needed: usize,
        available: usize,
    },
}

pub fn read_common_header(payload: &[u8]) -> Result<SpkCommonHeader, SpkObjectError> {
    if payload.len() < SPK_OBJECT_HEADER_SIZE {
        return Err(SpkObjectError::PayloadTooSmall {
            index: 0,
            object_id: 0,
            payload_offset: 0,
            needed: SPK_OBJECT_HEADER_SIZE,
            available: payload.len(),
        });
    }

    Ok(SpkCommonHeader {
        prefix: read_u32_at(payload, 0x00),
        unk1: read_u32_at(payload, 0x04),
        unk2: read_u32_at(payload, 0x08),
        unk3: read_u32_at(payload, 0x0C),
        unk4: read_u32_at(payload, 0x10),
        unk5: read_u32_at(payload, 0x14),
        field_at_18: read_u32_at(payload, 0x18),
        type_discriminator: read_u32_at(payload, TYPE_DISCRIMINATOR_OFFSET),
        id: read_u32_at(payload, 0x20),
    })
}

pub fn classify_top_level_type(header: &SpkCommonHeader) -> SpkObjectKind {
    if header.unk5 == SPK_SND_DATA_UNK5 {
        return SpkObjectKind::SndData;
    }

    match header.type_discriminator {
        DISCRIMINATOR_SWITCH_EVENT => SpkObjectKind::SwitchEventDescriptor,
        DISCRIMINATOR_RESOURCE => SpkObjectKind::ResourceDescriptor,
        DISCRIMINATOR_PLAY_EVENT => SpkObjectKind::PlayEventDescriptor,
        DISCRIMINATOR_MULTI_EVENT => SpkObjectKind::MultiEventDescriptor,
        DISCRIMINATOR_STOP_EVENT => SpkObjectKind::StopEventDescriptor,
        other => SpkObjectKind::Unknown {
            discriminator: other,
        },
    }
}

pub fn classify_nested_resource_type(discriminator: u32) -> SpkNestedResourceKind {
    match discriminator {
        DISCRIMINATOR_SAMPLE_RESOURCE => SpkNestedResourceKind::SampleResourceDescriptor,
        DISCRIMINATOR_SWITCH_RESOURCE => SpkNestedResourceKind::SwitchResourceDescriptor,
        other => SpkNestedResourceKind::Unknown { discriminator: other },
    }
}

pub fn find_nested_resource_kind(payload: &[u8], search_start: usize) -> SpkNestedResourceInfo {
    let mut offset = search_start.next_multiple_of(4);
    while offset + 4 <= payload.len() {
        let Some(value) = read_u32_at_safe(payload, offset) else {
            break;
        };
        match value {
            DISCRIMINATOR_SAMPLE_RESOURCE => {
                return SpkNestedResourceInfo {
                    kind: SpkNestedResourceKind::SampleResourceDescriptor,
                    offset_in_payload: offset,
                };
            }
            DISCRIMINATOR_SWITCH_RESOURCE => {
                return SpkNestedResourceInfo {
                    kind: SpkNestedResourceKind::SwitchResourceDescriptor,
                    offset_in_payload: offset,
                };
            }
            _ => offset += 4,
        }
    }

    SpkNestedResourceInfo {
        kind: SpkNestedResourceKind::NotFound,
        offset_in_payload: 0,
    }
}

pub fn analyze_spk_objects(data: &[u8]) -> Result<SpkObjectAnalysisReport, SpkContainerError> {
    let container = parse_spk_container(data)?;
    Ok(analyze_spk_container_objects(data, &container.objects))
}

pub fn analyze_spk_container_objects(
    data: &[u8],
    entries: &[SpkObjectEntry],
) -> SpkObjectAnalysisReport {
    let mut report = SpkObjectAnalysisReport::default();

    for entry in entries {
        match analyze_object_entry(data, entry) {
            Ok(parsed) => {
                if let SpkObjectKind::Unknown { discriminator } = parsed.kind {
                    report.unknown_types.push(SpkUnknownTypeDiagnostic {
                        index: entry.index,
                        object_id: entry.object_id,
                        file_offset: entry.payload_offset + TYPE_DISCRIMINATOR_OFFSET,
                        discriminator,
                    });
                }
                report.warnings.extend(parsed.decode_meta.warnings.clone());
                report.objects.push(parsed);
            }
            Err(SpkObjectError::PayloadTooSmall {
                index,
                object_id,
                payload_offset,
                needed,
                available,
            }) => {
                let message = format!(
                    "object payload too small at index {index} (id 0x{object_id:08X}, offset 0x{payload_offset:X}): needed {needed}, available {available}"
                );
                report.warnings.push(message);
                report.objects.push(build_payload_too_small_placeholder(
                    data,
                    entry,
                    needed,
                    available,
                ));
                report.unknown_types.push(SpkUnknownTypeDiagnostic {
                    index: entry.index,
                    object_id: entry.object_id,
                    file_offset: entry.payload_offset,
                    discriminator: 0,
                });
            }
        }
    }

    report
}

fn build_payload_too_small_placeholder(
    data: &[u8],
    entry: &SpkObjectEntry,
    needed: usize,
    available: usize,
) -> SpkParsedObject {
    let payload = entry.payload(data);
    let common = if let Ok(header) = read_common_header(payload) {
        header
    } else {
        SpkCommonHeader {
            prefix: read_u32_at_safe(payload, 0).unwrap_or(0),
            unk1: read_u32_at_safe(payload, 0x04).unwrap_or(0),
            unk2: read_u32_at_safe(payload, 0x08).unwrap_or(0),
            unk3: read_u32_at_safe(payload, 0x0C).unwrap_or(0),
            unk4: read_u32_at_safe(payload, 0x10).unwrap_or(0),
            unk5: read_u32_at_safe(payload, 0x14).unwrap_or(0),
            field_at_18: read_u32_at_safe(payload, 0x18).unwrap_or(0),
            type_discriminator: read_u32_at_safe(payload, TYPE_DISCRIMINATOR_OFFSET).unwrap_or(0),
            id: entry.object_id,
        }
    };

    let discriminator = common.type_discriminator;
    let kind = if discriminator == 0 && common.unk5 == SPK_SND_DATA_UNK5 {
        SpkObjectKind::SndData
    } else {
        classify_top_level_type(&common)
    };

    SpkParsedObject {
        index: entry.index,
        object_id: entry.object_id,
        payload_offset: entry.payload_offset,
        object_size: entry.object_size,
        common,
        kind,
        nested_resource: None,
        decoded: None,
        decode_meta: SpkDecodeMeta {
            consumed_bytes: 0,
            remainder: payload.to_vec(),
            warnings: vec![format!(
                "object payload too small: needed {needed}, available {available}"
            )],
        },
    }
}

fn analyze_object_entry(data: &[u8], entry: &SpkObjectEntry) -> Result<SpkParsedObject, SpkObjectError> {
    let payload = entry.payload(data);
    if payload.len() < SPK_SND_DATA_HEADER_SIZE {
        return Err(SpkObjectError::PayloadTooSmall {
            index: entry.index,
            object_id: entry.object_id,
            payload_offset: entry.payload_offset,
            needed: SPK_SND_DATA_HEADER_SIZE,
            available: payload.len(),
        });
    }

    let snd_header = read_snd_data_header(payload).map_err(|_| SpkObjectError::PayloadTooSmall {
        index: entry.index,
        object_id: entry.object_id,
        payload_offset: entry.payload_offset,
        needed: SPK_SND_DATA_HEADER_SIZE,
        available: payload.len(),
    })?;

    let common = if snd_header.unk5 == SPK_SND_DATA_UNK5 {
        SpkCommonHeader {
            prefix: snd_header.prefix,
            unk1: snd_header.unk1,
            unk2: snd_header.unk2,
            unk3: snd_header.unk3,
            unk4: snd_header.unk4,
            unk5: snd_header.unk5,
            field_at_18: snd_header.field_at_18,
            type_discriminator: 0,
            id: entry.object_id,
        }
    } else {
        if payload.len() < SPK_OBJECT_HEADER_SIZE {
            return Err(SpkObjectError::PayloadTooSmall {
                index: entry.index,
                object_id: entry.object_id,
                payload_offset: entry.payload_offset,
                needed: SPK_OBJECT_HEADER_SIZE,
                available: payload.len(),
            });
        }
        read_common_header(payload)?
    };

    let kind = classify_top_level_type(&common);
    let nested_resource = if matches!(kind, SpkObjectKind::ResourceDescriptor) {
        let nested = find_nested_resource_kind(payload, SPK_OBJECT_HEADER_SIZE);
        if matches!(nested.kind, SpkNestedResourceKind::NotFound) {
            None
        } else {
            Some(nested)
        }
    } else {
        None
    };

    let (decoded, decode_meta) = decode_object_payload(&kind, payload, entry.object_size);

    Ok(SpkParsedObject {
        index: entry.index,
        object_id: entry.object_id,
        payload_offset: entry.payload_offset,
        object_size: entry.object_size,
        common,
        kind,
        nested_resource,
        decoded,
        decode_meta,
    })
}

fn read_u32_at(payload: &[u8], offset: usize) -> u32 {
    read_u32_at_safe(payload, offset).unwrap_or(0)
}

fn read_u32_at_safe(payload: &[u8], offset: usize) -> Option<u32> {
    read_u32_le(payload, offset).ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::spk_container::{parse_spk_container, SPK_MAGIC};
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

    fn analyze_reference(name: &str) -> SpkObjectAnalysisReport {
        let data = load_reference_spk(name);
        analyze_spk_objects(&data)
            .unwrap_or_else(|err| panic!("failed to analyze reference SPK {name}: {err}"))
    }

    fn count_top_level_kinds(
        report: &SpkObjectAnalysisReport,
    ) -> (usize, usize, usize, usize, usize, usize, usize) {
        let mut snd = 0;
        let mut switch = 0;
        let mut resource = 0;
        let mut play = 0;
        let mut multi = 0;
        let mut stop = 0;
        let mut unknown = 0;
        for object in &report.objects {
            match object.kind {
                SpkObjectKind::SndData => snd += 1,
                SpkObjectKind::SwitchEventDescriptor => switch += 1,
                SpkObjectKind::ResourceDescriptor => resource += 1,
                SpkObjectKind::PlayEventDescriptor => play += 1,
                SpkObjectKind::MultiEventDescriptor => multi += 1,
                SpkObjectKind::StopEventDescriptor => stop += 1,
                SpkObjectKind::Unknown { .. } => unknown += 1,
            }
        }
        (snd, switch, resource, play, multi, stop, unknown)
    }

    fn count_nested_kinds(report: &SpkObjectAnalysisReport) -> (usize, usize) {
        let mut sample = 0;
        let mut switch = 0;
        for object in &report.objects {
            if let Some(nested) = &object.nested_resource {
                match nested.kind {
                    SpkNestedResourceKind::SampleResourceDescriptor => sample += 1,
                    SpkNestedResourceKind::SwitchResourceDescriptor => switch += 1,
                    _ => {}
                }
            }
        }
        (sample, switch)
    }

    #[test]
    fn reference_0000462b_objects_classified() {
        let report = analyze_reference("0000462b.spk");

        assert_eq!(report.objects.len(), 3);
        assert_eq!(count_top_level_kinds(&report), (1, 0, 1, 1, 0, 0, 0));
        assert_eq!(count_nested_kinds(&report), (1, 0));
        assert!(report.unknown_types.is_empty());

        assert!(matches!(report.objects[0].kind, SpkObjectKind::SndData));

        assert!(matches!(
            report.objects[1].kind,
            SpkObjectKind::ResourceDescriptor
        ));
        assert!(matches!(
            report.objects[1].nested_resource.as_ref().map(|n| &n.kind),
            Some(SpkNestedResourceKind::SampleResourceDescriptor)
        ));
        assert_eq!(
            report.objects[1].nested_resource.as_ref().unwrap().offset_in_payload,
            0x4C
        );

        assert!(matches!(
            report.objects[2].kind,
            SpkObjectKind::PlayEventDescriptor
        ));
        assert_eq!(report.objects[2].common.type_discriminator, DISCRIMINATOR_PLAY_EVENT);
        assert_eq!(report.objects[2].common.id, 0x0000_462B);
    }

    #[test]
    fn reference_0004ea64_objects_classified() {
        let report = analyze_reference("0004ea64.spk");

        assert_eq!(report.objects.len(), 13);
        assert_eq!(count_top_level_kinds(&report), (0, 1, 11, 1, 0, 0, 0));
        assert_eq!(count_nested_kinds(&report), (10, 1));
        assert!(report.unknown_types.is_empty());

        assert!(matches!(
            report.objects[0].kind,
            SpkObjectKind::SwitchEventDescriptor
        ));
        assert_eq!(
            report.objects[0].common.type_discriminator,
            DISCRIMINATOR_SWITCH_EVENT
        );

        let switch_resource = report
            .objects
            .iter()
            .find(|object| {
                matches!(
                    object.nested_resource.as_ref().map(|n| &n.kind),
                    Some(SpkNestedResourceKind::SwitchResourceDescriptor)
                )
            })
            .expect("expected one SwitchResourceDescriptor");
        assert_eq!(
            switch_resource.nested_resource.as_ref().unwrap().offset_in_payload,
            0x4C
        );

        assert!(matches!(
            report.objects[12].kind,
            SpkObjectKind::PlayEventDescriptor
        ));
    }

    #[test]
    fn reference_326931fb_objects_classified() {
        let report = analyze_reference("326931fb.spk");

        assert_eq!(report.objects.len(), 3);
        assert_eq!(count_top_level_kinds(&report), (1, 0, 1, 1, 0, 0, 0));
        assert_eq!(count_nested_kinds(&report), (1, 0));
        assert!(report.unknown_types.is_empty());

        assert!(matches!(
            report.objects[0].kind,
            SpkObjectKind::PlayEventDescriptor
        ));
        assert!(matches!(
            report.objects[1].kind,
            SpkObjectKind::ResourceDescriptor
        ));
        assert!(matches!(report.objects[2].kind, SpkObjectKind::SndData));
    }

    #[test]
    fn reference_51a918b9_objects_classified() {
        let report = analyze_reference("51a918b9.spk");

        assert_eq!(report.objects.len(), 13);
        assert_eq!(count_top_level_kinds(&report), (0, 1, 11, 1, 0, 0, 0));
        assert_eq!(count_nested_kinds(&report), (10, 1));
        assert!(report.unknown_types.is_empty());
    }

    #[test]
    fn common_header_matches_reference_xml() {
        let report = analyze_reference("0000462b.spk");

        let resource = &report.objects[1];
        assert_eq!(resource.common.unk1, 3_260_313_760);
        assert_eq!(resource.common.unk2, 2_012_574_077);
        assert_eq!(resource.common.unk3, 2_049_114_976);
        assert_eq!(resource.common.unk4, 147_635_903);
        assert_eq!(resource.common.unk5, 536_870_912);
        assert_eq!(resource.common.id, 0x0000_4621);
        assert_eq!(
            resource.common.type_discriminator,
            DISCRIMINATOR_RESOURCE
        );

        let play = &report.objects[2];
        assert_eq!(play.common.unk1, 880_130_577);
        assert_eq!(play.common.unk2, 1_266_808_087);
        assert_eq!(play.common.unk3, 415_645_176);
        assert_eq!(play.common.unk4, 1_716_001_653);
        assert_eq!(play.common.unk5, 268_435_456);
        assert_eq!(play.common.id, 0x0000_462B);
        assert_eq!(play.common.type_discriminator, DISCRIMINATOR_PLAY_EVENT);
    }

    #[test]
    fn unknown_type_continues_processing() {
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
        write_test_header(
            &mut data[second_payload..second_payload + 36],
            0xDEAD_BEEF,
        );

        let report = analyze_spk_objects(&data).expect("synthetic SPK should analyze");
        assert_eq!(report.objects.len(), 2);
        assert_eq!(report.unknown_types.len(), 1);
        assert_eq!(report.unknown_types[0].index, 1);
        assert_eq!(report.unknown_types[0].discriminator, 0xDEAD_BEEF);
        assert!(matches!(
            report.objects[0].kind,
            SpkObjectKind::PlayEventDescriptor
        ));
    }

    #[test]
    fn nested_resource_offsets_found() {
        let report_462b = analyze_reference("0000462b.spk");
        let resource = &report_462b.objects[1];
        assert_eq!(
            resource.nested_resource.as_ref().unwrap().offset_in_payload,
            0x4C
        );

        let report_ea64 = analyze_reference("0004ea64.spk");
        let switch_resource = report_ea64
            .objects
            .iter()
            .find(|object| {
                matches!(
                    object.nested_resource.as_ref().map(|n| &n.kind),
                    Some(SpkNestedResourceKind::SwitchResourceDescriptor)
                )
            })
            .expect("expected SwitchResourceDescriptor");
        assert_eq!(
            switch_resource.nested_resource.as_ref().unwrap().offset_in_payload,
            0x4C
        );
    }

    #[test]
    fn payload_too_small_does_not_panic() {
        let mut data = vec![0u8; 36];
        data[0..4].copy_from_slice(&SPK_MAGIC.to_le_bytes());
        data[4..8].copy_from_slice(&1u32.to_le_bytes());
        data[8..12].copy_from_slice(&0x0000_00ABu32.to_le_bytes());
        data[12..16].copy_from_slice(&20u32.to_le_bytes());

        let container = parse_spk_container(&data).expect("container should parse");
        let report = analyze_spk_container_objects(&data, &container.objects);

        assert_eq!(report.objects.len(), 1);
        assert_eq!(report.warnings.len(), 1);
        assert!(report.warnings[0].contains("payload too small"));
        assert_eq!(report.unknown_types.len(), 1);
        assert!(matches!(
            report.objects[0].kind,
            SpkObjectKind::Unknown { .. } | SpkObjectKind::SndData
        ));
    }

    #[test]
    fn classify_top_level_type_maps_known_discriminators() {
        let play_header = SpkCommonHeader {
            prefix: SPK_OBJECT_HEADER_PREFIX,
            unk1: 0,
            unk2: 0,
            unk3: 0,
            unk4: 0,
            unk5: 0x1000_0000,
            field_at_18: 2,
            type_discriminator: DISCRIMINATOR_PLAY_EVENT,
            id: 1,
        };
        assert!(matches!(
            classify_top_level_type(&play_header),
            SpkObjectKind::PlayEventDescriptor
        ));

        let snd_header = SpkCommonHeader {
            prefix: SPK_OBJECT_HEADER_PREFIX,
            unk1: 0,
            unk2: 0,
            unk3: 0,
            unk4: 0,
            unk5: SPK_SND_DATA_UNK5,
            field_at_18: 2,
            type_discriminator: 0,
            id: 1,
        };
        assert!(matches!(
            classify_top_level_type(&snd_header),
            SpkObjectKind::SndData
        ));

        let unknown_header = SpkCommonHeader {
            prefix: SPK_OBJECT_HEADER_PREFIX,
            unk1: 0,
            unk2: 0,
            unk3: 0,
            unk4: 0,
            unk5: 0x1000_0000,
            field_at_18: 2,
            type_discriminator: 0xAABB_CCDD,
            id: 1,
        };
        assert!(matches!(
            classify_top_level_type(&unknown_header),
            SpkObjectKind::Unknown {
                discriminator: 0xAABB_CCDD
            }
        ));
    }

    #[test]
    fn reference_00001655_multi_event_classified() {
        let report = analyze_reference("00001655.spk");

        assert_eq!(report.objects.len(), 1);
        assert_eq!(count_top_level_kinds(&report), (0, 0, 0, 0, 1, 0, 0));
        assert!(report.unknown_types.is_empty());
        assert!(matches!(
            report.objects[0].kind,
            SpkObjectKind::MultiEventDescriptor
        ));
        assert_eq!(
            report.objects[0].common.type_discriminator,
            DISCRIMINATOR_MULTI_EVENT
        );
        assert_eq!(report.objects[0].object_size, 120);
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
}
