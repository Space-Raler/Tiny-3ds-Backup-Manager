// SPDX-FileCopyrightText: 2026 Manuel Quarneti <mq1@ik.me>
// SPDX-License-Identifier: GPL-3.0-only

use crate::{
    config::{message::ConfigMessage, update::update_config},
    message::Message,
    notifications::notification::Notification,
    state::{AppState, GAMEBREW_PAGE_SIZE, GamebrewList},
    ui::pages::Page,
};
use iced::Task;
use smol::{channel::unbounded, unblock};
use std::{
    path::{Path, PathBuf},
    sync::Arc,
};
use backup_core::{
    cfw::{self, Method, Model, SystemVersion},
    config::Config,
    drive_info::DriveInfoState,
    gamebrew::{self, Entry},
};

impl AppState {
    pub fn init_task(&self) -> Task<Message> {
        let data_dir = self.data_dir;

        Task::perform(unblock(move || Config::load(data_dir)), Message::GotConfig)
    }

    pub fn get_drive_info_task(&mut self) -> Task<Message> {
        let Some(mount_point) = self.config.mount_point() else {
            return Task::none();
        };

        let mount_point = <Box<Path>>::from(mount_point);
        self.drive = DriveInfoState::Loading;

        Task::perform(
            unblock(move || DriveInfoState::load(&mount_point)),
            Message::GotDrive,
        )
    }

