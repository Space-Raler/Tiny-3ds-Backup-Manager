// SPDX-License-Identifier: GPL-3.0-only

use crate::{
    message::Message,
    state::AppState,
    tasks::icon_key,
    ui::{
        components::{
            game_icon::game_icon, my_button::my_button, my_card::my_card, search_bar::search_bar,
        },
        pages::no_drive::no_drive,
    },
};
use backup_core::config::contents::ConversionFormat;
use iced::{
    Alignment, Element, Length, padding,
    widget::{Column, column, row, scrollable, space, text, text_input},
};
use lucide_icons::Icon;

pub fn games(state: &AppState) -> Element<'_, Message> {
    if state.config.mount_point().is_none() {
        return no_drive();
    }

    let matching: Vec<_> = state
        .games3ds
        .iter()
        .filter(|game| game.matches_search(&state.games_search))
        .collect();
    let count = if state.games_search.trim().is_empty() {
        format!("{} game(s)", state.games3ds.len())
    } else {
        format!("{} of {}", matching.len(), state.games3ds.len())
    };

    let header = row![
        text(count).size(16),
        search_bar(&state.games_search, Message::SearchGames, "Name or title ID"),
        space::horizontal(),
        my_button()
            .label("Add game to SD card")
            .icon(Icon::Plus)
            .on_press(Message::PickGameFiles),
        my_button()
            .label("Rescan")
            .icon(Icon::RefreshCw)
            .on_press(Message::RefreshGames),
    ]
    .spacing(10)
    .align_y(Alignment::Center);

    // on its own line, so long file names don't push the buttons off
    let progress = state
        .games_busy
        .then(|| text(state.games_progress.as_deref().unwrap_or("Working...")).size(13));

    let no_match = (!state.games3ds.is_empty() && matching.is_empty())
        .then_some(text("No game matches your search."));

    let list = matching
        .into_iter()
        .map(|game| {
            let mib = game.size as f64 / (1024.0 * 1024.0);
            let format = state.config.conversion_format();
            let button = game.path.as_ref().and_then(|path| {
                let ext = path.extension()?.to_str()?;
                // only offer files that aren't in the default format already
                let convertible = !ext.eq_ignore_ascii_case("nds")
                    && !ext.eq_ignore_ascii_case(format.extension());
                convertible.then(|| {
                    let label = match format {
                        ConversionFormat::Cia => "Convert to .cia",
                        ConversionFormat::ThreeDs => "Convert to .3ds",
                        ConversionFormat::Cci => "Convert to .cci",
                    };
                    my_button()
                        .label(label)
                        .on_press(Message::ConvertGameFile(path.clone()))
                })
            });
            let trash = game
                .path
                .as_ref()
                .map_or_else(
                    || {
                        game.title_id.is_some()
                            && state.config.allow_uninstall()
                            && state.custom_install.status.ready()
                    },
                    // DS games are plain files, no keys needed
                    |path| path.extension().is_some_and(|e| e.eq_ignore_ascii_case("nds")),
                )
                .then(|| icon_key(game))
                .flatten()
                .map(|key| {
                    iced::widget::button(Icon::Trash2.widget())
                        .style(iced::widget::button::danger)
                        .on_press_maybe(
                            (!state.games_busy).then(|| Message::AskUninstall(Some(key.clone()))),
                        )
                });
            my_card(
                row![
                    game_icon(
                        icon_key(game).and_then(|key| state.icons.get(&key)),
                        &game.name,
                        48.0,
                    ),
                    column![
                        text(&game.name).size(15),
                        text!("{}  ·  {mib:.0} MiB", game.info)
                            .size(12)
                            .style(text::secondary),
                    ]
                    .spacing(3)
                    .width(Length::Fill),
                    button,
                    trash,
                ]
                .spacing(12)
                .align_y(Alignment::Center),
            )
            .padding(8)
            .into()
        })
        .collect::<Column<'_, _>>()
        .spacing(6);

    let empty = state.games3ds.is_empty().then_some(text(
        "No games found. Checked installed titles and .3ds, .cci, .cia and .nds files.",
    ));

    let confirm = state.uninstall.as_ref().and_then(|(id, delete_save)| {
        let game = state
            .games3ds
            .iter()
            .find(|g| icon_key(g).as_ref() == Some(id))?;
        let (verb, what) = if game.path.is_some() {
            ("Delete", "The game file is deleted from the SD card.")
        } else {
            ("Uninstall", "Its update and DLC are removed too. Only the bank in use is changed.")
        };
        let mib = game.size as f64 / (1024.0 * 1024.0);
        Some(my_card(
            column![
                text!("{verb} {} ({mib:.0} MiB)?", game.name).size(15),
                text(what).size(12),
                iced::widget::checkbox(*delete_save)
                    .label("Also delete the save data")
                    .on_toggle(Message::UninstallSave),
                row![
                    iced::widget::button(verb)
                        .style(iced::widget::button::danger)
                        .on_press(Message::Uninstall),
                    my_button().label("Cancel").on_press(Message::AskUninstall(None)),
                ]
                .spacing(5),
            ]
            .spacing(6),
        )
        .width(Length::Fill))
    });

    let password = state.locked_archives.first().map(|path| {
        my_card(
            column![
                text!(
                    "{} needs a password",
                    path.file_name().unwrap_or_default().to_string_lossy()
                ),
                row![
                    text_input("Password", &state.archive_password)
                        .secure(true)
                        .on_input(Message::PasswordChanged)
                        .on_submit(Message::UnlockArchive),
                    my_button().label("Unlock").on_press(Message::UnlockArchive),
                    my_button().label("Skip").on_press(Message::SkipArchive),
                ]
                .spacing(5),
            ]
            .spacing(6),
        )
    });

    column![
        header,
        progress,
        confirm,
        password,
        empty,
        no_match,
        scrollable(list.padding(padding::right(20))).height(Length::Fill)
    ]
    .spacing(10)
    .padding(10)
    .into()
}
