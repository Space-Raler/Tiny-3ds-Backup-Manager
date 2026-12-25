// SPDX-License-Identifier: GPL-3.0-only

use std::path::Path;

/// boot9strap itself lives in the console, so an SD card can only show traces of CFW
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CfwStatus {
    /// Files that only a console running CFW writes
    Installed,
    /// CFW files were copied, but nothing shows a console has run them
    Prepared,
    NotFound,
}

#[derive(Debug, Clone)]
pub struct SdReport {
    pub status: CfwStatus,
    pub found: Vec<&'static str>,
    /// The "Nintendo 3DS" folder a console creates on its SD card
    pub looks_like_3ds_card: bool,
}

const WRITTEN_BY_CONSOLE: &[&str] = &[
    "luma/config.ini",
    "luma/config.bin",
    "gm9/backups/essential.exefs",
];

const COPIED_BY_USER: &[&str] = &[
    "boot.firm",
    "boot.3dsx",
    "boot9strap/boot9strap.firm",
    "luma/payloads/GodMode9.firm",
];

pub fn detect(sd: &Path) -> SdReport {
    let present = |list: &[&'static str]| {
        list.iter()
            .copied()
            .filter(|f| sd.join(f).is_file())
            .collect::<Vec<_>>()
    };
    let ran = present(WRITTEN_BY_CONSOLE);
    let copied = present(COPIED_BY_USER);

    let status = if !ran.is_empty() {
        CfwStatus::Installed
    } else if !copied.is_empty() {
        CfwStatus::Prepared
    } else {
        CfwStatus::NotFound
    };

    SdReport {
        status,
        found: ran.into_iter().chain(copied).collect(),
        looks_like_3ds_card: sd.join("Nintendo 3DS").is_dir(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn tells_copied_files_from_an_installed_console() {
        let sd = tempfile::tempdir().unwrap();
        assert_eq!(detect(sd.path()).status, CfwStatus::NotFound);

        fs::write(sd.path().join("boot.firm"), "x").unwrap();
        assert_eq!(detect(sd.path()).status, CfwStatus::Prepared);

        fs::create_dir(sd.path().join("luma")).unwrap();
        fs::write(sd.path().join("luma/config.ini"), "x").unwrap();
        assert_eq!(detect(sd.path()).status, CfwStatus::Installed);
    }
}
