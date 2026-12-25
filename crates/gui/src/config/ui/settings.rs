// SPDX-FileCopyrightText: 2026 Manuel Quarneti <mq1@ik.me>
// SPDX-License-Identifier: GPL-3.0-only

use crate::{config::message::ConfigMessage, ui::components::my_group::my_group};
use iced::{
    Element, Length, padding,
    widget::{Column, column, radio, scrollable},
};
use lucide_icons::Icon;
use strum::IntoEnumIterator;
use backup_core::config::{Config, contents::ThemePreference};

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

pub fn settings(config: &Config) -> Element<'_, ConfigMessage> {
    scrollable(
        column![
            setting(
                "Default conversion",
                Icon::Disc3,
                [(false, ".cia (installable)"), (true, ".3ds (cartridge image)")],
                config.convert_to_3ds(),
                ConfigMessage::SetConvertTo3ds
            ),
            setting(
                "Theme",
                Icon::SunMoon,
                ThemePreference::iter().map(|l| (l, l.into())),
                config.theme_preference(),
                ConfigMessage::SetThemePreference
            )
        ]
        .spacing(10)
        .padding(padding::all(10).right(20))
        .width(Length::Fill),
    )
    .into()
}
