// SPDX-FileCopyrightText: 2026 Manuel Quarneti <mq1@ik.me>
// SPDX-License-Identifier: GPL-3.0-only

use crate::{
    message::Message,
    state::AppState,
    ui::{
        components::{my_card::my_card, my_sidebar_button::my_sidebar_button},
        pages::Page,
    },
};
use iced::{
    Element,
    widget::{column, space, tooltip},
};
use lucide_icons::Icon;

pub fn sidebar(state: &AppState) -> Element<'_, Message> {
    column![
        tooltip(
            my_sidebar_button(&[Icon::Gamepad2])
                .active(state.current_page == Page::Games)
                .on_press(Message::NavigateTo(Page::Games)),
            my_card("Games"),
            tooltip::Position::Right
        ),
        tooltip(
            my_sidebar_button(&[Icon::Layers])
                .active(state.current_page == Page::Banks)
                .on_press(Message::NavigateTo(Page::Banks)),
            my_card("Title banks"),
            tooltip::Position::Right
        ),
        tooltip(
            my_sidebar_button(&[Icon::Store])
                .active(state.current_page == Page::Gamebrew)
                .on_press(Message::NavigateTo(Page::Gamebrew)),
            my_card("GameBrew 3DS homebrew"),
            tooltip::Position::Right
        ),
        tooltip(
            my_sidebar_button(&[Icon::Palette])
                .active(state.current_page == Page::Themes)
                .on_press(Message::NavigateTo(Page::Themes)),
            my_card("Download themes"),
            tooltip::Position::Right
        ),
        tooltip(
            my_sidebar_button(&[Icon::Cpu])
                .active(state.current_page == Page::Cfw)
                .on_press(Message::NavigateTo(Page::Cfw)),
            my_card("CFW Setup"),
            tooltip::Position::Right
        ),
        tooltip(
            my_sidebar_button(&[Icon::Settings])
                .active(state.current_page == Page::Settings)
                .on_press(Message::NavigateTo(Page::Settings)),
            my_card("Settings"),
            tooltip::Position::Right
        ),
        space::vertical(),
        tooltip(
            my_sidebar_button(&[Icon::HardDrive]).on_press(Message::PickMountPoint),
            my_card("Select 3DS SD card"),
            tooltip::Position::Right
        ),
        tooltip(
            my_sidebar_button(&[Icon::Info])
                .active(state.current_page == Page::About)
                .on_press(Message::NavigateTo(Page::About)),
            my_card("About"),
            tooltip::Position::Right
        )
    ]
    .padding(10)
    .spacing(10)
    .into()
}
