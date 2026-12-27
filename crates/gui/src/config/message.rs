// SPDX-FileCopyrightText: 2026 Manuel Quarneti <mq1@ik.me>
// SPDX-License-Identifier: GPL-3.0-only

use backup_core::cfw::Model;
use backup_core::config::contents::{ConversionFormat, ThemePreference};
use std::path::PathBuf;

#[derive(Debug, Clone)]
pub enum ConfigMessage {
    SetMountPoint(PathBuf, Option<String>),
    ClearMountPoint,
    SetAutoDetectSd(bool),
    SetThemePreference(ThemePreference),
    SetConversionFormat(ConversionFormat),
    SetAutoConvert(bool),
    SetHomebrewToPc(bool),
    SetThemesToPc(bool),
    SetKeepBackups(bool),
    SetAllowUninstall(bool),
    SetConsoleModel(Model),
    SetConsoleVersion(String),
    Write,
    Written(Result<(), String>),
}
