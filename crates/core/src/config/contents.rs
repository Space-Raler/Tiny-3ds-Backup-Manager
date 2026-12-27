// SPDX-FileCopyrightText: 2026 Manuel Quarneti <mq1@ik.me>
// SPDX-License-Identifier: GPL-3.0-only

use crate::cfw::Model;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use strum_macros::{EnumIter, IntoStaticStr};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub(super) struct ConfigContents {
    pub(super) mount_point: Option<PathBuf>,
    pub(super) theme_preference: ThemePreference,
    pub(super) convert_to_3ds: bool,
    pub(super) convert_to_cci: bool,
    pub(super) auto_convert: bool,
    pub(super) direct_cia_install: bool,
    pub(super) auto_detect_sd: bool,
    pub(super) remembered_sd_identity: Option<String>,
    pub(super) console_model: Option<Model>,
    pub(super) console_version: String,
    pub(super) homebrew_to_pc: bool,
    pub(super) themes_to_pc: bool,
    pub(super) keep_backups: bool,
    pub(super) allow_uninstall: bool,
}

impl Default for ConfigContents {
    fn default() -> Self {
        Self {
            mount_point: None,
            theme_preference: ThemePreference::default(),
            convert_to_3ds: false,
            convert_to_cci: false,
            auto_convert: false,
            direct_cia_install: true,
            auto_detect_sd: false,
            remembered_sd_identity: None,
            console_model: None,
            console_version: String::new(),
            homebrew_to_pc: false,
            themes_to_pc: false,
            keep_backups: true,
            allow_uninstall: false,
        }
    }
}

#[derive(
    Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default, EnumIter, IntoStaticStr,
)]
#[serde(rename_all = "lowercase")]
pub enum ThemePreference {
    #[default]
    System,
    Light,
    Dark,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "lowercase")]
pub enum ConversionFormat {
    #[default]
    Cia,
    ThreeDs,
    Cci,
}

impl ConversionFormat {
    pub fn extension(self) -> &'static str {
        match self {
            Self::Cia => "cia",
            Self::ThreeDs => "3ds",
            Self::Cci => "cci",
        }
    }
}
