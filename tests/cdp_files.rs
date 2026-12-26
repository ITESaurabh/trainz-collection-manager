//! `sample.cdp` was made for these tests and contains no one's work. It has two
//! addons, and one file for each way of compressing. A second unpacker, written
//! in another language, reads it the same way.

use std::fs;
use std::path::Path;

use tcm::addon::Addon;
use tcm::error::Error;
use tcm::read::cdp;
use tcm::unpack::unpack;

const SAMPLE: &[u8] = include_bytes!("sample.cdp");

/// The contents of the files in the sample: a mix of random bytes, letters
/// and repeats, always the same.
fn sample_data(size: usize) -> Vec<u8> {
    let mut data = Vec::new();
    let mut random: u32 = 2004;
    while data.len() < size {
        random = random.wrapping_mul(1103515245).wrapping_add(12345);
        let number = random >> 16 & 0x7FFF;
        data.push(match number % 7 {
            0 => (number % 251) as u8,
            _ => b'a' + (number % 5) as u8,
        });
        if number % 97 == 0 && data.len() > 301 {
            for _ in 0..40 {
                data.push(data[data.len() - 200]);
            }
        }
    }
    data.truncate(size);
    data
}

/// Reads all files of all addons, and returns the first error.
fn read_completely(bytes: &[u8]) -> Result<(), Error> {
    for addon in cdp::read(bytes)? {
        for file in &addon.files {
            file.read()?;
        }
    }
    Ok(())
}

#[test]
fn every_kind_of_compression_is_unpacked() {
    let folder = Path::new(env!("CARGO_TARGET_TMPDIR")).join("every_kind");
    let _ = fs::remove_dir_all(&folder);
    let addons: Vec<Addon> = cdp::read(SAMPLE).unwrap();
    for addon in &addons {
        unpack(addon, &folder).unwrap();
    }

    let first = folder.join("kuid2 1 2 3");
    for name in [
        "plain.bin",
        "fast/0.bin",
        "fast/1.bin",
        "fast/2.bin",
        "small/0.bin",
        "small/1.bin",
    ] {
        assert!(
            fs::read(first.join(name)).unwrap() == sample_data(5000),
            "{name}"
        );
    }
    assert!(fs::read(first.join("small/2 ö.bin")).unwrap() == sample_data(70_000));
    assert_eq!(fs::read(first.join("empty.txt")).unwrap(), b"");
    assert_eq!(
        fs::read_to_string(first.join("config.txt")).unwrap(),
        "kuid <kuid2:1:2:3>\r\n\
        kind \"scenery\"\r\n\
        name \"Möde 'up'\"\r\n\
        position 0.1,-2.5,0\r\n\
        count 1,-2\r\n\
        nothing \r\n\
        mesh-table\r\n{\r\n  default\r\n  {\r\n    mesh \"a.im\"\r\n  }\r\n}\r\n"
    );
    assert!(folder.join("kuid -1 5/config.txt").exists());

    let again = unpack(&addons[0], &folder);
    assert!(matches!(again, Err(Error::AlreadyThere(_))));
}

#[test]
fn repeated_addons_are_read_once() {
    let body = &SAMPLE[16..];
    let mut file = SAMPLE[..12].to_vec();
    file.extend((body.len() as u32 * 2).to_le_bytes());
    file.extend(body);
    file.extend(body);
    assert_eq!(cdp::read(&file).unwrap().len(), 2);
}

#[test]
fn cut_off_files_are_reported() {
    for length in 0..SAMPLE.len() {
        match read_completely(&SAMPLE[..length]) {
            Err(Error::NotACdp) => assert!(length < 16),
            Err(Error::CutOff { expected, found }) => {
                assert_eq!((expected, found), (SAMPLE.len(), length));
            }
            _ => panic!("cut off at {length}, but not noticed"),
        }
    }
}

/// Not every change can be noticed, because the format has no checksums. What
/// matters is that none of them crashes the app.
#[test]
fn damaged_files_do_not_crash() {
    for position in (0..SAMPLE.len()).step_by(31) {
        let mut damaged = SAMPLE.to_vec();
        damaged[position] ^= 0xFF;
        let _ = read_completely(&damaged);
    }
}

#[test]
fn nesting_without_end_is_refused() {
    let mut tag = Vec::new();
    for _ in 0..10_000 {
        let mut outer = (tag.len() as u32 + 4).to_le_bytes().to_vec();
        outer.extend([2, b'a', 0, 0]);
        outer.extend(&tag);
        tag = outer;
    }
    let mut file = b"ACS$\x01\0\0\0\0\0\0\0".to_vec();
    file.extend((tag.len() as u32).to_le_bytes());
    file.extend(&tag);
    assert!(matches!(cdp::read(&file), Err(Error::Damaged(_))));
}