    /// Opens mset9.py from the SD card in a terminal, where you answer its prompts
    pub fn run_mset9(&self) -> Result<(), String> {
        let script = self
            .config
            .mount_point()
            .map(|sd| sd.join("mset9.py"))
            .filter(|p| p.is_file())
            .ok_or("mset9.py is not on the SD card. Download the files first")?;
        std::process::Command::new("x-terminal-emulator")
            .args(["-e", "sh", "-c"])
            .arg(r#"python3 "$1"; echo; echo "Press Enter to close"; read _"#)
            .arg("sh")
            .arg(script)
            // keeps the terminal from holding the SD card busy
            .current_dir("/")
            .spawn()
            .map_err(|e| format!("Could not open a terminal: {e}"))?;
        Ok(())
    }

    pub fn refresh_sd_report(&mut self) {
        self.cfw.report = self.config.mount_point().map(cfw::detect);
    }

    /// `None` installs the finalize files
    pub fn install_cfw_task(
        &mut self,
        method: Option<(Method, Model, SystemVersion)>,
    ) -> Task<Message> {
        let Some(mount_point) = self.config.mount_point() else {
            return Task::none();
        };
        if self.cfw.busy {
            return Task::none();
        }
        self.cfw.busy = true;
        let mount_point = <Box<Path>>::from(mount_point);

        Task::batch([
            update_config(&mut self.config, ConfigMessage::Write).map(Message::Config),
            Task::perform(
                unblock(move || {
                    match method {
                        Some((method, model, version)) => {
                            cfw::install_method_files(&mount_point, method, model, version)
                        }
                        None => cfw::install_finalize_files(&mount_point),
                    }
                    .map_err(|e| format!("{e:#}"))
                }),
                Message::CfwFilesDone,
            ),
        ])
    }

    pub fn add_themes_task(&mut self, paths: Vec<PathBuf>) -> Task<Message> {
        let Some(mount_point) = self.config.mount_point() else {
            return Task::none();
        };
        let mount_point = <Box<Path>>::from(mount_point);

        Task::perform(
            unblock(move || {
                paths
                    .iter()
                    .map(|p| backup_core::themes::add(&mount_point, p).map_err(|e| format!("{e:#}")))
                    .collect()
            }),
            Message::ThemesAdded,
        )
    }

    pub fn show_installed_themes(&mut self) {
        self.themes.installed = self.config.mount_point().map(backup_core::themes::installed);
    }

    /// Rereads the card, if the installed themes are on screen
    pub fn refresh_installed_themes(&mut self) {
        if self.themes.installed.is_some() {
            self.show_installed_themes();
        }
    }

    /// `page` starts at 1
    pub fn load_themes_task(&mut self, page: usize) -> Task<Message> {
        self.themes.installed = None;
        self.themes.request += 1;
        self.themes.loading = true;
        self.themes.error = None;
        let (request, sort) = (self.themes.request, self.themes.sort);
        let search = self.themes.search.clone();

        Task::perform(
            unblock(move || {
                backup_core::themes::fetch_page(page, &search, sort).map_err(|e| format!("{e:#}"))
            }),
            move |res| Message::GotThemes(request, res),
        )
    }

    /// Fetches the previews of the visible page, one at a time
    pub fn theme_previews_task(&mut self) -> Task<Message> {
        if let Some(handle) = self.themes.previews_task.take() {
            handle.abort();
        }
        let wanted = self.themes.page.themes.clone();
        let data_dir = self.data_dir;

        let (tx, rx) = unbounded();
        std::thread::spawn(move || {
            for theme in wanted {
                if tx.is_closed() {
                    break;
                }
                if let Some(path) = backup_core::themes::preview(data_dir, &theme) {
                    let _ = tx.try_send((theme.id, path));
                }
            }
        });

        let (task, handle) = Task::stream(rx)
            .map(|(id, path)| Message::GotThemePreview(id, path))
            .abortable();
        self.themes.previews_task = Some(handle);
        task
    }

    pub fn install_theme_task(&mut self, theme: backup_core::themes::Theme) -> Task<Message> {
        let Some(mount_point) = self.config.mount_point() else {
            return Task::none();
        };
        self.themes.installing = true;
        let mount_point = <Box<Path>>::from(mount_point);

        Task::perform(
            unblock(move || {
                backup_core::themes::install(&mount_point, &theme).map_err(|e| format!("{e:#}"))
            }),
            Message::ThemeInstalled,
        )
    }

    pub fn set_up_custom_install_task(&mut self) -> Task<Message> {
        if self.custom_install.setting_up {
            return Task::none();
        }
        self.custom_install.setting_up = true;
        self.notifications.push(Notification::info(
            "Setting up custom-install, this can take a few minutes",
        ));
        let data_dir = self.data_dir;

        Task::perform(
            unblock(move || {
                backup_core::custom_install::setup(data_dir).map_err(|e| format!("{e:#}"))
            }),
            Message::CustomInstallSetUp,
        )
    }

    pub fn refresh_custom_install(&mut self) {
        self.custom_install.status = backup_core::custom_install::status(self.data_dir);
    }

    pub fn load_gamebrew_task(&mut self, force_refresh: bool) -> Task<Message> {
        self.gamebrew.list = GamebrewList::Loading;
        let data_dir = self.data_dir;

        Task::perform(
            unblock(move || {
                gamebrew::load_list(data_dir, force_refresh)
                    .map(Arc::from)
                    .map_err(|e| format!("{e:#}"))
            }),
            Message::GotGamebrew,
        )
    }

    /// Fetches icons for the visible page, one request at a time
    pub fn gamebrew_details_task(&mut self) -> Task<Message> {
        if let Some(handle) = self.gamebrew.icons_task.take() {
            handle.abort();
        }
        let wanted = self
            .gamebrew
            .matching()
            .into_iter()
            .skip(self.gamebrew.page * GAMEBREW_PAGE_SIZE)
            .take(GAMEBREW_PAGE_SIZE)
            .filter(|e| !self.gamebrew.details.contains_key(&e.slug()))
            .cloned()
            .collect::<Vec<_>>();
        let data_dir = self.data_dir;

        let (tx, rx) = unbounded();
        std::thread::spawn(move || {
            for entry in wanted {
                // the receiver is gone once the user moves to another page
                if tx.is_closed() {
                    break;
                }
                if let Ok(details) = gamebrew::load_details(data_dir, &entry) {
                    let _ = tx.try_send((entry.slug(), details));
                }
            }
        });

        let (task, handle) = Task::stream(rx)
            .map(|(slug, details)| Message::GotGamebrewDetails(slug, details))
            .abortable();
        self.gamebrew.icons_task = Some(handle);
        task
    }

    pub fn install_gamebrew_task(&mut self, entry: Entry) -> Task<Message> {
        let Some(mount_point) = self.config.mount_point() else {
            return Task::none();
        };
        let mount_point = <Box<Path>>::from(mount_point);
        // one SD card writer at a time
        if self.games_busy {
            return Task::none();
        }
        self.refresh_custom_install();
        let direct = self.config.direct_cia_install() && self.custom_install.status.ready();
        self.games_busy = true;
        self.gamebrew.installing = true;
        self.notifications
            .push(Notification::info(format!("Installing {}", entry.title)));
        let data_dir = self.data_dir;

        let (tx, rx) = unbounded();
        std::thread::spawn(move || {
            let result = gamebrew::install(data_dir, &mount_point, &entry, &mut |cia| {
                if !direct {
                    return Ok(false);
                }
                backup_core::custom_install::install(data_dir, &mount_point, cia, &mut |percent| {
                    let text = format!("Installing {}: {percent}%", entry.title);
                    let _ = tx.try_send(Message::GameProgress(text));
                })?;
                Ok(true)
            })
            .map_err(|e| format!("{e:#}"));
            let _ = tx.try_send(Message::GamebrewInstalled(result));
        });

        Task::stream(rx)
    }

    pub fn refresh_games_task(&mut self) -> Task<Message> {
        self.refresh_sd_report();
        self.scan_games();
        Task::batch([self.title_names_task(), self.get_drive_info_task()])
    }

    pub fn add_games_task(&mut self, paths: Vec<PathBuf>) -> Task<Message> {
        let Some(sd) = self.config.mount_point() else {
            return Task::none();
        };
        if self.games_busy {
            return Task::none();
        }
        let sd = <Box<Path>>::from(sd);
        self.refresh_custom_install();
        let direct = self.config.direct_cia_install() && self.custom_install.status.ready();
        let data_dir = self.data_dir;
        self.games_busy = true;

        let (tx, rx) = unbounded();
        std::thread::spawn(move || {
            let count = paths.len();
            let results = paths
                .iter()
                .enumerate()
                .map(|(i, p)| {
                    let name = p.file_name().unwrap_or_default().to_string_lossy();
                    let cia = p.extension().is_some_and(|e| e.eq_ignore_ascii_case("cia"));
                    let install = direct && cia;
                    let verb = if install { "Installing" } else { "Copying" };
                    let of = if count > 1 {
                        format!(" ({} of {count})", i + 1)
                    } else {
                        String::new()
                    };
                    let mut progress = |percent| {
                        let text = format!("{verb} {name}{of}: {percent}%");
                        let _ = tx.try_send(Message::GameProgress(text));
                    };
                    progress(0);
                    if install {
                        backup_core::custom_install::install(data_dir, &sd, p, &mut progress)
                    } else {
                        backup_core::games3ds::add(p, &sd, &mut progress)
                    }
                    .map_err(|e| format!("{e:#}"))
                })
                .collect();
            let _ = tx.try_send(Message::GameFilesDone(results));
        });

        Task::stream(rx)
    }

    pub fn convert_game_task(&mut self, path: PathBuf) -> Task<Message> {
        let Some(sd) = self.config.mount_point() else {
            return Task::none();
        };
        if self.games_busy {
            return Task::none();
        }
        let sd = <Box<Path>>::from(sd);
        let to_3ds = self.config.convert_to_3ds();
        self.games_busy = true;

        Task::perform(
            unblock(move || {
                vec![backup_core::games3ds::convert(&path, &sd, to_3ds).map_err(|e| format!("{e:#}"))]
            }),
            Message::GameFilesDone,
        )
    }

    pub fn scan_games(&mut self) {
        self.games3ds = self
            .config
            .mount_point()
            .map(backup_core::games3ds::scan)
            .unwrap_or_default();
        backup_core::games3ds::apply_names(&mut self.games3ds, &self.title_names);
    }

    /// Looks up the titles that still have no name, without blocking the window
    pub fn title_names_task(&mut self) -> Task<Message> {
        let unnamed = self.games3ds.iter().any(|g| !g.named);
        let Some(sd) = self.config.mount_point().filter(|_| unnamed) else {
            return Task::none();
        };
        let sd = <Box<Path>>::from(sd);
        let data_dir = self.data_dir;

        Task::perform(
            unblock(move || {
                backup_core::custom_install::title_names(data_dir, &sd).map_err(|e| format!("{e:#}"))
            }),
            Message::GotTitleNames,
        )
    }

    pub fn navigate_to_task(&mut self, page: Page) -> Task<Message> {
        self.current_page = page;

        if page == Page::Games {
            self.refresh_custom_install();
            self.scan_games();
            return self.title_names_task();
        }

        if page == Page::Themes {
            return if self.themes.loaded {
                self.theme_previews_task()
            } else {
                self.load_themes_task(1)
            };
        }

        if page == Page::Cfw {
            self.refresh_sd_report();
        }

        if page == Page::Gamebrew {
            return match self.gamebrew.list {
                GamebrewList::NotLoaded | GamebrewList::Errored(_) => {
                    self.load_gamebrew_task(false)
                }
                _ => self.gamebrew_details_task(),
            };
        }

        Task::none()
    }
}
