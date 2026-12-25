// SPDX-FileCopyrightText: 2026 Manuel Quarneti <mq1@ik.me>
// SPDX-License-Identifier: GPL-3.0-only

use std::path::PathBuf;
use backup_core::cfw::Model;
use backup_core::config::contents::ThemePreference;

#[derive(Debug, Clone)]
pub enum ConfigMessage {
    SetMountPoint(PathBuf),
    SetThemePreference(ThemePreference),
    SetConvertTo3ds(bool),
    SetConsoleModel(Model),
    SetConsoleVersion(String),
    Write,
    Written(Result<(), String>),
}
