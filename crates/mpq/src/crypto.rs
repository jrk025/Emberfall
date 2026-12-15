//! MPQ name hashing and decryption (see `docs/mechanics/mpq.md`, sections 2–4).

/// The 1280-entry table used by both hashing and decryption. It is built at
/// compile time.
const CRYPT_TABLE: [u32; 0x500] = build_crypt_table();

/// Builds the encryption table from its fixed pseudo-random generator.
const fn build_crypt_table() -> [u32; 0x500] {
    let mut table = [0u32; 0x500];
    let mut seed: u32 = 0x0010_0001;

    // `for` loops aren't allowed in `const fn` yet, so we use `while`.
    let mut column = 0;
    while column < 0x100 {
        let mut row = 0;
        while row < 5 {
            seed = (seed * 125 + 3) % 0x2A_AAAB;
            let high = (seed & 0xFFFF) << 16;
            seed = (seed * 125 + 3) % 0x2A_AAAB;
            let low = seed & 0xFFFF;
            table[row * 0x100 + column] = high | low;
            row += 1;
        }
        column += 1;
    }
    table
}

/// The four different hashes that can be computed from a file name.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HashKind {
    /// Where to start looking in the hash table.
    TablePosition = 0,
    /// First check value stored in a hash table entry.
    CheckA = 1,
    /// Second check value stored in a hash table entry.
    CheckB = 2,
    /// The key used to decrypt the file's data.
    FileKey = 3,
}

/// Hashes a file name. Upper/lower case doesn't matter and `/` is treated
/// the same as `\`.
pub fn hash_name(name: &str, kind: HashKind) -> u32 {
    let row = (kind as usize) * 0x100;
    let mut seed1: u32 = 0x7FED_7FED;
    let mut seed2: u32 = 0xEEEE_EEEE;

    for byte in name.bytes() {
        let c = match byte.to_ascii_uppercase() {
            b'/' => b'\\',
            other => other,
        } as u32;
        seed1 = CRYPT_TABLE[row + c as usize] ^ seed1.wrapping_add(seed2);
        seed2 = c
            .wrapping_add(seed1)
            .wrapping_add(seed2)
            .wrapping_add(seed2 << 5)
            .wrapping_add(3);
    }
    seed1
}

/// Decrypts 32-bit words in place with the given key.
pub fn decrypt_words(words: &mut [u32], mut key: u32) {
    let mut seed: u32 = 0xEEEE_EEEE;
    for word in words {
        seed = seed.wrapping_add(CRYPT_TABLE[0x400 + (key & 0xFF) as usize]);
        let plain = *word ^ key.wrapping_add(seed);
        key = ((!key) << 21).wrapping_add(0x1111_1111) | (key >> 11);
        seed = plain
            .wrapping_add(seed)
            .wrapping_add(seed << 5)
            .wrapping_add(3);
        *word = plain;
    }
}

/// Decrypts bytes in place. The bytes are processed as little-endian 32-bit
/// words; 1–3 leftover bytes at the end are not encrypted and stay as they are.
pub fn decrypt_bytes(bytes: &mut [u8], key: u32) {
    on_words(bytes, |words| decrypt_words(words, key));
}

/// Changes all whole little-endian 32-bit words in `bytes`.
fn on_words(bytes: &mut [u8], change: impl FnOnce(&mut [u32])) {
    // `as_chunks_mut` splits into whole 4-byte arrays plus the leftover bytes.
    let (chunks, _leftover) = bytes.as_chunks_mut::<4>();
    let mut words: Vec<u32> = chunks.iter().map(|c| u32::from_le_bytes(*c)).collect();
    change(&mut words);
    for (chunk, word) in chunks.iter_mut().zip(words) {
        *chunk = word.to_le_bytes();
    }
}

/// Encrypts 32-bit words in place: [`decrypt_words`] undoes it.
pub fn encrypt_words(words: &mut [u32], mut key: u32) {
    let mut seed: u32 = 0xEEEE_EEEE;
    for word in words {
        seed = seed.wrapping_add(CRYPT_TABLE[0x400 + (key & 0xFF) as usize]);
        let plain = *word;
        *word = plain ^ key.wrapping_add(seed);
        key = ((!key) << 21).wrapping_add(0x1111_1111) | (key >> 11);
        seed = plain
            .wrapping_add(seed)
            .wrapping_add(seed << 5)
            .wrapping_add(3);
    }
}

/// Encrypts bytes in place, as [`decrypt_bytes`] decrypts them.
pub fn encrypt_bytes(bytes: &mut [u8], key: u32) {
    on_words(bytes, |words| encrypt_words(words, key));
}

/// The encryption key of a file, computed from its name.
///
/// Only the part after the last `\` (or `/`) counts. With the "fix key" flag
/// the key is also mixed with the file's position and size in the archive.
pub fn file_key(name: &str, fix_key: Option<(u32, u32)>) -> u32 {
    let base_name = name.rsplit(['\\', '/']).next().unwrap_or(name);
    let key = hash_name(base_name, HashKind::FileKey);
    match fix_key {
        Some((position, size)) => key.wrapping_add(position) ^ size,
        None => key,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn crypt_table_known_values() {
        // The first entries of the table, as listed in public MPQ docs.
        assert_eq!(CRYPT_TABLE[0], 0x55C6_36E2);
        assert_eq!(CRYPT_TABLE[1], 0x02BE_0170);
    }

    #[test]
    fn table_keys_match_public_documentation() {
        // The keys for the hash and block tables are well-known constants.
        assert_eq!(hash_name("(hash table)", HashKind::FileKey), 0xC3AF_3770);
        assert_eq!(hash_name("(block table)", HashKind::FileKey), 0xEC83_B3A3);
    }

    #[test]
    fn hashing_ignores_case_and_slash_direction() {
        let a = hash_name("levels\\towndata\\town.cel", HashKind::CheckA);
        let b = hash_name("LEVELS/TownData/Town.CEL", HashKind::CheckA);
        assert_eq!(a, b);
    }

    #[test]
    fn file_key_uses_only_the_base_name() {
        assert_eq!(
            file_key("levels\\towndata\\town.cel", None),
            file_key("town.cel", None)
        );
    }

    #[test]
    fn decrypt_leaves_trailing_bytes_alone() {
        let mut data = [1, 2, 3, 4, 5, 6];
        decrypt_bytes(&mut data, 0x1234_5678);
        assert_eq!(&data[4..], &[5, 6]);
    }
}
