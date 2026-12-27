// SPDX-FileCopyrightText: 2026 Manuel Quarneti <mq1@ik.me>
// SPDX-License-Identifier: GPL-3.0-only

use crate::cfw::Model;
use crate::config::contents::{ConfigContents, ConversionFormat, ThemePreference};
use anyhow::Result;
use std::{
    fs,
    path::{Path, PathBuf},
};

pub mod contents;

#[derive(Debug, Clone)]
pub struct Config {
    path: PathBuf,
    contents: ConfigContents,
}

impl Config {
    pub fn load(data_dir: &'static Path) -> Self {
        let path = data_dir.join("config.json");

        let res = (|| {
            let s = fs::read_to_string(&path)?;
            let mut contents = serde_json::from_str::<ConfigContents>(&s)?;

            // invalidate mount point if it doesn't exist anymore
            if let Some(mount_point) = &contents.mount_point
                && (mount_point.as_os_str().is_empty() || fs::read_dir(mount_point).is_err())
            {
                contents.mount_point = None;
            }

            Ok::<_, anyhow::Error>(contents)
        })();

        let contents = res.unwrap_or_default();

        Self { path, contents }
    }

    pub fn write(&self) -> Result<()> {
        let s = serde_json::to_string_pretty(&self.contents)?;
        fs::write(&self.path, s)?;

        Ok(())
    }
}

impl Config {
    pub fn mount_point(&self) -> Option<&Path> {
        self.contents.mount_point.as_deref()
    }

    pub fn set_mount_point(&mut self, mount_point: impl Into<PathBuf>) {
        self.contents.mount_point = Some(mount_point.into());
    }

    pub fn clear_mount_point(&mut self) {
        self.contents.mount_point = None;
    }

    pub fn auto_detect_sd(&self) -> bool {
        self.contents.auto_detect_sd
    }

    pub fn set_auto_detect_sd(&mut self, value: bool) {
        self.contents.auto_detect_sd = value;
    }

    pub fn remembered_sd_identity(&self) -> Option<&str> {
        self.contents.remembered_sd_identity.as_deref()
    }

    pub fn set_remembered_sd_identity(&mut self, identity: Option<String>) {
        self.contents.remembered_sd_identity = identity;
    }

    pub fn theme_preference(&self) -> ThemePreference {
        self.contents.theme_preference
    }

    pub fn set_theme_preference(&mut self, value: ThemePreference) {
        self.contents.theme_preference = value;
    }

    pub fn convert_to_3ds(&self) -> bool {
        self.contents.convert_to_3ds
    }

    pub fn set_convert_to_3ds(&mut self, value: bool) {
        self.contents.convert_to_3ds = value;
        self.contents.convert_to_cci = false;
    }

    pub fn conversion_format(&self) -> ConversionFormat {
        if self.contents.convert_to_cci {
            ConversionFormat::Cci
        } else if self.contents.convert_to_3ds {
            ConversionFormat::ThreeDs
        } else {
            ConversionFormat::Cia
        }
    }

    pub fn set_conversion_format(&mut self, value: ConversionFormat) {
        self.contents.convert_to_3ds = value == ConversionFormat::ThreeDs;
        self.contents.convert_to_cci = value == ConversionFormat::Cci;
    }

    pub fn auto_convert(&self) -> bool {
        self.contents.auto_convert
    }

    pub fn set_auto_convert(&mut self, value: bool) {
        self.contents.auto_convert = value;
    }

    pub fn direct_cia_install(&self) -> bool {
        self.contents.direct_cia_install
    }

    pub fn set_direct_cia_install(&mut self, value: bool) {
        self.contents.direct_cia_install = value;
    }

    pub fn console_model(&self) -> Option<Model> {
        self.contents.console_model
    }

    pub fn set_console_model(&mut self, value: Model) {
        self.contents.console_model = Some(value);
    }

    pub fn console_version(&self) -> &str {
        &self.contents.console_version
    }

    pub fn set_console_version(&mut self, value: impl Into<String>) {
        self.contents.console_version = value.into();
    }

    pub fn keep_backups(&self) -> bool {
        self.contents.keep_backups
    }

    pub fn set_keep_backups(&mut self, value: bool) {
        self.contents.keep_backups = value;
    }

    pub fn allow_uninstall(&self) -> bool {
        self.contents.allow_uninstall
    }

    pub fn set_allow_uninstall(&mut self, value: bool) {
        self.contents.allow_uninstall = value;
    }

    pub fn homebrew_to_pc(&self) -> bool {
        self.contents.homebrew_to_pc
    }

    pub fn set_homebrew_to_pc(&mut self, value: bool) {
        self.contents.homebrew_to_pc = value;
    }

    pub fn themes_to_pc(&self) -> bool {
        self.contents.themes_to_pc
    }

    pub fn set_themes_to_pc(&mut self, value: bool) {
        self.contents.themes_to_pc = value;
    }
}
