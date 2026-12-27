// SPDX-License-Identifier: GPL-3.0-only

//! Game icons, decoded to RGBA from SMDH (3DS) and NDS banners

use std::{
    fs::{self, File},
    io::{Read, Seek, SeekFrom},
    path::Path,
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Icon {
    pub size: u32,
    pub rgba: Vec<u8>,
}

pub const SMDH_LEN: usize = 0x36C0;

/// Smooth rounded corners, done in the picture so every renderer shows them
pub fn rounded(icon: &Icon) -> Vec<u8> {
    let (size, radius) = (icon.size as usize, icon.size as f32 / 5.0);
    let mut rgba = icon.rgba.clone();
    for (i, pixel) in rgba.as_chunks_mut::<4>().0.iter_mut().enumerate() {
        // distance past the center of the nearest corner circle
        let past = |at: usize| {
            let at = at as f32 + 0.5;
            (radius - at).max(at - (size as f32 - radius)).max(0.0)
        };
        let outside = past(i % size).hypot(past(i / size)) - radius;
        pixel[3] = (f32::from(pixel[3]) * (0.5 - outside).clamp(0.0, 1.0)) as u8;
    }
    rgba
}

/// The 48x48 RGB565 icon, stored as 8x8 tiles in Z order
pub fn from_smdh(smdh: &[u8]) -> Option<Icon> {
    if smdh.len() < SMDH_LEN || &smdh[..4] != b"SMDH" {
        return None;
    }
    let mut rgba = vec![0; 48 * 48 * 4];
    for (i, pixel) in smdh[0x24C0..SMDH_LEN].as_chunks::<2>().0.iter().enumerate() {
        let (tile, inside) = (i / 64, i % 64);
        let x = (inside & 1) | ((inside >> 1) & 2) | ((inside >> 2) & 4);
        let y = ((inside >> 1) & 1) | ((inside >> 2) & 2) | ((inside >> 3) & 4);
        let at = ((tile / 6 * 8 + y) * 48 + tile % 6 * 8 + x) * 4;
        let color = u16::from_le_bytes([pixel[0], pixel[1]]);
        let wide = |value: u16, max: u16| (value * 255 / max) as u8;
        rgba[at..at + 4].copy_from_slice(&[
            wide(color >> 11, 31),
            wide((color >> 5) & 63, 63),
            wide(color & 31, 31),
            255,
        ]);
    }
    Some(Icon { size: 48, rgba })
}

fn bytes(file: &mut File, offset: u64, len: usize) -> Option<Vec<u8>> {
    let mut buf = vec![0; len];
    file.seek(SeekFrom::Start(offset)).ok()?;
    file.read_exact(&mut buf).ok()?;
    Some(buf)
}

fn word(data: &[u8], at: usize) -> u64 {
    u64::from(u32::from_le_bytes([
        data[at],
        data[at + 1],
        data[at + 2],
        data[at + 3],
    ]))
}

/// The 32x32 16-color icon of a DS game, color 0 is transparent
pub fn from_nds(path: &Path) -> Option<Icon> {
    let mut file = File::open(path).ok()?;
    let banner = word(&bytes(&mut file, 0x68, 4)?, 0);
    if banner == 0 {
        return None;
    }
    let data = bytes(&mut file, banner + 0x20, 0x220)?;
    let mut rgba = vec![0; 32 * 32 * 4];
    for i in 0..32 * 32 {
        let index = usize::from((data[i / 2] >> (4 * (i % 2))) & 15);
        if index == 0 {
            continue;
        }
        let (tile, inside) = (i / 64, i % 64);
        let at = ((tile / 4 * 8 + inside / 8) * 32 + tile % 4 * 8 + inside % 8) * 4;
        let color = u16::from_le_bytes([data[0x200 + index * 2], data[0x201 + index * 2]]);
        let wide = |value: u16| ((value & 31) * 255 / 31) as u8;
        rgba[at..at + 4].copy_from_slice(&[wide(color), wide(color >> 5), wide(color >> 10), 255]);
    }
    Some(Icon { size: 32, rgba })
}

/// From a cartridge image. Only works on decrypted dumps.
pub fn from_cartridge(path: &Path) -> Option<Icon> {
    let mut file = File::open(path).ok()?;
    let ncsd = bytes(&mut file, 0x100, 0x24)?;
    if &ncsd[..4] != b"NCSD" {
        return None;
    }
    let ncch = word(&ncsd, 0x20) * 0x200;
    let header = bytes(&mut file, ncch, 0x200)?;
    // flag 4 of the last flags byte: not encrypted
    if &header[0x100..0x104] != b"NCCH" || header[0x18F] & 4 == 0 {
        return None;
    }
    let exefs = ncch + word(&header, 0x1A0) * 0x200;
    let files = bytes(&mut file, exefs, 0xA0)?;
    let entry = files
        .as_chunks::<16>().0.iter()
        .find(|e| &e[..8] == b"icon\0\0\0\0")?;
    from_smdh(&bytes(&mut file, exefs + 0x200 + word(entry, 8), SMDH_LEN)?)
}

fn cache(data_dir: &Path, id: &str) -> std::path::PathBuf {
    data_dir.join("icons").join(format!("{id}.rgba"))
}

/// Keeps a title's icon, so it shows without reading it again
pub fn save(data_dir: &Path, id: &str, icon: &Icon) {
    if icon.size == 48 && id.bytes().all(|b| b.is_ascii_hexdigit()) {
        let _ = fs::create_dir_all(data_dir.join("icons"));
        let _ = fs::write(cache(data_dir, id), &icon.rgba);
    }
}

pub fn load(data_dir: &Path, id: &str) -> Option<Icon> {
    let rgba = fs::read(cache(data_dir, id)).ok()?;
    (rgba.len() == 48 * 48 * 4).then_some(Icon { size: 48, rgba })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn smdh() -> Vec<u8> {
        let mut data = vec![0; SMDH_LEN];
        data[..4].copy_from_slice(b"SMDH");
        // second stored pixel is at (1, 0), third at (0, 1)
        data[0x24C2..0x24C4].copy_from_slice(&0xF800u16.to_le_bytes());
        data[0x24C4..0x24C6].copy_from_slice(&0x001Fu16.to_le_bytes());
        data
    }

    #[test]
    fn untiles_the_3ds_icon_and_caches_it() {
        let icon = from_smdh(&smdh()).unwrap();
        assert_eq!(icon.rgba[4..8], [255, 0, 0, 255]);
        assert_eq!(icon.rgba[48 * 4..48 * 4 + 4], [0, 0, 255, 255]);
        let data = tempfile::tempdir().unwrap();
        save(data.path(), "00040000ABCD", &icon);
        assert_eq!(load(data.path(), "00040000ABCD"), Some(icon));
        assert!(from_smdh(&[0; 8]).is_none());

        let round = rounded(&load(data.path(), "00040000ABCD").unwrap());
        assert_eq!((round[3], round[(24 * 48 + 24) * 4 + 3]), (0, 255));
    }

    #[test]
    fn reads_the_ds_banner() {
        let mut rom = vec![0; 0x1000];
        rom[0x68..0x6C].copy_from_slice(&0x200u32.to_le_bytes());
        rom[0x220] = 0x10; // pixel 1 uses color 1
        rom[0x422..0x424].copy_from_slice(&0x001Fu16.to_le_bytes());
        let file = tempfile::NamedTempFile::new().unwrap();
        fs::write(file.path(), rom).unwrap();
        let icon = from_nds(file.path()).unwrap();
        assert_eq!(icon.rgba[..8], [0, 0, 0, 0, 255, 0, 0, 255]);
    }
}
