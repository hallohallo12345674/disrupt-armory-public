const CRC32_POLY: u32 = 0xEDB8_8320;
const WD1_FNV64_OFFSET: u64 = 0xCBF2_9CE4_8422_2325;
const WD1_FNV64_PRIME: u64 = 0x0000_0100_0000_01B3;

pub fn fnv1a32(input: &str) -> u32 {
    let mut hash = 0x811c9dc5u32;
    for byte in input.as_bytes() {
        hash ^= u32::from(*byte);
        hash = hash.wrapping_mul(0x0100_0193);
    }
    hash
}

pub fn fnv1a32_hex(input: &str) -> String {
    format!("{:08X}", fnv1a32(input))
}

pub fn hash_crc32_little_endian(input: &str) -> String {
    format!("{:08X}", crc32(input.as_bytes()))
}

pub fn hash_crc32_big_endian(input: &str) -> String {
    reverse_hex_bytes(&hash_crc32_little_endian(input))
}

pub fn hash_fnv32_wd1_little_endian(input: &str) -> String {
    format!("{:08X}", fnv32_wd1(input))
}

pub fn hash_fnv32_wd1_big_endian(input: &str) -> String {
    reverse_hex_bytes(&hash_fnv32_wd1_little_endian(input))
}

pub fn hash_xml_bin_hex(input: &str) -> String {
    hash_crc32_big_endian(input)
}

pub fn crc32_bytes(bytes: &[u8]) -> u32 {
    crc32(bytes)
}

pub fn normalize_spk_id(raw: &str) -> Option<String> {
    let trimmed = raw.trim().trim_end_matches(".spk");
    if trimmed.len() != 8 || !trimmed.chars().all(|ch| ch.is_ascii_hexdigit()) {
        return None;
    }
    Some(trimmed.to_ascii_uppercase())
}

pub fn soundbinary_spk_path(spk_id: &str) -> String {
    format!("soundbinary\\{}.spk", spk_id.to_ascii_lowercase())
}

pub fn hash_soundbinary_spk_path(spk_id: &str) -> Result<String, String> {
    let normalized =
        normalize_spk_id(spk_id).ok_or_else(|| format!("invalid SPK id: {spk_id}"))?;
    Ok(hash_fnv32_wd1_little_endian(&soundbinary_spk_path(&normalized)))
}

fn crc32(bytes: &[u8]) -> u32 {
    let mut crc = 0xFFFF_FFFFu32;
    for byte in bytes {
        crc ^= u32::from(*byte);
        for _ in 0..8 {
            if crc & 1 == 1 {
                crc = (crc >> 1) ^ CRC32_POLY;
            } else {
                crc >>= 1;
            }
        }
    }
    !crc
}

fn fnv32_wd1(input: &str) -> u32 {
    let mut hash = WD1_FNV64_OFFSET;
    for unit in input.to_lowercase().encode_utf16() {
        hash = hash.wrapping_mul(WD1_FNV64_PRIME);
        hash ^= u64::from(unit);
    }
    hash as u32
}

fn reverse_hex_bytes(hex: &str) -> String {
    let mut reversed = String::with_capacity(hex.len());
    for index in (0..hex.len()).step_by(2).rev() {
        reversed.push_str(&hex[index..index + 2]);
    }
    reversed
}

#[cfg(test)]
mod tests {
    use super::{
        fnv1a32_hex, hash_crc32_big_endian, hash_crc32_little_endian, hash_fnv32_wd1_big_endian,
        hash_fnv32_wd1_little_endian, hash_xml_bin_hex,
    };

    #[test]
    fn computes_known_fnv1a32_values() {
        assert_eq!(fnv1a32_hex(""), "811C9DC5");
        assert_eq!(fnv1a32_hex("hello"), "4F9F2CAB");
    }

    #[test]
    fn computes_watch_dogs_1_hash_vectors() {
        let cases = [
            (
                "Weapon.Pistols.1911",
                "1E3BF247",
                "47F23B1E",
                "1BE76A5B",
                "5B6AE71B",
            ),
            (
                "Weapon.Pistols.PX4",
                "130BA1ED",
                "EDA10B13",
                "AC3C5F3C",
                "3C5F3CAC",
            ),
            (
                "Weapon Categories.One-Handed",
                "E28A7032",
                "32708AE2",
                "A23A1FFB",
                "FB1F3AA2",
            ),
            (
                "ItemDescriptorWeapon",
                "98A1B1B7",
                "B7B1A198",
                "8A1396FA",
                "FA96138A",
            ),
        ];

        for (input, fnv_le, fnv_be, crc_le, crc_be) in cases {
            assert_eq!(hash_fnv32_wd1_little_endian(input), fnv_le);
            assert_eq!(hash_fnv32_wd1_big_endian(input), fnv_be);
            assert_eq!(hash_crc32_little_endian(input), crc_le);
            assert_eq!(hash_crc32_big_endian(input), crc_be);
            assert_eq!(hash_xml_bin_hex(input), crc_be);
        }
    }

    #[test]
    fn returns_uppercase_eight_character_hashes() {
        let input = " Weapon.Pistols.PX4 ";
        let values = [
            hash_fnv32_wd1_little_endian(input),
            hash_fnv32_wd1_big_endian(input),
            hash_crc32_little_endian(input),
            hash_crc32_big_endian(input),
            hash_xml_bin_hex(input),
        ];

        for value in values {
            assert_eq!(value.len(), 8);
            assert!(value.chars().all(|ch| ch.is_ascii_hexdigit()));
            assert_eq!(value, value.to_ascii_uppercase());
        }
    }

    #[test]
    fn hash_soundbinary_spk_path_matches_p9mm_fire_sound() {
        use super::hash_soundbinary_spk_path;
        let hash = hash_soundbinary_spk_path("0004EA64").expect("hash");
        assert_eq!(hash, "AE429E85");
    }

    #[test]
    fn hash_soundbinary_spk_path_vectors() {
        use super::hash_soundbinary_spk_path;
        assert_eq!(hash_soundbinary_spk_path("003A9714").expect("hash"), "CA825D3E");
        assert_eq!(hash_soundbinary_spk_path("000006C8").expect("hash"), "3D9893A6");
        assert_eq!(hash_soundbinary_spk_path("12345678").expect("hash"), "D36ADF75");
        assert_eq!(hash_soundbinary_spk_path("00123456").expect("hash"), "178DA180");
        assert_eq!(hash_soundbinary_spk_path("DDCCBBAA").expect("hash"), "0AD708ED");
    }

    #[test]
    fn hashes_graphics_model_path_for_file_model_link() {
        let path = r"graphics\weapons\pistol\pistol_G19\pistolpart.xbg";
        assert_eq!(hash_fnv32_wd1_big_endian(path), "90267F60");
    }

    #[test]
    fn crc_keeps_input_exact_and_wd1_fnv_lowercases() {
        assert_ne!(
            hash_crc32_little_endian("Weapon.Pistols.PX4"),
            hash_crc32_little_endian("weapon.pistols.px4")
        );
        assert_ne!(
            hash_crc32_little_endian("Weapon.Pistols.PX4"),
            hash_crc32_little_endian(" Weapon.Pistols.PX4 ")
        );
        assert_eq!(
            hash_fnv32_wd1_little_endian("Weapon.Pistols.PX4"),
            hash_fnv32_wd1_little_endian("weapon.pistols.px4")
        );
        assert_ne!(
            hash_fnv32_wd1_little_endian("Weapon.Pistols.PX4"),
            hash_fnv32_wd1_little_endian(" Weapon.Pistols.PX4 ")
        );
    }
}
