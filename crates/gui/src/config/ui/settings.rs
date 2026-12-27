// SPDX-FileCopyrightText: 2026 Manuel Quarneti <mq1@ik.me>
// SPDX-License-Identifier: GPL-3.0-only

use crate::state::BackupQuestion;
use crate::{
    config::message::ConfigMessage,
    message::Message,
    state::AppState,
    ui::components::{my_button::my_button, my_card::my_card, my_group::my_group},
};
use backup_core::config::contents::{ConversionFormat, ThemePreference};
use iced::{
    Element, Length, padding,
    widget::{Column, checkbox, column, radio, row, scrollable, text},
};
use lucide_icons::Icon;
use strum::IntoEnumIterator;

fn setting<T: Eq + Copy>(
    label: &'static str,
    icon: Icon,
    items: impl IntoIterator<Item = (T, &'static str)>,
    active: T,
    on_change: fn(T) -> ConfigMessage,
) -> Element<'static, ConfigMessage> {
    let content = items
        .into_iter()
        .map(|(value, label)| radio(label, value, Some(active), on_change).into())
        .collect::<Column<'_, _>>()
        .spacing(5);

    my_group(label, content).icon(icon).into()
}

const KEY_STEPS: [&str; 6] = [
    "Make sure GodMode9 is installed and the SD card is in the 3DS, then power the system off.",
    "Hold START and press POWER to start GodMode9. If the chainloader opens, choose GodMode9.",
    "For boot9.bin: open [M:] MEMORY VIRTUAL. Press L on boot9.bin to select it, press A, then choose Copy to 0:/gm9/out.",
    "For movable.sed: open [1:] SYSNAND CTRNAND, then private. Select movable.sed, press A, then choose Copy to 0:/gm9/out.",
    "Press START to reboot, then power off and put the SD card in your computer. Both files should be in /gm9/out.",
    "Open Custom Install in Settings, use Key files folder and copy both files there without renaming them. Optional: seeddb.bin can go there too for some newer games.",
];

fn key_guide(step: Option<usize>) -> Element<'static, Message> {
    let guide = my_button()
        .label("Open the official dump guide")
        .icon(Icon::ExternalLink)
        .on_press(Message::Open(
            "https://wiki.hacks.guide/wiki/3DS:Dump_system_files".into(),
        ));
    let Some(step) = step.map(|s| s.min(KEY_STEPS.len() - 1)) else {
        return column![
            text("Custom-install needs boot9.bin and movable.sed from the 3DS that uses this SD card. Keep these files private; movable.sed contains console-specific key data.").width(Length::Fill),
            my_button()
                .label("Start step-by-step guide")
                .icon(Icon::ListChecks)
                .on_press(Message::KeyGuideStep(Some(0))),
            guide,
        ]
        .spacing(8)
        .into();
    };

    let back = my_button().label("Back").icon(Icon::ChevronLeft);
    let back = if step > 0 {
        back.on_press(Message::KeyGuideStep(Some(step - 1)))
    } else {
        back
    };
    let next = if step + 1 < KEY_STEPS.len() {
        my_button()
            .label("Next")
            .icon(Icon::ChevronRight)
            .on_press(Message::KeyGuideStep(Some(step + 1)))
    } else {
        my_button()
            .label("Done")
            .icon(Icon::Check)
            .on_press(Message::KeyGuideStep(None))
    };

    column![
        text!("Step {} of {}", step + 1, KEY_STEPS.len()).size(12),
        text(KEY_STEPS[step]).width(Length::Fill),
        row![back, next].spacing(5),
        guide,
    ]
    .spacing(8)
    .into()
}

fn repair(state: &AppState) -> Element<'_, Message> {
    let intro = text("Use this if the 3DS doesn't detect the SD card. It checks and repairs the file system without formatting. The computer has to see the card, and the 3DS needs it to be FAT32.")
        .width(Length::Fill);
    let Some(sd) = state.config.mount_point() else {
        return column![intro, text("Select the SD card first.")]
            .spacing(8)
            .into();
    };
    let start = my_button().label("Repair SD card").icon(Icon::Wrench);
    if !state.confirm_repair {
        let start = if state.games_busy {
            start
        } else {
            start.on_press(Message::ConfirmRepair(true))
        };
        return column![intro, start].spacing(8).into();
    }
    column![
        intro,
        text!("WARNING: this changes the drive {}. Damaged files can be moved, cut short or deleted. Back up the card first if you can, and do not unplug it or close the app during the repair. Check that this is your SD card.", sd.display())
            .style(text::danger)
            .width(Length::Fill),
        row![
            my_button()
                .label("I understand, repair")
                .icon(Icon::Wrench)
                .on_press(Message::RepairSd),
            my_button()
                .label("Cancel")
                .on_press(Message::ConfirmRepair(false)),
        ]
        .spacing(5),
    ]
    .spacing(8)
    .into()
}

