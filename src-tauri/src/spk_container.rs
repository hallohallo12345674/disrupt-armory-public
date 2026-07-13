//! Sicherer Parser für den äußeren SPK-Container (Watch Dogs 1).
//!
//! Format:
//! ```text
//! u32 Magic
//! u32 ObjectCount
//! u32 ObjectIds[ObjectCount]
//! je Objekt: u32 ObjectSize + ObjectPayload[ObjectSize] + Padding bis 4-Byte-Grenze
//! ```

use thiserror::Error;

pub const SPK_MAGIC: u32 = 0x5350_4B02;

const HEADER_SIZE: usize = 8;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SpkContainer {
    pub object_count: u32,
    pub objects: Vec<SpkObjectEntry>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SpkObjectEntry {
    pub index: u32,
    pub object_id: u32,
    pub size_offset: usize,
    pub object_size: u32,
    pub payload_offset: usize,
    pub payload_end: usize,
    pub aligned_end: usize,
}

impl SpkObjectEntry {
    pub fn payload<'a>(&self, data: &'a [u8]) -> &'a [u8] {
        &data[self.payload_offset..self.payload_end]
    }
}

#[derive(Debug, Error, PartialEq, Eq)]
pub enum SpkContainerError {
    #[error("invalid SPK magic: expected 0x{expected:08X}, got 0x{actual:08X}")]
    InvalidMagic { expected: u32, actual: u32 },

    #[error("unexpected end of file at offset 0x{offset:X} (needed {needed} more bytes)")]
    UnexpectedEndOfFile { offset: usize, needed: usize },

    #[error("invalid object count {count} for file size {file_size}")]
    InvalidObjectCount { count: u32, file_size: usize },

    #[error(
        "invalid object size {size} at offset 0x{offset:X} (object index {index}, id 0x{object_id:08X})"
    )]
    InvalidObjectSize {
        index: u32,
        object_id: u32,
        offset: usize,
        size: u32,
    },

    #[error(
        "object at index {index} (id 0x{object_id:08X}) exceeds file bounds: offset 0x{offset:X}, size {size}, file size {file_size}"
    )]
    ObjectExceedsFileBounds {
        index: u32,
        object_id: u32,
        offset: usize,
        size: u32,
        file_size: usize,
    },

    #[error("trailing data after last object at offset 0x{offset:X} ({remaining} bytes remaining)")]
    TrailingData { offset: usize, remaining: usize },
}

pub fn parse_spk_container(data: &[u8]) -> Result<SpkContainer, SpkContainerError> {
    let file_size = data.len();

    if file_size < HEADER_SIZE {
        return Err(SpkContainerError::UnexpectedEndOfFile {
            offset: file_size,
            needed: HEADER_SIZE - file_size,
        });
    }

    let magic = read_u32_le(data, 0)?;
    if magic != SPK_MAGIC {
        return Err(SpkContainerError::InvalidMagic {
            expected: SPK_MAGIC,
            actual: magic,
        });
    }

    let object_count = read_u32_le(data, 4)?;
    validate_object_count(object_count, file_size)?;

    let id_table_end = HEADER_SIZE + object_count as usize * 4;
    if id_table_end > file_size {
        return Err(SpkContainerError::UnexpectedEndOfFile {
            offset: file_size,
            needed: id_table_end - file_size,
        });
    }

    let mut object_ids = Vec::with_capacity(object_count as usize);
    for index in 0..object_count {
        let offset = HEADER_SIZE + index as usize * 4;
        object_ids.push(read_u32_le(data, offset)?);
    }

    let mut objects = Vec::with_capacity(object_count as usize);
    let mut offset = id_table_end;

    for index in 0..object_count {
        let object_id = object_ids[index as usize];

        if offset + 4 > file_size {
            return Err(SpkContainerError::UnexpectedEndOfFile {
                offset,
                needed: 4,
            });
        }

        let size_offset = offset;
        let object_size = read_u32_le(data, offset)?;
        offset += 4;

        let payload_offset = offset;
        let payload_end = payload_offset
            .checked_add(object_size as usize)
            .ok_or(SpkContainerError::InvalidObjectSize {
                index,
                object_id,
                offset: size_offset,
                size: object_size,
            })?;

        if payload_end > file_size {
            return Err(SpkContainerError::ObjectExceedsFileBounds {
                index,
                object_id,
                offset: payload_offset,
                size: object_size,
                file_size,
            });
        }

        let aligned_end = align_up_4(payload_end);
        if aligned_end < payload_end {
            return Err(SpkContainerError::InvalidObjectSize {
                index,
                object_id,
                offset: size_offset,
                size: object_size,
            });
        }

        objects.push(SpkObjectEntry {
            index,
            object_id,
            size_offset,
            object_size,
            payload_offset,
            payload_end,
            aligned_end,
        });

        offset = aligned_end;
    }

    if offset < file_size {
        return Err(SpkContainerError::TrailingData {
            offset,
            remaining: file_size - offset,
        });
    }

    if offset > file_size {
        return Err(SpkContainerError::UnexpectedEndOfFile {
            offset,
            needed: offset - file_size,
        });
    }

    Ok(SpkContainer {
        object_count,
        objects,
    })
}

