// SPDX-FileCopyrightText: 2026 Manuel Quarneti <mq1@ik.me>
// SPDX-License-Identifier: GPL-3.0-only

pub mod about;
pub mod banks;
pub mod cfw;
pub mod errored;
pub mod gamebrew;
pub mod games;
pub mod loading;
pub mod no_drive;
pub mod themes;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Page {
    Games,
    Banks,
    Settings,
    About,
    Cfw,
    Gamebrew,
    Themes,
}

impl Page {
    pub fn as_str(&self) -> &str {
        match self {
            Page::Games => "Games",
            Page::Banks => "Title Banks",
            Page::Settings => "Settings",
            Page::About => "About",
            Page::Cfw => "CFW Setup",
            Page::Gamebrew => "GameBrew 3DS",
            Page::Themes => "3DS Themes",
        }
    }
}
