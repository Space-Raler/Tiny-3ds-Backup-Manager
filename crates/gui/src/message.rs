// SPDX-FileCopyrightText: 2026 Manuel Quarneti <mq1@ik.me>
// SPDX-License-Identifier: GPL-3.0-only

use backup_core::gamebrew::{Format, Outcome};
use crate::{config::message::ConfigMessage, ui::pages::Page};
use backup_core::{
    cfw::{Method, Model, SystemVersion},
    config::Config,
    drive_info::DriveInfoState,
    gamebrew::{Details, Entry},
};
use std::{ffi::OsString, path::PathBuf, sync::Arc};

#[derive(Debug, Clone)]
pub enum Message {
    Config(ConfigMessage),

    NoOp,
    NavigateTo(Page),
    PickMountPoint,
    MountPointPicked(PathBuf),
    AutoDetectSd,
    DetectedSdCards(Vec<backup_core::drive_info::DetectedSd>),
    CheckCustomInstall,
    RefreshGames,
    CloseNotification(usize),
    GotConfig(Config),
    GotDrive(DriveInfoState),
    Open(OsString),
    UseCfwMethod(Method),
    InstallCfwFiles(Method, Model, SystemVersion),
    InstallFinalizeFiles,
    RunMset9,
    /// (finalize walkthrough, page or closed)
    CfwStep(bool, Option<usize>),
    SetVersionPart(usize, String),
    PickGameFiles,
    AddGameFiles(Vec<PathBuf>),
    ConvertGameFile(PathBuf),
    GameProgress(String),
    GotTitleNames(Result<std::collections::HashMap<String, String>, String>),
    GameFilesDone(Vec<Result<String, String>>),
    CfwFilesDone(Result<String, String>),
    PickThemeFiles,
    LoadThemes(usize),
    GotThemes(u64, Result<backup_core::themes::Page, String>),
    GotThemePreview(String, PathBuf),
    SearchThemes(String),
    SortThemes(backup_core::themes::Sort),
    InstallTheme(backup_core::themes::Theme),
    ThemeInstalled(Result<String, String>),
    ToggleInstalledThemes,
    SetUpCustomInstall,
    CustomInstallSetUp(Result<String, String>),
    OpenCustomInstallFolder,
    ToggleDirectInstall(bool),
    AddThemeFiles(Vec<PathBuf>),
    ThemesAdded(Vec<Result<String, String>>),
    RefreshGamebrew,
    GotGamebrew(Result<Arc<[Entry]>, String>),
    SearchGamebrew(String),
    GamebrewPage(usize),
    GotGamebrewDetails(String, Details),
    InstallGamebrew(Entry, Option<Format>),
    CancelGamebrewChoice,
    KeyGuideStep(Option<usize>),
    ConfirmRepair(bool),
    RepairSd,
    SdRepaired(Result<String, String>),
    GamebrewInstalled(Result<Outcome, String>),
    FileDropped(PathBuf),
}
