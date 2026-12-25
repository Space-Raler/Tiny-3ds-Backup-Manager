// SPDX-FileCopyrightText: 2026 Manuel Quarneti <mq1@ik.me>
// SPDX-License-Identifier: GPL-3.0-only

use anyhow::bail;
use size::Size;
use std::path::Path;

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
