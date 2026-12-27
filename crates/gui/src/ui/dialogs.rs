// SPDX-FileCopyrightText: 2026 Manuel Quarneti <mq1@ik.me>
// SPDX-License-Identifier: GPL-3.0-only

use crate::message::Message;
use iced::Task;
use rfd::AsyncFileDialog;
use std::path::PathBuf;

struct Filter<'a> {
    name: &'a str,
    extensions: &'a [&'a str],
}

pub fn make_pick_themes_dialog_task(base: AsyncFileDialog) -> Task<Message> {
    Task::future(
        base.set_title("Select theme zips")
            .add_filter("3DS theme", &["zip", "ZIP"])
            .pick_files(),
    )
    .map(|files| match files {
        Some(files) => Message::AddThemeFiles(files.into_iter().map(PathBuf::from).collect()),
        None => Message::NoOp,
    })
}

pub fn init_file_dialog_task() -> Task<AsyncFileDialog> {
    iced::window::oldest()
        .and_then(|id| iced::window::run(id, |w| rfd::AsyncFileDialog::new().set_parent(w)))
}

async fn pick_folder(base: AsyncFileDialog, title: &'static str) -> Option<PathBuf> {
    base.set_title(title).pick_folder().await.map(PathBuf::from)
}

async fn pick_files(
    base: AsyncFileDialog,
    title: &'static str,
    filter: Filter<'static>,
) -> Vec<PathBuf> {
    base.set_title(title)
        .add_filter(filter.name, filter.extensions)
        .pick_files()
        .await
        .into_iter()
        .flatten()
        .map(PathBuf::from)
        .collect()
}

pub fn make_pick_mount_point_dialog_task(base: AsyncFileDialog) -> Task<Message> {
    Task::perform(
        pick_folder(base, "Select Drive/Mount Point"),
        |res| match res {
            Some(path) => Message::MountPointPicked(path),
            None => Message::NoOp,
        },
    )
}

pub fn make_pick_3ds_games_dialog_task(base: AsyncFileDialog) -> Task<Message> {
    const FILTER: Filter<'static> = Filter {
        name: "Game, app or archive",
        extensions: &["3ds", "cci", "cia", "nds", "3DS", "CCI", "CIA", "NDS", "3dsx", "zip", "7z", "rar", "3DSX", "ZIP", "7Z", "RAR"],
    };

    Task::perform(
        pick_files(base, "Select game(s) to copy to the SD card", FILTER),
        |paths| {
            if paths.is_empty() {
                Message::NoOp
            } else {
                Message::AddGameFiles(paths)
            }
        },
    )
}
