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
    widget::{Column, checkbox, column, radio, scrollable, text},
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

    let key_instructions = column![
        text("Custom-install needs boot9.bin and movable.sed from the 3DS that uses this SD card. Keep these files private; movable.sed contains console-specific key data.").width(Length::Fill),
        text("Before starting: make sure GodMode9 is installed and the SD card is in the 3DS. Power the system off.").width(Length::Fill),
        text("1. Hold START and press POWER to start GodMode9. If the chainloader opens, choose GodMode9.").width(Length::Fill),
        text("2. For boot9.bin: open [M:] MEMORY VIRTUAL. Press L on boot9.bin to select it, press A, then choose Copy to 0:/gm9/out.").width(Length::Fill),
        text("3. For movable.sed: open [1:] SYSNAND CTRNAND, then private. Select movable.sed, press A, then choose Copy to 0:/gm9/out.").width(Length::Fill),
        text("4. Press START to reboot, then power off and put the SD card in your computer. Both files should be in /gm9/out.").width(Length::Fill),
        text("5. Use Key files folder on the Games page and copy both files there without renaming them. The app's README.txt in that folder has the same instructions.").width(Length::Fill),
        text("Optional: seeddb.bin can be added to that folder for some newer games.").width(Length::Fill),
        my_button()
            .label("Open the official dump guide")
            .icon(Icon::ExternalLink)
            .on_press(Message::Open(
                "https://wiki.hacks.guide/wiki/3DS:Dump_system_files".into(),
            )),
    ]
    .spacing(8);

    scrollable(
        column![
            preferences,
            my_group("SD card detection", auto_detect_sd).icon(Icon::HardDrive),
            my_group("Dump custom-install key files", key_instructions).icon(Icon::HardDrive),
        ]
        .spacing(10)
        .padding(padding::all(10).right(20))
        .width(Length::Fill),
    )
    .into()
}