fn validate_object_count(count: u32, file_size: usize) -> Result<(), SpkContainerError> {
    if file_size < HEADER_SIZE {
        return Err(SpkContainerError::InvalidObjectCount {
            count,
            file_size,
        });
    }

    let max_count = (file_size - HEADER_SIZE) / 4;
    if count as usize > max_count {
        return Err(SpkContainerError::InvalidObjectCount {
            count,
            file_size,
        });
    }

    let id_table_end = HEADER_SIZE + count as usize * 4;
    if id_table_end > file_size {
        return Err(SpkContainerError::InvalidObjectCount {
            count,
            file_size,
        });
    }

    Ok(())
}

pub(crate) fn read_u32_le(data: &[u8], offset: usize) -> Result<u32, SpkContainerError> {
    let bytes = data
        .get(offset..offset + 4)
        .ok_or(SpkContainerError::UnexpectedEndOfFile {
            offset,
            needed: 4,
        })?;
    Ok(u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))
}

pub(crate) fn read_i32_le(data: &[u8], offset: usize) -> Result<i32, SpkContainerError> {
    Ok(read_u32_le(data, offset)? as i32)
}

pub(crate) fn read_f32_le(data: &[u8], offset: usize) -> Result<f32, SpkContainerError> {
    Ok(f32::from_bits(read_u32_le(data, offset)?))
}

fn align_up_4(offset: usize) -> usize {
    (offset + 3) & !3
}

#[cfg(test)]
mod tests {
    use super::*;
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

    fn parse_reference(name: &str) -> SpkContainer {
        let data = load_reference_spk(name);
        parse_spk_container(&data)
            .unwrap_or_else(|err| panic!("failed to parse reference SPK {name}: {err}"))
    }

    #[test]
    fn reference_0000462b_spk_parses_fully() {
        let container = parse_reference("0000462b.spk");
        let data = load_reference_spk("0000462b.spk");

        assert_eq!(container.object_count, 3);
        assert_eq!(container.objects.len(), 3);

        let ids: Vec<u32> = container.objects.iter().map(|entry| entry.object_id).collect();
        assert_eq!(ids, vec![0x0000_4617, 0x0000_4621, 0x0000_462B]);

        let sizes: Vec<u32> = container
            .objects
            .iter()
            .map(|entry| entry.object_size)
            .collect();
        assert_eq!(sizes, vec![24873, 196, 132]);

        assert_eq!(container.objects[0].payload_offset, 0x18);
        assert_eq!(container.objects[0].payload_end, 0x6141);
        assert_eq!(container.objects[0].aligned_end, 0x6144);

        assert_eq!(container.objects[1].payload_offset, 0x6148);
        assert_eq!(container.objects[1].payload_end, 0x620C);
        assert_eq!(container.objects[1].aligned_end, 0x620C);

        assert_eq!(container.objects[2].payload_offset, 0x6210);
        assert_eq!(container.objects[2].payload_end, 0x6294);
        assert_eq!(container.objects[2].aligned_end, 0x6294);

        assert_eq!(container.objects[2].aligned_end, data.len());
    }

    #[test]
    fn reference_0004ea64_spk_parses_fully() {
        let container = parse_reference("0004ea64.spk");
        let data = load_reference_spk("0004ea64.spk");

        assert_eq!(container.object_count, 13);
        assert_eq!(container.objects.len(), 13);

        let ids: Vec<u32> = container.objects.iter().map(|entry| entry.object_id).collect();
        assert_eq!(
            ids,
            vec![
                0x0004_EA64,
                0x0010_A773,
                0x0010_A77E,
                0x0010_A788,
                0x0010_A793,
                0x0010_A79E,
                0x0010_A7AA,
                0x0010_A7B5,
                0x0010_A7C0,
                0x0010_A7CB,
                0x0010_A7D6,
                0x0010_D5A4,
                0x0010_D5AC,
            ]
        );

        assert_eq!(container.objects[0].object_size, 156);
        assert_eq!(container.objects[11].object_size, 212);
        assert_eq!(container.objects[12].object_size, 132);
        assert_eq!(container.objects[12].aligned_end, 0xA0C);
        assert_eq!(container.objects[12].aligned_end, data.len());
    }

    #[test]
    fn reference_326931fb_spk_parses_fully() {
        let container = parse_reference("326931fb.spk");
        let data = load_reference_spk("326931fb.spk");

        assert_eq!(container.object_count, 3);
        assert_eq!(container.objects.len(), 3);

        let ids: Vec<u32> = container.objects.iter().map(|entry| entry.object_id).collect();
        assert_eq!(
            ids,
            vec![0x3269_31FB, 0x9449_DF18, 0x264F_7E99]
        );

        assert_eq!(container.objects[0].object_size, 132);
        assert_eq!(container.objects[1].object_size, 196);
        assert_eq!(container.objects[2].object_size, 136080);
        assert_eq!(container.objects[2].aligned_end, 0x214F8);
        assert_eq!(container.objects[2].aligned_end, data.len());
    }

