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
    pub(super) direct_cia_install: bool,
    pub(super) console_model: Option<Model>,
    pub(super) console_version: String,
}

impl Default for ConfigContents {
    fn default() -> Self {
        Self {
            mount_point: None,
            theme_preference: ThemePreference::default(),
            convert_to_3ds: false,
            direct_cia_install: true,
            console_model: None,
            console_version: String::new(),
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
