// SPDX-License-Identifier: GPL-3.0-only

use crate::{
    message::Message,
    state::AppState,
    ui::{
        components::{
            game_icon::game_icon,
            my_button::{MyButtonKind, my_button},
            my_card::my_card,
        },
        pages::no_drive::no_drive,
    },
};
use backup_core::banks::{Bank, PRESETS};
use iced::{
    Alignment, Element, Length, padding,
    widget::{Column, Row, column, row, scrollable, text, text_input},
};
use lucide_icons::Icon;

const PREVIEW: usize = 10;

fn bank_card<'a>(state: &'a AppState, bank: &'a Bank) -> Element<'a, Message> {
    let star = my_button()
        .icon(Icon::Star)
        .kind(if bank.favorite {
            MyButtonKind::Primary
        } else {
            MyButtonKind::Secondary
        })
        .on_press(Message::ToggleFavoriteBank(bank.number));

    let title: Element<'_, Message> = match &state.banks.editing {
        Some((number, name)) if *number == bank.number => row![
            text_input("Bank name", name)
                .on_input(Message::BankNameChanged)
                .on_submit(Message::SaveBankName),
            my_button()
                .icon(Icon::Check)
                .on_press(Message::SaveBankName),
            my_button().icon(Icon::X).on_press(Message::EditBank(None)),
        ]
        .spacing(5)
        .into(),
        _ => text(&bank.name).size(16).into(),
    };

    let count = bank.games.len();
    let details = text!(
        "Slot {}  ·  {count} game{}",
        bank.number,
        if count == 1 { "" } else { "s" }
    )
    .size(12)
    .style(text::secondary);

    // only the games whose icon is already known
    let preview = bank
        .games
        .iter()
        .filter_map(|id| state.icons.get(id))
        .take(PREVIEW)
        .map(|icon| game_icon(Some(icon), "", 32.0))
        .collect::<Row<'_, _>>()
        .spacing(4);

    let use_it = if bank.active {
        my_button()
            .label("In use")
            .icon(Icon::Check)
            .kind(MyButtonKind::Primary)
    } else {
        my_button()
            .label("Switch to")
            .icon(Icon::ArrowLeftRight)
            .on_press(Message::SwitchBank(bank.number))
    };

    my_card(
        row![
            star,
            column![title, details, preview]
                .spacing(5)
                .width(Length::Fill),
            my_button()
                .icon(Icon::Pencil)
                .on_press(Message::EditBank(Some(bank.number))),
            use_it,
        ]
        .spacing(10)
        .align_y(Alignment::Center),
    )
    .padding(10)
    .width(Length::Fill)
    .into()
}

pub fn banks(state: &AppState) -> Element<'_, Message> {
    if state.config.mount_point().is_none() {
        return no_drive();
    }
    let banks = &state.banks;

    let name = banks.new_name.trim();
    let create = my_button().label("New bank").icon(Icon::Plus);
    let create = if name.is_empty() {
        create
    } else {
        create.on_press(Message::CreateBank(name.to_owned()))
    };
    let mut input =
        text_input("Name of a new bank", &banks.new_name).on_input(Message::NewBankNameChanged);
    if !name.is_empty() {
        input = input.on_submit(Message::CreateBank(name.to_owned()));
    }

    // presets that aren't banks yet
    let presets = PRESETS
        .into_iter()
        .filter(|preset| !banks.list.iter().any(|b| b.name == *preset))
        .map(|preset| {
            my_button()
                .label(preset)
                .icon(Icon::Plus)
                .on_press(Message::CreateBank(preset.to_owned()))
                .into()
        })
        .collect::<Row<'_, _>>()
        .spacing(5)
        .wrap();

    let list = banks
        .list
        .iter()
        .map(|bank| bank_card(state, bank))
        .collect::<Column<'_, _>>()
        .spacing(6);

    column![
        text("Title banks").size(16),
        text("Each bank is its own \"Nintendo 3DS\" folder with its own games, saves and themes, so you can go past the 300-title limit. Works with 3DSBank on the console. A new bank starts empty and becomes the one in use.")
            .size(12),
        row![input, create].spacing(5),
        presets,
        scrollable(list.padding(padding::right(20))).height(Length::Fill),
    ]
    .spacing(10)
    .padding(10)
    .into()
}