fn uninstalling(state: &AppState) -> Element<'_, Message> {
    let ready = state.custom_install.status.ready();
    // without a toggle handler the checkbox is grayed out
    let allow = checkbox(ready && state.config.allow_uninstall())
        .label("Show a trash button on installed games")
        .style(move |theme: &iced::Theme, status| {
            let mut style = iced::widget::checkbox::primary(theme, status);
            if !ready {
                style.text_color = Some(theme.palette().text.scale_alpha(0.4));
            }
            style
        })
        .on_toggle_maybe(ready.then_some(|on| Message::Config(ConfigMessage::SetAllowUninstall(on))));
    let note = if ready {
        "Removes the game, its update and DLC from the SD card using boot9.bin and movable.sed from the Custom Install folder. The title database is backed up first."
    } else {
        "Set up Custom Install first (tool, boot9.bin and movable.sed) to use this."
    };
    column![allow, text(note).size(12).width(Length::Fill)]
        .spacing(6)
        .into()
}

fn backups(state: &AppState) -> Element<'_, Message> {
    let keep = checkbox(state.config.keep_backups())
        .label("Keep automatic backups")
        .on_toggle(|on| {
            if on {
                Message::Config(ConfigMessage::SetKeepBackups(true))
            } else {
                Message::AskBackups(Some(BackupQuestion::TurnOff))
            }
        });
    let delete = iced::widget::button("Delete backups")
        .style(iced::widget::button::danger)
        .on_press_maybe(
            (state.backup_count > 0).then_some(Message::AskBackups(Some(BackupQuestion::Delete))),
        );
    let question = state.backup_question.map(|question| {
        let warning = match question {
            BackupQuestion::Delete => {
                "Are you sure? All saved backups, including save data copied while uninstalling, are deleted for good."
            }
            BackupQuestion::TurnOff => {
                "Are you sure? Without backups, a deleted save or a changed title database can't be brought back afterwards."
            }
        };
        column![
            text(warning).size(12).width(Length::Fill),
            row![
                iced::widget::button("Yes, I'm sure")
                    .style(iced::widget::button::danger)
                    .on_press(Message::ConfirmBackups),
                iced::widget::button("Cancel")
                    .style(iced::widget::button::secondary)
                    .on_press(Message::AskBackups(None)),
            ]
            .spacing(5),
        ]
        .spacing(6)
    });
    column![
        text!("{} backup(s) on this computer", state.backup_count).size(12),
        keep,
        delete,
        question,
    ]
    .spacing(8)
    .into()
}

fn custom_install_box(state: &AppState) -> Element<'_, Message> {
    let ci = &state.custom_install;
    let mark = |ok: bool| if ok { "found" } else { "missing" };
    let status = format!(
        "boot9.bin: {}  ·  movable.sed: {}  ·  tool: {}",
        mark(ci.status.boot9),
        mark(ci.status.movable),
        if ci.setting_up {
            "setting up..."
        } else if ci.status.tool {
            "ready"
        } else {
            "not set up"
        }
    );
    let computer_status = if ci.status.ready() {
        "✓ Computer setup is ready"
    } else {
        "✗ Computer setup needs the key files and/or tool"
    };
    let sd_status = match &ci.finalizer {
        Some(status) if status.finalizer_valid => "✓ Valid custom-install finalizer found in /3ds",
        Some(_) => "✗ custom-install-finalize.3dsx is missing or invalid in /3ds",
        None => "Select an SD card to check its finalizer",
    };
    let setup = my_button()
        .label(if ci.setting_up {
            "Setting up..."
        } else if ci.status.tool {
            "Install finalizer"
        } else {
            "Set up + add finalizer"
        })
        .icon(Icon::Download);
    let setup = if ci.setting_up {
        setup
    } else {
        setup.on_press(Message::SetUpCustomInstall)
    };

    my_card(
        column![
            column![
                checkbox(state.config.direct_cia_install())
                    .label("Install .cia files straight to the console (custom-install)")
                    .on_toggle(Message::ToggleDirectInstall),
                text(status).size(12),
                text(computer_status).size(12),
                text(sd_status).size(12),
                text("This button also adds custom-install-finalize.3dsx to /3ds on the selected SD card.").size(12),
                text("Fix HOME Menu: only use this if you know your games are NOT corrupted. It re-registers installed titles and does not repair game files. Back up your SD card first.").size(12),
                (!ci.status.ready()).then_some(
                    text("Existing .cia files go to /cias until setup is ready. Converted CIA files stay on this computer.").size(12)
                ),
            ]
            .spacing(4)
            .width(Length::Fill),
            row![
                my_button()
                    .label("Key files folder")
                    .icon(Icon::FolderOpen)
                    .on_press(Message::OpenCustomInstallFolder),
                setup,
                {
                    let fix = my_button().label("Fix HOME Menu").icon(Icon::RefreshCw);
                    if ci.status.ready() && !state.games_busy {
                        fix.on_press(Message::FixHomeMenu)
                    } else {
                        fix
                    }
                },
                {
                    let check = my_button().label("Check for corrupted games").icon(Icon::ListChecks);
                    if ci.status.ready() && !state.games_busy {
                        check.on_press(Message::CheckGames)
                    } else {
                        check
                    }
                },
                my_button()
                    .label("Check setup")
                    .icon(Icon::RefreshCw)
                    .on_press(Message::CheckCustomInstall),
            ]
            .spacing(10),
        ]
        .spacing(10),
    )
    .into()
}

