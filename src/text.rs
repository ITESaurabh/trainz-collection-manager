//! Trainz files hold text as plain bytes, without saying which alphabet it is.

/// What the bytes 0x80 to 0x9F mean on western Windows. All other bytes have
/// the same number in Unicode.
const WINDOWS_1252: [char; 32] = [
    '€', '\u{81}', '‚', 'ƒ', '„', '…', '†', '‡', 'ˆ', '‰', 'Š', '‹', 'Œ', '\u{8D}', 'Ž', '\u{8F}',
    '\u{90}', '‘', '’', '“', '”', '•', '–', '—', '˜', '™', 'š', '›', 'œ', '\u{9D}', 'ž', 'Ÿ',
];

/// For file names. The game reads them this way even when the author wrote
/// UTF-8, so a file on disk has to be named like this to be found.
pub fn from_windows(bytes: &[u8]) -> String {
    bytes
        .iter()
        .map(|&byte| match byte {
            0x80..=0x9F => WINDOWS_1252[byte as usize - 0x80],
            _ => byte as char,
        })
        .collect()
}

/// For names and descriptions that people read. Most are UTF-8, older ones
/// are not.
pub fn for_display(bytes: &[u8]) -> String {
    match std::str::from_utf8(bytes) {
        Ok(text) => text.to_string(),
        Err(_) => from_windows(bytes),
    }
}
