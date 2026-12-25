// SPDX-FileCopyrightText: 2026 Manuel Quarneti <mq1@ik.me>
// SPDX-License-Identifier: GPL-3.0-only

use crate::{state::AppState, ui::pages::Page};
use backup_core::drive_info::DriveInfoState;
use std::fmt::Write;

pub fn title(state: &AppState) -> String {
    let mut s = String::with_capacity(128);

    s.push_str("Tiny3DSBackupManager  ›  ");

    let Some(mount_point) = state.config.mount_point() else {
        s.push_str("No drive selected");
        return s;
    };

    let label = mount_point.file_name().unwrap_or(mount_point.as_os_str());
    write!(&mut s, "{}", label.display()).unwrap();

    if let DriveInfoState::Loaded(info) = &state.drive {
        write!(&mut s, "  ({}/{})", info.used_size, info.total_size).unwrap();
    }

    s.push_str("  ›  ");
    s.push_str(state.current_page.as_str());

    if state.current_page == Page::Games {
        write!(&mut s, "  (x{})", state.games3ds.len()).unwrap();
    }

    s
}
