// SPDX-FileCopyrightText: 2026 Manuel Quarneti <mq1@ik.me>
// SPDX-License-Identifier: GPL-3.0-only

use crate::{
    config::{message::ConfigMessage, update::update_config},
    message::Message,
    notifications::notification::Notification,
    state::{AppState, GAMEBREW_PAGE_SIZE, GamebrewList},
    ui::pages::Page,
};
use backup_core::{
    cfw::{self, Method, Model, SystemVersion},
    config::{Config, contents::ConversionFormat},
    drive_info::DriveInfoState,
    gamebrew::{self, Entry, Format, Outcome},
};
use iced::Task;
use smol::{
    channel::{Sender, unbounded},
    unblock,
};
use std::{
    fs,
    path::{Path, PathBuf},
    sync::Arc,
    time::{SystemTime, UNIX_EPOCH},
};

/// Installed titles go by ID, files by path
pub fn icon_key(game: &backup_core::games3ds::Game3ds) -> Option<String> {
    match &game.path {
        Some(path) => Some(path.to_string_lossy().into_owned()),
        None => game.title_id.clone(),
    }
}

fn create_conversion_staging(data_dir: &Path) -> Result<PathBuf, String> {
    let root = data_dir.join("conversion-staging");
    fs::create_dir_all(&root)
        .map_err(|e| format!("Could not create local conversion folder: {e}"))?;
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|e| format!("Could not read system time: {e}"))?
        .as_nanos();
    for suffix in 0..100u8 {
        let path = root.join(format!("{}-{stamp}-{suffix}", std::process::id()));
        match fs::create_dir(&path) {
            Ok(()) => return Ok(path),
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(error) => return Err(format!("Could not create {}: {error}", path.display())),
        }
    }
    Err("Could not create a unique local conversion folder".into())
}

