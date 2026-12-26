// SPDX-License-Identifier: GPL-3.0-only

use crate::{
    message::Message,
    state::{AppState, GAMEBREW_PAGE_SIZE, GamebrewList},
    ui::{
        components::{my_button::my_button, my_card::my_card, search_bar::search_bar},
        pages::{errored::errored, loading::loading},
    },
};
use backup_core::gamebrew::{Entry, Format, LIST_URL};
use iced::{
    Alignment, Element, Length, padding,
    widget::{Column, column, container, image, row, scrollable, space, text},
};
use lucide_icons::Icon;

fn entry_row<'a>(state: &'a AppState, entry: &'a Entry) -> Element<'a, Message> {
    let details = state.gamebrew.details.get(&entry.slug());

    let icon: Element<'_, Message> = match details.and_then(|d| d.icon.as_deref()) {
        Some(path) => image(path).width(72).height(56).into(),
        None => space().width(72).height(56).into(),
    };

    let install = my_button().label("Install").icon(Icon::Download);
    let can_install = (state.config.homebrew_to_pc() || state.config.mount_point().is_some())
        && !state.gamebrew.installing
        && details.is_some_and(|d| d.download_url.is_some());
    let install = if can_install {
        install.on_press_with(|| Message::InstallGamebrew(entry.clone(), None))
    } else {
        install
    };
    // the download had both kinds, offer them in place of Install
    let install: Element<'_, Message> =
        if state.gamebrew.choice.as_deref() == Some(entry.slug().as_str()) {
            let pick = |label, format| {
                let button = my_button().label(label);
                if can_install {
                    button.on_press_with(move || Message::InstallGamebrew(entry.clone(), Some(format)))
                } else {
                    button
                }
            };
            row![
                pick(".3dsx", Format::Threedsx),
                pick(".cia", Format::Cia),
                my_button()
                    .label("Cancel")
                    .on_press(Message::CancelGamebrewChoice),
            ]
            .spacing(5)
            .into()
        } else {
            install.into()
        };

    my_card(
        row![
            icon,
            column![
                text!("{}  {}", entry.title, entry.version).size(16),
                text(&entry.description),
                text!("{} · {} · {}", entry.category, entry.kind, entry.author).size(12),
            ]
            .spacing(3)
            .width(Length::Fill),
            my_button()
                .icon(Icon::ExternalLink)
                .on_press_with(|| Message::Open(entry.page_url.clone().into())),
            install,
        ]
        .spacing(10)
        .align_y(Alignment::Center),
    )
    .width(Length::Fill)
    .into()
}

pub fn gamebrew(state: &AppState) -> Element<'_, Message> {
    let brew = &state.gamebrew;
    match &brew.list {
        GamebrewList::NotLoaded | GamebrewList::Loading => loading(),
        GamebrewList::Errored(e) => column![
            container(errored(e)).height(Length::Fill),
            container(
                row![
                    my_button()
                        .label("Retry")
                        .icon(Icon::RefreshCw)
                        .on_press(Message::RefreshGamebrew),
                    my_button()
                        .label("Open GameBrew")
                        .icon(Icon::ExternalLink)
                        .on_press_with(|| Message::Open(LIST_URL.into())),
                ]
                .spacing(5)
            )
            .center_x(Length::Fill)
            .padding(20),
        ]
        .into(),
        GamebrewList::Loaded(_) => {
            let matching = brew.matching();
            let pages = matching.len().div_ceil(GAMEBREW_PAGE_SIZE).max(1);
            let page = brew.page.min(pages - 1);

            let previous = my_button().icon(Icon::ChevronLeft);
            let previous = if page > 0 {
                previous.on_press(Message::GamebrewPage(page - 1))
            } else {
                previous
            };
            let next = my_button().icon(Icon::ChevronRight);
            let next = if page + 1 < pages {
                next.on_press(Message::GamebrewPage(page + 1))
            } else {
                next
            };

            let titlebar = row![
                search_bar(&brew.search, Message::SearchGamebrew, "Search homebrew"),
                space::horizontal(),
                previous,
                text!("{} / {pages}", page + 1),
                next,
                my_button()
                    .icon(Icon::RefreshCw)
                    .on_press(Message::RefreshGamebrew),
            ]
            .spacing(5)
            .align_y(Alignment::Center)
            .padding(10);

            let list = matching
                .into_iter()
                .skip(page * GAMEBREW_PAGE_SIZE)
                .take(GAMEBREW_PAGE_SIZE)
                .map(|entry| entry_row(state, entry))
                .collect::<Column<'_, _>>()
                .spacing(6);

            column![
                titlebar,
                state.games_progress.as_deref().map(text),
                scrollable(container(list).padding(padding::all(10).right(20).top(0)))
                    .width(Length::Fill),
            ]
            .into()
        }
    }
}