/// Collapsed to a single "+ Custom Install" row until opened
fn custom_install(state: &AppState) -> Element<'_, Message> {
    let open = state.custom_install_open;
    let header = my_button()
        .label("Custom Install")
        .icon(if open { Icon::Minus } else { Icon::Plus })
        .on_press(Message::ToggleCustomInstall);
    column![header, open.then(|| custom_install_box(state))]
        .spacing(8)
        .into()
}

pub fn settings(state: &AppState) -> Element<'_, Message> {
    let config = &state.config;
    let format = config.conversion_format();
    let conversion = column![
        radio(
            ".cia (installable)",
            ConversionFormat::Cia,
            Some(format),
            ConfigMessage::SetConversionFormat,
        ),
        radio(
            ".3ds (cartridge image)",
            ConversionFormat::ThreeDs,
            Some(format),
            ConfigMessage::SetConversionFormat,
        ),
        radio(
            ".cci (cartridge image)",
            ConversionFormat::Cci,
            Some(format),
            ConfigMessage::SetConversionFormat,
        ),
    ]
    .spacing(5);
    let auto_convert = checkbox(config.auto_convert())
        .label("Automatically convert added files")
        .on_toggle(ConfigMessage::SetAutoConvert);
    let auto_detect_sd = column![
        checkbox(config.auto_detect_sd())
            .label("Automatically detect and remember the 3DS SD card USB drive")
            .on_toggle(|on| Message::Config(ConfigMessage::SetAutoDetectSd(on))),
        text("When enabled, the app checks mounted drives every few seconds. It remembers the selected card by filesystem UUID when available, plus its 3DS folder IDs, not just the USB label. If several cards are connected, select the right one once with the drive button. Used and total space appear in the window title.")
            .size(12)
            .width(Length::Fill),
    ]
    .spacing(6);

    let preferences: Element<'_, ConfigMessage> = column![
        my_group("Default conversion", conversion)
            .icon(Icon::Disc3)
            .trailing(auto_convert),
        setting(
            "Theme",
            Icon::SunMoon,
            ThemePreference::iter().map(|l| (l, l.into())),
            config.theme_preference(),
            ConfigMessage::SetThemePreference
        )
    ]
    .spacing(10)
    .into();
    let preferences = preferences.map(Message::Config);

    let save_to = |to_pc: bool, on_change: fn(bool) -> ConfigMessage| {
        column![
            radio("SD card", false, Some(to_pc), on_change),
            radio("PC", true, Some(to_pc), on_change),
        ]
        .spacing(5)
    };
    let open_pc_folder = || {
        let folder = state.pc_folder();
        my_button()
            .label("Open PC folder")
            .icon(Icon::FolderOpen)
            .on_press_with(move || {
                // the folder has to exist before it can be opened
                let _ = std::fs::create_dir_all(&folder);
                Message::Open(folder.clone().into())
            })
    };
    let homebrew_target: Element<'_, Message> = Element::from(save_to(
        config.homebrew_to_pc(),
        ConfigMessage::SetHomebrewToPc,
    ))
    .map(Message::Config);
    let themes_target: Element<'_, Message> =
        Element::from(save_to(config.themes_to_pc(), ConfigMessage::SetThemesToPc))
            .map(Message::Config);
    let homebrew_target = column![homebrew_target, open_pc_folder()].spacing(8);
    let themes_target = column![themes_target, open_pc_folder()].spacing(8);

    scrollable(
        column![
            preferences,
            my_group("Save downloaded homebrew to", homebrew_target).icon(Icon::Download),
            my_group("Save downloaded themes to", themes_target).icon(Icon::Palette),
            my_group("SD card detection", auto_detect_sd).icon(Icon::HardDrive),
            custom_install(state),
            my_group("Uninstall games", uninstalling(state)).icon(Icon::Trash),
            my_group("Backups", backups(state)).icon(Icon::Archive),
            my_group("Repair SD card", repair(state)).icon(Icon::Wrench),
            my_group(
                "Dump custom-install key files",
                key_guide(state.key_guide_step)
            )
            .icon(Icon::HardDrive),
        ]
        .spacing(10)
        .padding(padding::all(10).right(20))
        .width(Length::Fill),
    )
    .into()
}