#[allow(clippy::too_many_arguments)]
fn convert_game_file(
    src: &Path,
    sd: &Path,
    target: ConversionFormat,
    custom_install_selected: bool,
    custom_install_ready: bool,
    data_dir: &Path,
    tx: &Sender<Message>,
    label: &str,
) -> Result<String, String> {
    let stage_dir = if target == ConversionFormat::Cia && custom_install_selected {
        Some(create_conversion_staging(data_dir)?)
    } else {
        None
    };
    let output_root = stage_dir.as_deref().unwrap_or(sd);
    let progress_tx = tx.clone();
    // the converter can be quiet for a while before its first percentage
    let _ = tx.try_send(Message::GameProgress(format!("Converting {label}: 0%")));
    let converted = match backup_core::games3ds::convert(src, output_root, target, &mut |percent| {
        let _ = progress_tx.try_send(Message::GameProgress(format!(
            "Converting {label}: {percent}%"
        )));
    }) {
        Ok(converted) => converted,
        Err(error) => {
            if let Some(stage_dir) = &stage_dir {
                let _ = fs::remove_dir_all(stage_dir);
            }
            return Err(format!("{error:#}"));
        }
    };

    if let Some(stage_dir) = stage_dir {
        if !custom_install_ready {
            return Err(format!(
                "Converted CIA kept on this computer at {}. Custom-install is selected but is not ready; finish setting it up before installing",
                converted.display()
            ));
        }

        let install_tx = tx.clone();
        let installed =
            backup_core::custom_install::install(data_dir, sd, &converted, &mut |percent| {
                let _ = install_tx.try_send(Message::GameProgress(format!(
                    "Installing converted {label}: {percent}%"
                )));
            });
        let message = match installed {
            Ok(message) => message,
            Err(error) => {
                return Err(format!(
                    "{error:#}. The converted CIA was kept on this computer at {}",
                    converted.display()
                ));
            }
        };

        if let Err(error) = fs::remove_file(&converted) {
            return Ok(format!(
                "{message}. Installation succeeded, but the temporary converted CIA could not be deleted at {}: {error}",
                converted.display()
            ));
        }
        if let Err(error) = fs::remove_dir_all(&stage_dir) {
            return Ok(format!(
                "{message}. Installation succeeded and the CIA was deleted, but temporary folder cleanup failed: {error}"
            ));
        }
        Ok(format!("{message}. Temporary converted CIA deleted"))
    } else {
        Ok(format!("Converted to {}", converted.display()))
    }
}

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
        let sd = self
            .config
            .mount_point()
            .ok_or("Select the SD card first")?;
        backup_core::mset9::run(sd, self.data_dir).map_err(|e| format!("{e:#}"))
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
                    .map(|p| {
                        backup_core::themes::add(&mount_point, p).map_err(|e| format!("{e:#}"))
                    })
                    .collect()
            }),
            Message::ThemesAdded,
        )
    }

    pub fn show_installed_themes(&mut self) {
        self.themes.installed = self
            .config
            .mount_point()
            .map(backup_core::themes::installed);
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
        let to_pc = self.config.themes_to_pc();
        let Some(root) = self.download_root(to_pc) else {
            return Task::none();
        };
        self.themes.installing = true;

        Task::perform(
            unblock(move || {
                backup_core::themes::install(&root, &theme)
                    .map(|msg| {
                        if to_pc {
                            format!("{msg}. Saved on this computer in {}", root.display())
                        } else {
                            msg
                        }
                    })
                    .map_err(|e| format!("{e:#}"))
            }),
            Message::ThemeInstalled,
        )
    }

    pub fn set_up_custom_install_task(&mut self) -> Task<Message> {
        if self.custom_install.setting_up {
            return Task::none();
        }
        let Some(sd) = self.config.mount_point() else {
            self.notifications
                .push(Notification::error("Select the 3DS SD card first"));
            return Task::none();
        };
        let sd = <Box<Path>>::from(sd);
        let setup_needed = !self.custom_install.status.tool;
        self.custom_install.setting_up = true;
        self.notifications.push(Notification::info(if setup_needed {
            "Setting up custom-install and installing its finalizer; this can take a few minutes"
        } else {
            "Installing custom-install-finalize.3dsx to the SD card"
        }));
        let data_dir = self.data_dir;

        Task::perform(
            unblock(move || {
                let setup = if setup_needed {
                    backup_core::custom_install::setup(data_dir)
                } else {
                    Ok("custom-install is already set up".to_string())
                };
                let finalizer = backup_core::custom_install::install_finalize(&sd);
                match (setup, finalizer) {
                    (Ok(setup), Ok(finalizer)) => Ok(format!(
                        "{setup}. {finalizer}. Run it from Homebrew Launcher after installing titles."
                    )),
                    (Err(setup_error), Ok(finalizer)) => Err(format!(
                        "{finalizer}, but custom-install setup failed: {setup_error:#}"
                    )),
                    (Ok(setup), Err(finalizer_error)) => Err(format!(
                        "{setup}, but installing the finalizer failed: {finalizer_error:#}"
                    )),
                    (Err(setup_error), Err(finalizer_error)) => Err(format!(
                        "Custom-install setup failed: {setup_error:#}; installing the finalizer also failed: {finalizer_error:#}"
                    )),
                }
            }),
            Message::CustomInstallSetUp,
        )
    }

    pub fn refresh_custom_install(&mut self) {
        self.custom_install.status = backup_core::custom_install::status(self.data_dir);
        self.custom_install.finalizer = self
            .config
            .mount_point()
            .map(backup_core::custom_install::finalize_status);
    }

    pub fn auto_detect_sd_task(&mut self) -> Task<Message> {
        if !self.config.auto_detect_sd() || self.sd_detection_pending {
            return Task::none();
        }
        self.sd_detection_pending = true;
        Task::perform(
            unblock(backup_core::drive_info::detect_3ds_sds),
            Message::DetectedSdCards,
        )
    }

    pub fn detected_sd_cards_task(
        &mut self,
        cards: Vec<backup_core::drive_info::DetectedSd>,
    ) -> Task<Message> {
        self.sd_detection_pending = false;
        if !self.config.auto_detect_sd() {
            return Task::none();
        }
        if self.games_busy
            || self.cfw.busy
            || self.themes.installing
            || self.custom_install.setting_up
        {
            return Task::none();
        }

        let remembered = self.config.remembered_sd_identity().map(str::to_owned);
        let current = self.config.mount_point().map(Path::to_path_buf);
        let active_identity = current
            .as_deref()
            .and_then(backup_core::drive_info::sd_identity);

        let selected = if let Some(identity) = remembered.as_deref().or(active_identity.as_deref())
        {
            cards.iter().find(|card| card.identity == identity).cloned()
        } else if cards.len() == 1 {
            cards.into_iter().next()
        } else {
            None
        };

        if let Some(card) = selected {
            let same_mount = current.as_deref() == Some(card.mount_point.as_path());
            let same_identity = remembered.as_deref() == Some(card.identity.as_str());
            if same_mount && same_identity {
                self.drive = DriveInfoState::load(&card.mount_point);
                self.refresh_custom_install();
                return Task::none();
            }

            self.themes.installed = None;
            self.title_names.clear();
            let mount_task = update_config(
                &mut self.config,
                ConfigMessage::SetMountPoint(card.mount_point.clone(), Some(card.identity)),
            )
            .map(Message::Config);
            return Task::batch([mount_task, self.refresh_games_task()]);
        }

        // Never silently switch to a different card when the remembered one is
        // absent. Clear a stale or mismatched selection and wait for its return.
        let current_is_expected = current.as_deref().is_some_and(|path| {
            path.is_dir()
                && remembered
                    .as_deref()
                    .is_none_or(|identity| active_identity.as_deref() == Some(identity))
        });
        if current.is_some() && !current_is_expected {
            self.themes.installed = None;
            self.title_names.clear();
            self.games3ds.clear();
            self.drive = DriveInfoState::Loading;
            self.custom_install.finalizer = None;
            update_config(&mut self.config, ConfigMessage::ClearMountPoint).map(Message::Config)
        } else {
            Task::none()
        }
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

    pub fn install_gamebrew_task(&mut self, entry: Entry, format: Option<Format>) -> Task<Message> {
        let to_pc = self.config.homebrew_to_pc();
        let Some(root) = self.download_root(to_pc) else {
            return Task::none();
        };
        let mount_point = root.into_boxed_path();
        // one SD card writer at a time
        if self.games_busy {
            return Task::none();
        }
        self.refresh_custom_install();
        let direct =
            !to_pc && self.config.direct_cia_install() && self.custom_install.status.ready();
        self.games_busy = true;
        self.gamebrew.installing = true;
        self.gamebrew.choice = None;
        self.notifications
            .push(Notification::info(format!("Installing {}", entry.title)));
        let data_dir = self.data_dir;

        let (tx, rx) = unbounded();
        std::thread::spawn(move || {
            let result = gamebrew::install(data_dir, &mount_point, &entry, format, &mut |cia| {
                if !direct {
                    return Ok(false);
                }
                backup_core::custom_install::install(
                    data_dir,
                    &mount_point,
                    cia,
                    &mut |percent| {
                        let text = format!("Installing {}: {percent}%", entry.title);
                        let _ = tx.try_send(Message::GameProgress(text));
                    },
                )?;
                Ok(true)
            })
            .map(|outcome| match outcome {
                Outcome::Installed(msg) if to_pc => Outcome::Installed(format!(
                    "{msg}. Saved on this computer in {}",
                    mount_point.display()
                )),
                other => other,
            })
            .map_err(|e| format!("{e:#}"));
            let _ = tx.try_send(Message::GamebrewInstalled(result));
        });

        Task::stream(rx)
    }

    pub fn repair_sd_task(&mut self) -> Task<Message> {
        self.confirm_repair = false;
        // never repair while something is writing to the card
        if self.games_busy || self.themes.installing {
            self.notifications
                .push(Notification::error("Wait for the current task to finish"));
            return Task::none();
        }
        let Some(sd) = self.config.mount_point() else {
            return Task::none();
        };
        let sd = <Box<Path>>::from(sd);
        self.games_busy = true;
        self.notifications.push(Notification::info(
            "Repairing the SD card, do not unplug it",
        ));

        Task::perform(
            unblock(move || backup_core::repair::repair(&sd).map_err(|e| format!("{e:#}"))),
            Message::SdRepaired,
        )
    }

    pub fn refresh_games_task(&mut self) -> Task<Message> {
        self.uninstall = None;
        self.refresh_custom_install();
        self.refresh_sd_report();
        self.scan_games();
        if self.current_page == Page::Banks {
            self.refresh_banks();
        }
        Task::batch([self.title_names_task(), self.get_drive_info_task()])
    }

    pub fn check_games_task(&mut self) -> Task<Message> {
        let Some(sd) = self.config.mount_point().filter(|_| !self.games_busy) else {
            return Task::none();
        };
        let sd = <Box<Path>>::from(sd);
        let data_dir = self.data_dir;
        self.games_busy = true;
        self.notifications.push(Notification::info(
            "Checking games, this can take a long time. Do not unplug the SD card",
        ));
        Task::perform(
            unblock(move || {
                backup_core::custom_install::check_games(data_dir, &sd)
                    .map_err(|e| format!("{e:#}"))
            }),
            Message::GamesChecked,
        )
    }

    pub fn add_games_task(&mut self, paths: Vec<PathBuf>) -> Task<Message> {
        self.add_games_with_password(paths, None)
    }

    pub fn add_games_with_password(
        &mut self,
        paths: Vec<PathBuf>,
        password: Option<String>,
    ) -> Task<Message> {
        let Some(sd) = self.config.mount_point() else {
            return Task::none();
        };
        if self.games_busy {
            return Task::none();
        }
        let sd = <Box<Path>>::from(sd);
        self.refresh_custom_install();
        let custom_install_selected = self.config.direct_cia_install();
        let custom_install_ready = self.custom_install.status.ready();
        let direct = custom_install_selected && custom_install_ready;
        let auto_convert = self.config.auto_convert();
        let target = self.config.conversion_format();
        let data_dir = self.data_dir;
        self.games_busy = true;

        let (tx, rx) = unbounded();
        std::thread::spawn(move || {
            // extracted files are deleted when this is dropped
            let mut temporary = Vec::new();
            let mut files = Vec::new();
            let mut errors = Vec::new();
            for path in paths {
                if !backup_core::archives::is_archive(&path) {
                    files.push(path);
                    continue;
                }
                let name = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
                let _ = tx.try_send(Message::GameProgress(format!("Extracting {name}...")));
                let extracted = backup_core::archives::extract(
                    data_dir,
                    &path,
                    password.as_deref(),
                    &mut |percent| {
                        let text = format!("Extracting {name}: {percent}%");
                        let _ = tx.try_send(Message::GameProgress(text));
                    },
                );
                match extracted {
                    Ok(Some((dir, found))) => {
                        temporary.push(dir);
                        files.extend(found);
                    }
                    Ok(None) => {
                        if password.is_some() {
                            errors.push(Err("Wrong password, try again".to_string()));
                        }
                        let _ = tx.try_send(Message::ArchiveLocked(path));
                    }
                    Err(e) => errors.push(Err(format!("{e:#}"))),
                }
            }
            let count = files.len();
            let mut results: Vec<Result<String, String>> = files
                .iter()
                .enumerate()
                .map(|(i, p)| {
                    let name = p.file_name().unwrap_or_default().to_string_lossy();
                    let ext = p
                        .extension()
                        .unwrap_or_default()
                        .to_string_lossy()
                        .to_ascii_lowercase();
                    // DS games are only ever copied
                    let should_convert =
                        auto_convert && ext != "nds" && ext != "3dsx" && ext != target.extension();
                    let of = if count > 1 {
                        format!(" ({} of {count})", i + 1)
                    } else {
                        String::new()
                    };
                    let label = format!("{name}{of}");
                    let progress_tx = tx.clone();
                    let progress = |verb: &str, percent| {
                        let text = format!("{verb} {label}: {percent}%");
                        let _ = progress_tx.try_send(Message::GameProgress(text));
                    };
                    if should_convert {
                        convert_game_file(
                            p,
                            &sd,
                            target,
                            custom_install_selected,
                            custom_install_ready,
                            data_dir,
                            &tx,
                            &label,
                        )
                    } else if direct && ext == "cia" {
                        progress("Installing", 0);
                        backup_core::custom_install::install(data_dir, &sd, p, &mut |percent| {
                            progress("Installing", percent)
                        })
                        .map_err(|e| format!("{e:#}"))
                    } else {
                        progress("Copying", 0);
                        backup_core::games3ds::add(p, &sd, &mut |percent| {
                            progress("Copying", percent)
                        })
                        .map_err(|e| format!("{e:#}"))
                    }
                })
                .collect();
            results.extend(errors);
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
        self.refresh_custom_install();
        let target = self.config.conversion_format();
        let custom_install_selected =
            target == ConversionFormat::Cia && self.config.direct_cia_install();
        let custom_install_ready = self.custom_install.status.ready();
        let data_dir = self.data_dir;
        self.games_busy = true;

        let (tx, rx) = unbounded();
        std::thread::spawn(move || {
            let filename = path.file_name().unwrap_or_default().to_string_lossy();
            let result = convert_game_file(
                &path,
                &sd,
                target,
                custom_install_selected,
                custom_install_ready,
                data_dir,
                &tx,
                &filename,
            );
            let _ = tx.try_send(Message::GameFilesDone(vec![result]));
        });

        Task::stream(rx)
    }

    pub fn scan_games(&mut self) {
        self.games3ds = self
            .config
            .mount_point()
            .map(backup_core::games3ds::scan)
            .unwrap_or_default();
        backup_core::games3ds::apply_names(&mut self.games3ds, &self.title_names);
        self.load_icons();
    }

    fn add_icon(&mut self, key: String, icon: backup_core::icons::Icon) {
        // a new handle is uploaded again, so keep the one for the same picture
        if self.icons.get(&key).is_none_or(|(old, _)| *old != icon) {
            let handle = iced::widget::image::Handle::from_rgba(
                icon.size,
                icon.size,
                backup_core::icons::rounded(&icon),
            );
            self.icons.insert(key, (icon, handle));
        }
    }

    pub fn load_icons(&mut self) {
        let found: Vec<_> = self
            .games3ds
            .iter()
            .filter_map(|game| {
                let icon = backup_core::games3ds::icon(self.data_dir, game)?;
                Some((icon_key(game)?, icon))
            })
            .collect();
        for (key, icon) in found {
            self.add_icon(key, icon);
        }
    }

    pub fn refresh_banks(&mut self) {
        self.banks.list = self
            .config
            .mount_point()
            .map(backup_core::banks::list)
            .unwrap_or_default();
        let data_dir = self.data_dir;
        let found: Vec<_> = self
            .banks
            .list
            .iter()
            .flat_map(|bank| &bank.games)
            .filter_map(|id| Some((id.clone(), backup_core::icons::load(data_dir, id)?)))
            .collect();
        for (id, icon) in found {
            self.add_icon(id, icon);
        }
    }

    /// Switches or creates a bank, then rereads the card
    pub fn change_bank_task(
        &mut self,
        change: impl FnOnce(&Path) -> anyhow::Result<String>,
    ) -> Task<Message> {
        // renaming the folder under a running copy would split it in two
        if self.games_busy
            || self.cfw.busy
            || self.themes.installing
            || self.custom_install.setting_up
        {
            self.notifications.push(Notification::info(
                "Wait for the current SD-card operation to finish",
            ));
            return Task::none();
        }
        let Some(sd) = self.config.mount_point() else {
            return Task::none();
        };
        self.banks.editing = None;
        self.notifications.push(match change(sd) {
            Ok(message) => Notification::success(message),
            Err(e) => Notification::error(format!("{e:#}")),
        });
        self.refresh_banks();
        self.refresh_games_task()
    }

    /// Uninstalls an installed game, or deletes a DS game's file
    pub fn uninstall_task(&mut self) -> Task<Message> {
        if self.games_busy || self.cfw.busy || self.themes.installing {
            return Task::none();
        }
        let Some(sd) = self.config.mount_point() else {
            return Task::none();
        };
        let sd = <Box<Path>>::from(sd);
        let Some((key, delete_save)) = self.uninstall.take() else {
            return Task::none();
        };
        let Some(game) = self
            .games3ds
            .iter()
            .find(|g| icon_key(g).as_ref() == Some(&key))
        else {
            return Task::none();
        };
        let (file, id) = (game.path.clone(), game.title_id.clone());
        if file.is_none() && !self.config.allow_uninstall() {
            return Task::none();
        }
        let keep_backup = self.config.keep_backups();
        let data_dir = self.data_dir;
        self.games_busy = true;
        self.games_progress = Some("Removing the game, do not unplug the card".into());

        Task::perform(
            unblock(move || {
                match file {
                    Some(file) => backup_core::games3ds::delete_ds(&sd, &file, delete_save)
                        .map(|()| "Deleted the DS game".to_owned()),
                    None => backup_core::custom_install::uninstall(
                        data_dir,
                        &sd,
                        &id.unwrap_or_default(),
                        delete_save,
                        keep_backup,
                    ),
                }
                .map_err(|e| format!("{e:#}"))
            }),
            Message::Uninstalled,
        )
    }

    pub fn fix_home_menu_task(&mut self) -> Task<Message> {
        let Some(sd) = self.config.mount_point().filter(|_| !self.games_busy) else {
            return Task::none();
        };
        let sd = <Box<Path>>::from(sd);
        let keep_backup = self.config.keep_backups();
        let data_dir = self.data_dir;
        self.games_busy = true;

        Task::perform(
            unblock(move || {
                backup_core::custom_install::fix_home_menu(data_dir, &sd, keep_backup)
                    .map_err(|e| format!("{e:#}"))
            }),
            Message::HomeMenuFixed,
        )
    }

    /// Looks up the titles that still have no name, without blocking the window
    pub fn title_names_task(&mut self) -> Task<Message> {
        let unnamed = self.games3ds.iter().any(|g| {
            !g.named
                || (g.path.is_none()
                    && icon_key(g).is_some_and(|key| !self.icons.contains_key(&key)))
        });
        let Some(sd) = self.config.mount_point().filter(|_| unnamed) else {
            return Task::none();
        };
        let sd = <Box<Path>>::from(sd);
        let data_dir = self.data_dir;

        Task::perform(
            unblock(move || {
                backup_core::custom_install::title_names(data_dir, &sd)
                    .map_err(|e| format!("{e:#}"))
            }),
            Message::GotTitleNames,
        )
    }

    pub fn navigate_to_task(&mut self, page: Page) -> Task<Message> {
        self.current_page = page;

        self.backup_question = None;
        if page == Page::Settings {
            self.backup_count = backup_core::backups::count(self.data_dir);
        }
        if page == Page::Banks {
            self.refresh_banks();
        }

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
