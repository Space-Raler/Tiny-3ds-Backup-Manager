// SPDX-License-Identifier: GPL-3.0-only

use crate::{
    message::Message,
    state::AppState,
    ui::{
        components::{
            my_button::{MyButtonKind, my_button},
            my_card::my_card,
        },
        pages::loading::loading,
    },
};
use backup_core::themes::{SITE, Sort, Theme};
use iced::{
    Alignment, Element, Length, padding,
    widget::{Column, column, container, image, row, scrollable, space, text, text_input},
};
use lucide_icons::Icon;

fn theme_row<'a>(state: &'a AppState, theme: &'a Theme) -> Element<'a, Message> {
    let preview: Element<'_, Message> = match state.themes.previews.get(&theme.id) {
        Some(path) => image(path).width(100).height(120).into(),
        None => space().width(100).height(120).into(),
    };

    let install = my_button().label("Install").icon(Icon::Download);
    let has_target = state.config.themes_to_pc() || state.config.mount_point().is_some();
    let install = if has_target && !state.themes.installing {
        install.on_press_with(|| Message::InstallTheme(theme.clone()))
    } else {
        install
    };

    my_card(
        row![
            preview,
            column![
                text(&theme.name).size(16),
                text!("by {}", theme.author).size(12),
                text(&theme.description).size(12),
            ]
            .spacing(3)
            .width(Length::Fill),
            install,
        ]
        .spacing(10)
        .align_y(Alignment::Center),
    )
    .width(Length::Fill)
    .into()
}

pub fn themes_page(state: &AppState) -> Element<'_, Message> {
    let themes = &state.themes;
    let (page, pages) = (themes.page.page.max(1), themes.page.pages.max(1));

    let sort = |label, value: Sort| {
        let kind = if themes.sort == value {
            MyButtonKind::Primary
        } else {
            MyButtonKind::Secondary
        };
        my_button()
            .label(label)
            .kind(kind)
            .on_press(Message::SortThemes(value))
    };
    let previous = my_button().icon(Icon::ChevronLeft);
    let previous = if page > 1 && !themes.loading {
        previous.on_press(Message::LoadThemes(page - 1))
    } else {
        previous
    };
    let next = my_button().icon(Icon::ChevronRight);
    let next = if page < pages && !themes.loading {
        next.on_press(Message::LoadThemes(page + 1))
    } else {
        next
    };
    let add = my_button().label("Add zip from PC").icon(Icon::FolderPlus);
    let add = if state.config.mount_point().is_some() {
        add.on_press(Message::PickThemeFiles)
    } else {
        add
    };

    let installed = my_button()
        .label("Installed")
        .kind(if themes.installed.is_some() {
            MyButtonKind::Primary
        } else {
            MyButtonKind::Secondary
        });
    let installed = if state.config.mount_point().is_some() {
        installed.on_press(Message::ToggleInstalledThemes)
    } else {
        installed
    };

    let search = row![
        text_input("Search Themezer, then press Enter", &themes.search)
            .on_input(Message::SearchThemes)
            .on_submit(Message::LoadThemes(1)),
        sort("Popular", Sort::Popular),
        sort("Trending", Sort::Trending),
        sort("Newest", Sort::Newest),
        installed,
    ]
    .spacing(5)
    .align_y(Alignment::Center);

    let pager = row![
        text("Install themes on the 3DS with Anemone3DS.").size(12),
        space::horizontal(),
        add,
        my_button()
            .label("Themezer")
            .icon(Icon::ExternalLink)
            .on_press_with(|| Message::Open(SITE.into())),
        previous,
        text!("{page} / {pages}"),
        next,
    ]
    .spacing(5)
    .align_y(Alignment::Center);

    let body: Element<'_, Message> = if let Some(names) = &themes.installed {
        let list = names
            .iter()
            .map(|name| my_card(name.as_str()).width(Length::Fill).into())
            .collect::<Column<'_, _>>()
            .spacing(6);
        column![
            text!("{} theme(s) in /Themes", names.len()),
            scrollable(list.padding(padding::right(20))).height(Length::Fill),
        ]
        .spacing(10)
        .into()
    } else if themes.loading {
        loading()
    } else if let Some(error) = &themes.error {
        container(
            column![
                text(error),
                my_button()
                    .label("Retry")
                    .icon(Icon::RefreshCw)
                    .on_press(Message::LoadThemes(1)),
            ]
            .spacing(10)
            .align_x(Alignment::Center),
        )
        .center(Length::Fill)
        .into()
    } else if themes.page.themes.is_empty() {
        container(text("No themes found"))
            .center(Length::Fill)
            .into()
    } else {
        let list = themes
            .page
            .themes
            .iter()
            .map(|theme| theme_row(state, theme))
            .collect::<Column<'_, _>>()
            .spacing(6);
        scrollable(list.padding(padding::right(20)))
            .height(Length::Fill)
            .into()
    };

    column![search, pager, body].spacing(10).padding(10).into()
}
