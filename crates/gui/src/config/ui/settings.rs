// SPDX-FileCopyrightText: 2026 Manuel Quarneti <mq1@ik.me>
// SPDX-License-Identifier: GPL-3.0-only

use crate::{
    config::message::ConfigMessage,
    message::Message,
    state::AppState,
    ui::components::{my_button::my_button, my_group::my_group},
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
    "Use Key files folder on the Games page and copy both files there without renaming them. Optional: seeddb.bin can go there too for some newer games.",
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
    let homebrew_target: Element<'_, Message> =
        Element::from(save_to(config.homebrew_to_pc(), ConfigMessage::SetHomebrewToPc))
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
            my_group("Repair SD card", repair(state)).icon(Icon::Wrench),
            my_group("Dump custom-install key files", key_guide(state.key_guide_step))
                .icon(Icon::HardDrive),
        ]
        .spacing(10)
        .padding(padding::all(10).right(20))
        .width(Length::Fill),
    )
    .into()
}
