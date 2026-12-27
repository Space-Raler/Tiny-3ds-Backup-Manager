// SPDX-FileCopyrightText: 2026 Manuel Quarneti <mq1@ik.me>
// SPDX-License-Identifier: GPL-3.0-only

use crate::{
    message::Message,
    notifications::notification_list::NotificationList,
    ui::{pages::Page, theme},
};
use backup_core::{
    cfw::{Method, SdReport},
    config::{Config, contents::ThemePreference},
    drive_info::DriveInfoState,
    gamebrew::{Details, Entry},
};
use iced::{Subscription, Task, Theme};
use std::path::PathBuf;
use std::{collections::HashMap, path::Path, sync::Arc};

#[derive(Default)]
pub struct CfwState {
    pub report: Option<SdReport>,
    /// Set when the user prefers an alternative to the guide's first pick
    pub method: Option<Method>,
    pub busy: bool,
    /// Selected values of the version dropdowns
    pub version: [Option<String>; 6],
    /// Current page of the install walkthrough, when it is open
    pub step: Option<usize>,
    pub finalize_step: Option<usize>,
    /// Which walkthrough to open when the running download succeeds
    pub downloading_finalize: bool,
}

#[derive(Default)]
pub enum GamebrewList {
    #[default]
    NotLoaded,
    Loading,
    Loaded(Arc<[Entry]>),
    Errored(String),
}

#[derive(Default)]
pub struct GamebrewState {
    pub list: GamebrewList,
    pub search: String,
    pub page: usize,
    /// by entry slug
    pub details: HashMap<String, Details>,
    pub installing: bool,
    /// slug of the entry waiting for the user to pick .3dsx or .cia
    pub choice: Option<String>,
    pub icons_task: Option<iced::task::Handle>,
}

pub const GAMEBREW_PAGE_SIZE: usize = 24;

impl AppState {
    /// Folder on this computer laid out like the SD card
    pub fn pc_folder(&self) -> PathBuf {
        self.data_dir.join("pc-downloads")
    }

    /// Where a download goes, `None` if it is set to the SD card and there is none
    pub fn download_root(&self, to_pc: bool) -> Option<PathBuf> {
        if to_pc {
            Some(self.pc_folder())
        } else {
            self.config.mount_point().map(Path::to_path_buf)
        }
    }
}

impl GamebrewState {
    pub fn matching(&self) -> Vec<&Entry> {
        let GamebrewList::Loaded(entries) = &self.list else {
            return Vec::new();
        };
        entries
            .iter()
            .filter(|e| e.matches_search(&self.search))
            .collect()
    }
}

#[derive(Default)]
pub struct ThemesState {
    pub page: backup_core::themes::Page,
    /// preview images by theme id
    pub previews: HashMap<String, std::path::PathBuf>,
    pub search: String,
    pub sort: backup_core::themes::Sort,
    /// bumped on each request, so late answers are dropped
    pub request: u64,
    pub loading: bool,
    pub loaded: bool,
    pub error: Option<String>,
    pub installing: bool,
    /// Set while the installed themes are shown
    pub installed: Option<Vec<String>>,
    pub previews_task: Option<iced::task::Handle>,
}

#[derive(Default)]
pub struct BanksState {
    pub list: Vec<backup_core::banks::Bank>,
    pub new_name: String,
    /// bank being renamed and the text typed so far
    pub editing: Option<(u8, String)>,
}

/// What the backup settings are asking "are you sure?" about
#[derive(Debug, Clone, Copy)]
pub enum BackupQuestion {
    Delete,
    TurnOff,
}

/// Loaded icons, by title ID or file path
pub type Icons = HashMap<String, (backup_core::icons::Icon, iced::widget::image::Handle)>;

#[derive(Default)]
pub struct CustomInstallState {
    pub status: backup_core::custom_install::Status,
    pub finalizer: Option<backup_core::custom_install::FinalizeStatus>,
    pub setting_up: bool,
}

pub struct AppState {
    /// step of the key dump guide in Settings, `None` when closed
    pub key_guide_step: Option<usize>,
    /// the repair warning is showing
    pub confirm_repair: bool,
    /// the Custom Install section in Settings is expanded
    pub custom_install_open: bool,
    /// archives waiting for a password
    pub locked_archives: Vec<std::path::PathBuf>,
    pub archive_password: String,
    pub config: Config,
    pub data_dir: &'static Path,
    pub notifications: NotificationList,
    pub drive: DriveInfoState,
    pub games3ds: Vec<backup_core::games3ds::Game3ds>,
    pub icons: Icons,
    pub banks: BanksState,
    pub backup_question: Option<BackupQuestion>,
    pub backup_count: usize,
    /// game waiting for confirmation, and whether to delete its save
    pub uninstall: Option<(String, bool)>,
    pub games_busy: bool,
    pub games_search: String,
    pub sd_detection_pending: bool,
    /// names of installed titles read with the console's keys, by title ID
    pub title_names: HashMap<String, String>,
    /// what is being copied and how far it is
    pub games_progress: Option<String>,
    pub current_page: Page,
    pub cfw: CfwState,
    pub gamebrew: GamebrewState,
    pub themes: ThemesState,
    pub custom_install: CustomInstallState,
}

impl AppState {
    pub fn boot(data_dir: &'static Path) -> impl Fn() -> (Self, Task<Message>) {
        move || {
            let config = Config::load(data_dir);
            let custom_install_status = backup_core::custom_install::status(data_dir);
            let finalizer_status = config
                .mount_point()
                .map(backup_core::custom_install::finalize_status);

            let state = Self {
                key_guide_step: None,
                confirm_repair: false,
                custom_install_open: false,
                locked_archives: Vec::new(),
                archive_password: String::new(),
                data_dir,
                config,
                notifications: NotificationList::new(data_dir),
                drive: DriveInfoState::Loading,
                games3ds: Vec::new(),
                icons: HashMap::new(),
                banks: BanksState::default(),
                uninstall: None,
                backup_question: None,
                backup_count: 0,
                games_busy: false,
                games_search: String::new(),
                sd_detection_pending: false,
                title_names: HashMap::new(),
                games_progress: None,
                current_page: Page::Games,
                cfw: CfwState::default(),
                gamebrew: GamebrewState::default(),
                themes: ThemesState::default(),
                custom_install: CustomInstallState {
                    status: custom_install_status,
                    finalizer: finalizer_status,
                    setting_up: false,
                },
            };

            let task = state.init_task();

            (state, task)
        }
    }

    pub fn subscription(&self) -> Subscription<Message> {
        let events = iced::event::listen_with(|event, _status, _id| {
            if let iced::Event::Window(iced::window::Event::FileDropped(path)) = event {
                Some(Message::FileDropped(path))
            } else {
                None
            }
        });
        if self.config.auto_detect_sd() {
            Subscription::batch([
                events,
                iced::time::every(std::time::Duration::from_secs(3)).map(|_| Message::AutoDetectSd),
            ])
        } else {
            events
        }
    }

    pub fn theme(&self) -> Option<Theme> {
        match self.config.theme_preference() {
            ThemePreference::System => theme::system(),
            ThemePreference::Light => Some(theme::light()),
            ThemePreference::Dark => Some(theme::dark()),
        }
    }
}
