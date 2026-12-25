// SPDX-License-Identifier: GPL-3.0-only

use crate::{
    message::Message,
    state::AppState,
    ui::{
        components::{my_button::my_button, my_card::my_card},
        pages::no_drive::no_drive,
    },
};
use backup_core::config::contents::ConversionFormat;
use iced::{
    Alignment, Element, Length, padding,
    widget::{Column, checkbox, column, row, scrollable, space, text},
};
use lucide_icons::Icon;

fn custom_install_box(state: &AppState) -> Element<'_, Message> {
    let ci = &state.custom_install;
    let mark = |ok: bool| if ok { "found" } else { "missing" };
    let status = format!(
        "boot9.bin: {}  ·  movable.sed: {}  ·  tool: {}",
        mark(ci.status.boot9),
        mark(ci.status.movable),
        if ci.setting_up {
            "setting up..."
        } else if ci.status.tool {
            "ready"
        } else {
            "not set up"
        }
    );
    let computer_status = if ci.status.ready() {
        "✓ Computer setup is ready"
    } else {
        "✗ Computer setup needs the key files and/or tool"
    };
    let sd_status = match &ci.finalizer {
        Some(status) if status.finalizer_valid => "✓ Valid custom-install finalizer found in /3ds",
        Some(_) => "✗ custom-install-finalize.3dsx is missing or invalid in /3ds",
        None => "Select an SD card to check its finalizer",
    };
    let setup = my_button()
        .label(if ci.setting_up {
            "Setting up..."
        } else if ci.status.tool {
            "Install finalizer"
        } else {
            "Set up + add finalizer"
        })
        .icon(Icon::Download);
    let setup = if ci.setting_up {
        setup
    } else {
        setup.on_press(Message::SetUpCustomInstall)
    };

    my_card(
        row![
            column![
                checkbox(state.config.direct_cia_install())
                    .label("Install .cia files straight to the console (custom-install)")
                    .on_toggle(Message::ToggleDirectInstall),
                text(status).size(12),
                text(computer_status).size(12),
                text(sd_status).size(12),
                text("This button also adds custom-install-finalize.3dsx to /3ds on the selected SD card.").size(12),
                (!ci.status.ready()).then_some(
                    text("Existing .cia files go to /cias until setup is ready. Converted CIA files stay on this computer.").size(12)
                ),
            ]
            .spacing(4)
            .width(Length::Fill),
            my_button()
                .label("Key files folder")
                .icon(Icon::FolderOpen)
                .on_press(Message::OpenCustomInstallFolder),
            setup,
            my_button()
                .label("Check setup")
                .icon(Icon::RefreshCw)
                .on_press(Message::CheckCustomInstall),
        ]
        .spacing(10)
        .align_y(Alignment::Center),
    )
    .into()
}

pub fn games(state: &AppState) -> Element<'_, Message> {
    if state.config.mount_point().is_none() {
        return no_drive();
    }

    let header = row![
        text!("{} 3DS game(s) on this SD card", state.games3ds.len()).size(16),
        space::horizontal(),
        state
            .games_busy
            .then(|| { text(state.games_progress.as_deref().unwrap_or("Working...")) }),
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

    let list = state
        .games3ds
        .iter()
        .map(|game| {
            let mib = game.size as f64 / (1024.0 * 1024.0);
            let format = state.config.conversion_format();
            let button = game.path.as_ref().and_then(|path| {
                let ext = path.extension()?.to_str()?;
                // only offer files that aren't in the default format already
                (!ext.eq_ignore_ascii_case(format.extension())).then(|| {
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
            my_card(
                row![
                    column![
                        text(&game.name),
                        text!("{}  ·  {mib:.0} MiB", game.info).size(12),
                    ]
                    .width(Length::Fill),
                    button,
                ]
                .align_y(Alignment::Center),
            )
            .into()
        })
        .collect::<Column<'_, _>>()
        .spacing(6);

    let empty = state.games3ds.is_empty().then_some(text(
        "No games found. Checked installed titles and .3ds, .cci and .cia files.",
    ));

    column![
        header,
        custom_install_box(state),
        empty,
        scrollable(list.padding(padding::right(20))).height(Length::Fill)
    ]
    .spacing(10)
    .padding(10)
    .into()
}
