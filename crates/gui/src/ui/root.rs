// SPDX-FileCopyrightText: 2026 Manuel Quarneti <mq1@ik.me>
// SPDX-License-Identifier: GPL-3.0-only

use crate::{
    config::ui::settings::settings,
    message::Message,
    state::AppState,
    ui::{
        components::{notifications::notifications, sidebar::sidebar},
        pages::{
            Page, about::about, cfw::cfw, gamebrew::gamebrew, games::games,
        },
    },
};
use iced::{
    Element, Length, Theme,
    widget::{container, row, stack},
};

pub fn view(state: &AppState) -> Element<'_, Message> {
    let content = stack![
        row![
            sidebar(state),
            container(match state.current_page {
                Page::Games => games(state),
                Page::Settings => settings(&state.config).map(Message::Config),
                Page::About => about(state),
                Page::Cfw => cfw(state),
                Page::Gamebrew => gamebrew(state),
                Page::Themes => crate::ui::pages::themes::themes_page(state),
            })
            .width(Length::Fill)
            .height(Length::Fill)
            .style(|theme: &Theme| container::Style {
                border: container::bordered_box(theme).border.rounded(10),
                ..container::bordered_box(theme)
            })
        ],
        state.notifications.has_notifications().then(
            || {
                container(notifications(state))
                    .align_right(Length::Fill)
                    .align_bottom(Length::Fill)
            }
        )
    ];

    // fill title bar
    #[cfg(target_os = "macos")]
    let content = iced::widget::column![
        iced::widget::rule::horizontal(32).style(|theme: &Theme| iced::widget::rule::Style {
            color: theme.palette().background,
            ..iced::widget::rule::default(theme)
        }),
        content
    ];

    content.into()
}