    #[test]
    fn reference_51a918b9_spk_parses_fully() {
        let container = parse_reference("51a918b9.spk");
        let data = load_reference_spk("51a918b9.spk");

        assert_eq!(container.object_count, 13);
        assert_eq!(container.objects.len(), 13);

        let ids: Vec<u32> = container.objects.iter().map(|entry| entry.object_id).collect();
        assert_eq!(ids[0], 0x51A9_18B9);
        assert_eq!(ids[1..], parse_reference("0004ea64.spk").objects[1..]
            .iter()
            .map(|entry| entry.object_id)
            .collect::<Vec<_>>()[..]);

        assert_eq!(container.objects[12].aligned_end, 0xA0C);
        assert_eq!(container.objects[12].aligned_end, data.len());
    }

    #[test]
    fn rejects_invalid_magic() {
        let mut data = load_reference_spk("0000462b.spk");
        data[0] = 0x00;

        let error = parse_spk_container(&data).expect_err("expected invalid magic error");
        assert!(matches!(
            error,
            SpkContainerError::InvalidMagic {
                expected: SPK_MAGIC,
                actual: _
            }
        ));
    }

    #[test]
    fn rejects_truncated_header() {
        let data = [0x02, 0x4B, 0x50, 0x53];

        let error = parse_spk_container(&data).expect_err("expected truncated header error");
        assert!(matches!(
            error,
            SpkContainerError::UnexpectedEndOfFile { .. }
        ));
    }

    #[test]
    fn rejects_invalid_object_count_for_file_size() {
        let mut data = vec![0u8; 12];
        data[0..4].copy_from_slice(&SPK_MAGIC.to_le_bytes());
        data[4..8].copy_from_slice(&2u32.to_le_bytes());

        let error = parse_spk_container(&data).expect_err("expected invalid object count error");
        assert!(matches!(
            error,
            SpkContainerError::InvalidObjectCount { count: 2, .. }
        ));
    }

    #[test]
    fn rejects_object_size_exceeding_file_bounds() {
        let mut data = vec![0u8; 20];
        data[0..4].copy_from_slice(&SPK_MAGIC.to_le_bytes());
        data[4..8].copy_from_slice(&1u32.to_le_bytes());
        data[8..12].copy_from_slice(&0x1234_5678u32.to_le_bytes());
        data[12..16].copy_from_slice(&100u32.to_le_bytes());

        let error = parse_spk_container(&data).expect_err("expected bounds error");
        assert!(matches!(
            error,
            SpkContainerError::ObjectExceedsFileBounds {
                index: 0,
                object_id: 0x1234_5678,
                ..
            }
        ));
    }

    #[test]
    fn rejects_trailing_data_after_last_object() {
        let mut data = vec![0u8; 24];
        data[0..4].copy_from_slice(&SPK_MAGIC.to_le_bytes());
        data[4..8].copy_from_slice(&1u32.to_le_bytes());
        data[8..12].copy_from_slice(&0x0000_0001u32.to_le_bytes());
        data[12..16].copy_from_slice(&4u32.to_le_bytes());
        data[16..20].copy_from_slice(&[0xAA, 0xBB, 0xCC, 0xDD]);

        let error = parse_spk_container(&data).expect_err("expected trailing data error");
        assert!(matches!(
            error,
            SpkContainerError::TrailingData {
                offset: 0x14,
                remaining: 4,
            }
        ));
    }

    #[test]
    fn allows_zero_sized_object_with_alignment() {
        let mut data = vec![0u8; 16];
        data[0..4].copy_from_slice(&SPK_MAGIC.to_le_bytes());
        data[4..8].copy_from_slice(&1u32.to_le_bytes());
        data[8..12].copy_from_slice(&0x0000_00ABu32.to_le_bytes());
        data[12..16].copy_from_slice(&0u32.to_le_bytes());

        let container = parse_spk_container(&data).expect("zero-sized object should parse");
        assert_eq!(container.object_count, 1);
        assert_eq!(container.objects[0].object_size, 0);
        assert_eq!(container.objects[0].payload_offset, 0x10);
        assert_eq!(container.objects[0].payload_end, 0x10);
        assert_eq!(container.objects[0].aligned_end, 0x10);
    }

    #[test]
    fn rejects_truncated_id_table() {
        let mut data = vec![0u8; 10];
        data[0..4].copy_from_slice(&SPK_MAGIC.to_le_bytes());
        data[4..8].copy_from_slice(&1u32.to_le_bytes());

        let error = parse_spk_container(&data).expect_err("expected truncated id table error");
        assert!(matches!(
            error,
            SpkContainerError::InvalidObjectCount { count: 1, .. }
        ));
    }
}
