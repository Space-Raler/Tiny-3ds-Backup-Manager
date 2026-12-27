// SPDX-FileCopyrightText: 2026 Manuel Quarneti <mq1@ik.me>
// SPDX-License-Identifier: GPL-3.0-only

use crate::tools;
use anyhow::bail;
use size::Size;
use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
};

#[derive(Debug, Clone, Copy)]
pub struct DriveInfo {
    pub used_size: Size,
    pub total_size: Size,
}

#[derive(Debug, Clone)]
pub enum DriveInfoState {
    Loading,
    Loaded(DriveInfo),
    Errored(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DetectedSd {
    pub mount_point: PathBuf,
    pub identity: String,
}

fn is_hex_id(value: &str, length: usize) -> bool {
    value.len() == length && value.bytes().all(|byte| byte.is_ascii_hexdigit())
}

/// Looks at the active folder and the stored title banks, so switching banks
/// doesn't make the card look like another one
fn console_marker(root: &Path) -> Option<String> {
    let banks = (0..crate::banks::MAX_BANKS).map(|n| root.join(format!("3DSBank/Slot{n}")));
    let mut pairs = Vec::new();
    for folder in std::iter::once(root.join("Nintendo 3DS")).chain(banks) {
        console_pairs(&folder, &mut pairs);
    }
    pairs.sort_unstable();
    pairs.dedup();
    (!pairs.is_empty()).then(|| pairs.join(","))
}

fn console_pairs(nintendo: &Path, pairs: &mut Vec<String>) {
    for id0 in fs::read_dir(nintendo).into_iter().flatten().flatten() {
        if !id0.file_type().is_ok_and(|kind| kind.is_dir()) {
            continue;
        }
        let id0_name = id0.file_name().to_string_lossy().into_owned();
        if !is_hex_id(&id0_name, 32) {
            continue;
        }
        for id1 in fs::read_dir(id0.path()).into_iter().flatten().flatten() {
            if !id1.file_type().is_ok_and(|kind| kind.is_dir()) {
                continue;
            }
            let id1_name = id1.file_name().to_string_lossy().into_owned();
            if is_hex_id(&id1_name, 32) {
                pairs.push(format!(
                    "{}/{}",
                    id0_name.to_ascii_lowercase(),
                    id1_name.to_ascii_lowercase()
                ));
            }
        }
    }
}

#[cfg(target_os = "linux")]
fn volume_uuid(path: &Path) -> Option<String> {
    let output = tools::command("findmnt")
        .args(["--noheadings", "--output", "UUID", "--target"])
        .arg(path)
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    let uuid = String::from_utf8_lossy(&output.stdout)
        .trim()
        .to_ascii_lowercase();
    (!uuid.is_empty() && uuid != "-").then_some(uuid)
}

#[cfg(target_os = "macos")]
fn volume_uuid(path: &Path) -> Option<String> {
    let output = tools::command("/usr/sbin/diskutil")
        .arg("info")
        .arg(path)
        .output()
        .ok()?;
    parse_diskutil(&String::from_utf8_lossy(&output.stdout))
}

#[cfg(windows)]
fn volume_uuid(path: &Path) -> Option<String> {
    // "E:" out of "E:\"
    let drive = path.to_str()?.get(..2).filter(|d| d.ends_with(':'))?;
    let output = tools::command("cmd")
        .args(["/c", "vol", drive])
        .output()
        .ok()?;
    parse_vol(&String::from_utf8_lossy(&output.stdout))
}

#[cfg(not(any(target_os = "linux", target_os = "macos", windows)))]
fn volume_uuid(_path: &Path) -> Option<String> {
    None
}

#[cfg(any(target_os = "macos", test))]
fn parse_diskutil(text: &str) -> Option<String> {
    text.lines()
        .find_map(|line| line.trim().strip_prefix("Volume UUID:"))
        .map(|uuid| uuid.trim().to_ascii_lowercase())
        .filter(|uuid| !uuid.is_empty())
}

/// The serial number looks the same in every Windows language: `1A2B-3C4D`
#[cfg(any(windows, test))]
fn parse_vol(text: &str) -> Option<String> {
    text.split_whitespace()
        .rfind(|word| {
            word.len() == 9
                && word.char_indices().all(|(i, c)| match i {
                    4 => c == '-',
                    _ => c.is_ascii_hexdigit(),
                })
        })
        .map(str::to_ascii_lowercase)
}

/// Like `fs::canonicalize`, without the `\\?\` prefix Windows adds, which
/// `cmd` and Python scripts don't understand
fn canonical_path(path: &Path) -> PathBuf {
    let canonical = fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    if cfg!(windows)
        && let Some(rest) = canonical.to_str().and_then(|s| s.strip_prefix(r"\\?\"))
        && rest.get(1..3) == Some(":\\")
    {
        return rest.into();
    }
    canonical
}

/// A remembered fingerprint uses a filesystem UUID when the OS exposes one,
/// plus the 3DS ID0/ID1 folders. Volume labels are deliberately not used.
pub fn sd_identity(path: &Path) -> Option<String> {
    let marker = console_marker(path)?;
    let canonical = canonical_path(path);
    let volume = volume_uuid(&canonical)
        .map(|uuid| format!("uuid:{uuid}"))
        .unwrap_or_else(|| format!("mount:{}", canonical.display()));
    Some(format!("{volume}|3ds:{marker}"))
}

fn scan_mount_root(root: &Path, depth: u8, found: &mut BTreeMap<String, PathBuf>) {
    if let Some(identity) = sd_identity(root) {
        let canonical = canonical_path(root);
        found.entry(identity).or_insert(canonical);
        return;
    }
    if depth == 0 {
        return;
    }
    let Ok(entries) = fs::read_dir(root) else {
        return;
    };
    for entry in entries.flatten() {
        if entry.file_type().is_ok_and(|kind| kind.is_dir()) {
            scan_mount_root(&entry.path(), depth - 1, found);
        }
    }
}

fn mount_search_roots() -> Vec<PathBuf> {
    #[cfg(target_os = "linux")]
    {
        let mut roots = vec![PathBuf::from("/media"), PathBuf::from("/run/media")];
        if let Some(user) = std::env::var_os("USER") {
            roots.push(PathBuf::from("/media").join(&user));
            roots.push(PathBuf::from("/run/media").join(user));
        }
        roots.push(PathBuf::from("/mnt"));
        roots
    }
    #[cfg(target_os = "macos")]
    {
        vec![PathBuf::from("/Volumes")]
    }
    #[cfg(target_os = "windows")]
    {
        ('C'..='Z')
            .map(|letter| PathBuf::from(format!("{letter}:\\")))
            .collect()
    }
    #[cfg(not(any(target_os = "linux", target_os = "macos", target_os = "windows")))]
    {
        vec![PathBuf::from("/media"), PathBuf::from("/mnt")]
    }
}

/// Finds mounted volumes that look like used 3DS SD cards.
pub fn detect_3ds_sds() -> Vec<DetectedSd> {
    let mut found = BTreeMap::new();
    for root in mount_search_roots() {
        let depth = if root.ends_with("media") || root.ends_with("run/media") {
            2
        } else {
            1
        };
        scan_mount_root(&root, depth, &mut found);
    }
    found
        .into_iter()
        .map(|(identity, mount_point)| DetectedSd {
            mount_point,
            identity,
        })
        .collect()
}

impl DriveInfoState {
    pub fn load(path: &Path) -> Self {
        let res = (|| {
            if !path.is_dir() {
                bail!("{} is not a directory", path.display());
            }

            let stat = fs4::statvfs(path)?;

            let total_size = stat.total_space();
            let used_size = total_size.saturating_sub(stat.available_space());

            Ok(DriveInfo {
                used_size: Size::from_bytes(used_size),
                total_size: Size::from_bytes(total_size),
            })
        })();

        match res {
            Ok(info) => DriveInfoState::Loaded(info),
            Err(err) => DriveInfoState::Errored(err.to_string()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_volume_ids() {
        assert_eq!(
            parse_vol(" Volume in drive E is 3DS\r\n Volume Serial Number is 1A2B-3C4D\r\n"),
            Some("1a2b-3c4d".into())
        );
        assert_eq!(parse_vol("The device is not ready."), None);
        assert_eq!(
            parse_diskutil("   Volume Name: 3DS\n   Volume UUID:   ABCD-EF\n"),
            Some("abcd-ef".into())
        );
    }
}
