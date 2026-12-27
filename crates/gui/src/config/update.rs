// SPDX-FileCopyrightText: 2026 Manuel Quarneti <mq1@ik.me>
// SPDX-License-Identifier: GPL-3.0-only

use crate::config::message::ConfigMessage;
use backup_core::{cfw::SystemVersion, config::Config};
use iced::Task;
use smol::unblock;

fn write(config: &Config) -> Task<ConfigMessage> {
    let config = config.clone();

    Task::perform(
        unblock(move || config.write().map_err(|e| e.to_string())),
        ConfigMessage::Written,
    )
}

pub fn update_config(config: &mut Config, message: ConfigMessage) -> Task<ConfigMessage> {
    match message {
        ConfigMessage::SetMountPoint(path, identity) => {
            config.set_mount_point(path);
            config.set_remembered_sd_identity(identity);
            write(config)
        }
        ConfigMessage::ClearMountPoint => {
            config.clear_mount_point();
            write(config)
        }
        ConfigMessage::SetAutoDetectSd(on) => {
            config.set_auto_detect_sd(on);
            write(config)
        }
        ConfigMessage::SetThemePreference(pref) => {
            config.set_theme_preference(pref);
            write(config)
        }
        ConfigMessage::SetConversionFormat(format) => {
            config.set_conversion_format(format);
            write(config)
        }
        ConfigMessage::SetAutoConvert(on) => {
            config.set_auto_convert(on);
            write(config)
        }
        ConfigMessage::SetHomebrewToPc(on) => {
            config.set_homebrew_to_pc(on);
            write(config)
        }
        ConfigMessage::SetThemesToPc(on) => {
            config.set_themes_to_pc(on);
            write(config)
        }
        ConfigMessage::SetKeepBackups(on) => {
            config.set_keep_backups(on);
            write(config)
        }
        ConfigMessage::SetAllowUninstall(on) => {
            config.set_allow_uninstall(on);
            write(config)
        }
        ConfigMessage::SetConsoleModel(model) => {
            config.set_console_model(model);
            write(config)
        }
        ConfigMessage::SetConsoleVersion(version) => {
            let complete = SystemVersion::parse(&version).is_ok();
            config.set_console_version(version);
            if complete {
                write(config)
            } else {
                Task::none()
            }
        }
        ConfigMessage::Write => write(config),
        ConfigMessage::Written(_) => Task::none(), // handled in State::update
    }
}
