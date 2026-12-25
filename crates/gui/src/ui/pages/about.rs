// SPDX-FileCopyrightText: 2026 Manuel Quarneti <mq1@ik.me>
// SPDX-License-Identifier: GPL-3.0-only

use crate::{
    message::Message,
    state::AppState,
    ui::components::{my_card::my_card, my_link::my_link},
};
use iced::{
    Alignment, Element, Length,
    widget::{column, image, row, space, text},
};
use lucide_icons::{
    Icon,
    iced::icon_alert_triangle,
};
use std::sync::LazyLock;

const ICON_BYTES: &[u8] = include_bytes!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/assets/icon-256x256.png"
));
const TITLE: &str = concat!("Tiny3DSBackupManager v", env!("CARGO_PKG_VERSION"));

static ICON: LazyLock<image::Handle> = LazyLock::new(|| image::Handle::from_bytes(ICON_BYTES));

pub fn about(state: &AppState) -> Element<'_, Message> {
    let data_dir_link = my_link("Data directory", &state.data_dir).icon(Icon::Folder);
    let source_code_link = my_link("space-raler on GitHub", "https://github.com/space-raler");

    column![
        space::vertical(),
        my_card(
            column![
                row![
                    image(&*ICON).width(128).height(128),
                    column![
                        space().height(20),
                        text(TITLE).size(20),
                        "Copyright © 2026 Manuel Quarneti",
                        "License: GPL-3.0-only",
                    ]
                    .spacing(5)
                ]
                .spacing(20),
                row![
                    icon_alert_triangle().size(20),
                    "Tiny3DSBackupManager is intended strictly for legal homebrew use and is not affiliated with or endorsed by Nintendo. Use of Tiny3DSBackupManager for pirated or unauthorized copies of games is strictly prohibited."
                ]
                .spacing(20)
                .align_y(Alignment::Center),
            ]
            .padding(20)
            .spacing(10)
        )
        .width(600),
        space::vertical(),
        row![
            space::horizontal(),
            data_dir_link,
            source_code_link,
        ]
        .padding(15)
        .spacing(10)
    ]
    .align_x(Alignment::Center)
    .width(Length::Fill)
    .into()
}
