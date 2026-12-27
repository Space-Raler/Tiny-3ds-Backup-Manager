// SPDX-FileCopyrightText: 2026 Manuel Quarneti <mq1@ik.me>
// SPDX-License-Identifier: GPL-3.0-only

use crate::state::BackupQuestion;
use crate::{
    config::{message::ConfigMessage, update::update_config},
    message::Message,
    notifications::notification::Notification,
    state::{AppState, GamebrewList},
    ui::{dialogs, pages::Page},
};
use backup_core::gamebrew::Outcome;
use iced::Task;

impl AppState {
    pub fn update(&mut self, message: Message) -> Task<Message> {
        match message {
            Message::Config(message) => {
                let run_sd_detection = matches!(message, ConfigMessage::SetAutoDetectSd(true));
                if let ConfigMessage::Written(Err(e)) = &message {
                    self.notifications.push(Notification::error(e));
                }

                let write = update_config(&mut self.config, message).map(Message::Config);
                if run_sd_detection {
                    Task::batch([write, self.auto_detect_sd_task()])
                } else {
                    write
                }
            }
            Message::NoOp => Task::none(),
            Message::NavigateTo(page) => self.navigate_to_task(page),
            Message::AskUninstall(id) => {
                self.uninstall = id.map(|id| (id, false));
                Task::none()
            }
            Message::UninstallSave(on) => {
                if let Some((_, delete)) = &mut self.uninstall {
                    *delete = on;
                }
                Task::none()
            }
            Message::Uninstall => self.uninstall_task(),
            Message::AskBackups(question) => {
                self.backup_question = question;
                Task::none()
            }
            Message::ConfirmBackups => {
                match self.backup_question.take() {
                    // a running uninstall may still need its backup
                    Some(_) if self.games_busy => self.notifications.push(Notification::info(
                        "Wait for the current SD-card operation to finish",
                    )),
                    Some(BackupQuestion::Delete) => {
                        self.notifications.push(
                            match backup_core::backups::delete_all(self.data_dir) {
                                Ok(n) => Notification::success(format!("Deleted {n} backup(s)")),
                                Err(e) => Notification::error(format!("{e:#}")),
                            },
                        );
                        self.backup_count = backup_core::backups::count(self.data_dir);
                    }
                    Some(BackupQuestion::TurnOff) => {
                        self.config.set_keep_backups(false);
                        return update_config(&mut self.config, ConfigMessage::SetKeepBackups(false))
                            .map(Message::Config);
                    }
                    None => {}
                }
                Task::none()
            }
            Message::Uninstalled(res) => {
                self.games_busy = false;
                self.games_progress = None;
                self.notifications.push(match res {
                    Ok(msg) => Notification::success(msg),
                    Err(e) => Notification::error(e),
                });
                self.refresh_games_task()
            }
            Message::SearchGames(term) => {
                self.games_search = term;
                Task::none()
            }
            Message::SwitchBank(number) => self.change_bank_task(|sd| {
                backup_core::banks::switch(sd, number)?;
                Ok("Switched banks. Eject the card safely before using it in the 3DS".into())
            }),
            Message::CreateBank(name) => {
                self.banks.new_name.clear();
                self.change_bank_task(|sd| {
                    backup_core::banks::create(sd, &name)?;
                    Ok(format!("Created the empty bank {name}. Start the 3DS with this card once before installing to it"))
                })
            }
            Message::ToggleFavoriteBank(number) => {
                if let Some(sd) = self.config.mount_point() {
                    if let Err(e) = backup_core::banks::toggle_favorite(sd, number) {
                        self.notifications
                            .push(Notification::error(format!("{e:#}")));
                    }
                    self.refresh_banks();
                }
                Task::none()
            }
            Message::EditBank(number) => {
                self.banks.editing = number.and_then(|n| {
                    let bank = self.banks.list.iter().find(|b| b.number == n)?;
                    Some((n, bank.name.clone()))
                });
                Task::none()
            }
            Message::BankNameChanged(name) => {
                if let Some((_, text)) = &mut self.banks.editing {
                    *text = name;
                }
                Task::none()
            }
            Message::SaveBankName => {
                if let (Some(sd), Some((number, name))) =
                    (self.config.mount_point(), self.banks.editing.clone())
                {
                    match backup_core::banks::rename(sd, number, &name) {
                        Ok(()) => self.banks.editing = None,
                        Err(e) => self
                            .notifications
                            .push(Notification::error(format!("{e:#}"))),
                    }
                    self.refresh_banks();
                }
                Task::none()
            }
            Message::NewBankNameChanged(name) => {
                self.banks.new_name = name;
                Task::none()
            }
            Message::PickMountPoint => {
                dialogs::init_file_dialog_task().then(dialogs::make_pick_mount_point_dialog_task)
            }
            Message::MountPointPicked(path) => {
                if self.games_busy
                    || self.cfw.busy
                    || self.themes.installing
                    || self.custom_install.setting_up
                {
                    self.notifications.push(Notification::info(
                        "Wait for the current SD-card operation to finish before switching cards",
                    ));
                    return Task::none();
                }
                // the list belongs to the previous card
                self.themes.installed = None;
                self.title_names.clear();
                let identity = backup_core::drive_info::sd_identity(&path);
                Task::batch([
                    update_config(
                        &mut self.config,
                        ConfigMessage::SetMountPoint(path, identity),
                    )
                    .map(Message::Config),
                    self.refresh_games_task(),
                ])
            }
            Message::AutoDetectSd => self.auto_detect_sd_task(),
            Message::DetectedSdCards(cards) => self.detected_sd_cards_task(cards),
            Message::CheckCustomInstall => {
                self.refresh_custom_install();
                Task::none()
            }
            Message::CloseNotification(idx) => {
                self.notifications.close(idx);
                Task::none()
            }
            Message::RefreshGames => self.refresh_games_task(),
            Message::GotConfig(config) => {
                self.config = config;
                self.cfw.version = backup_core::cfw::version_parts(self.config.console_version());
                self.refresh_games_task()
            }
            Message::GotDrive(drive) => {
                self.drive = drive;
                Task::none()
            }
            Message::Open(url) => {
                if let Err(e) = open::that(url) {
                    self.notifications.push(Notification::error(e));
                }

                Task::none()
            }
            Message::UseCfwMethod(method) => {
                self.cfw.method = Some(method);
                self.cfw.step = None;
                Task::none()
            }
            Message::SetVersionPart(part, value) => {
                self.cfw.version[part] = Some(value);
                self.cfw.step = None;
                let text = backup_core::cfw::version_text(&self.cfw.version);
                update_config(&mut self.config, ConfigMessage::SetConsoleVersion(text))
                    .map(Message::Config)
            }
            Message::CfwStep(finalize, step) => {
                if finalize {
                    self.cfw.finalize_step = step;
                } else {
                    self.cfw.step = step;
                }
                Task::none()
            }
            Message::InstallCfwFiles(method, model, version) => {
                self.cfw.downloading_finalize = false;
                self.cfw.step = None;
                self.install_cfw_task(Some((method, model, version)))
            }
            Message::RunMset9 => {
                if let Err(e) = self.run_mset9() {
                    self.notifications.push(Notification::error(e));
                }
                Task::none()
            }
            Message::InstallFinalizeFiles => {
                self.cfw.downloading_finalize = true;
                self.cfw.finalize_step = None;
                self.install_cfw_task(None)
            }
            Message::CfwFilesDone(res) => {
                self.cfw.busy = false;
                if res.is_ok() {
                    if self.cfw.downloading_finalize {
                        self.cfw.finalize_step = Some(0);
                    } else {
                        self.cfw.step = Some(0);
                    }
                }
                self.notifications.push(match res {
                    Ok(msg) => Notification::success(msg),
                    Err(e) => Notification::error(e),
                });
                self.refresh_sd_report();
                self.get_drive_info_task()
            }
            Message::PickThemeFiles => {
                dialogs::init_file_dialog_task().then(dialogs::make_pick_themes_dialog_task)
            }
            Message::AddThemeFiles(paths) => self.add_themes_task(paths),
            Message::LoadThemes(page) => self.load_themes_task(page),
            Message::GotThemes(request, res) => {
                if request != self.themes.request {
                    return Task::none();
                }
                self.themes.loading = false;
                match res {
                    Ok(page) => {
                        self.themes.page = page;
                        self.themes.loaded = true;
                        self.theme_previews_task()
                    }
                    Err(e) => {
                        self.themes.error = Some(e);
                        Task::none()
                    }
                }
            }
            Message::GotThemePreview(id, path) => {
                self.themes.previews.insert(id, path);
                Task::none()
            }
            Message::SearchThemes(term) => {
                self.themes.search = term;
                Task::none()
            }
            Message::SortThemes(sort) => {
                self.themes.sort = sort;
                self.load_themes_task(1)
            }
            Message::InstallTheme(theme) => self.install_theme_task(theme),
            Message::ThemeInstalled(res) => {
                self.themes.installing = false;
                self.refresh_installed_themes();
                self.notifications.push(match res {
                    Ok(name) => Notification::success(format!("Added {name} to /Themes")),
                    Err(e) => Notification::error(e),
                });
                self.get_drive_info_task()
            }
            Message::ToggleInstalledThemes => {
                if self.themes.installed.take().is_none() {
                    self.show_installed_themes();
                }
                Task::none()
            }
            Message::ToggleCustomInstall => {
                self.custom_install_open = !self.custom_install_open;
                self.refresh_custom_install();
                Task::none()
            }
            Message::CheckGames => self.check_games_task(),
            Message::GamesChecked(res) => {
                self.games_busy = false;
                self.notifications.push(match res {
                    Ok(msg) => Notification::info(msg),
                    Err(e) => Notification::error(e),
                });
                Task::none()
            }
            Message::ArchiveLocked(path) => {
                self.locked_archives.push(path);
                Task::none()
            }
            Message::PasswordChanged(password) => {
                self.archive_password = password;
                Task::none()
            }
            Message::UnlockArchive => {
                if self.games_busy || self.locked_archives.is_empty() {
                    return Task::none();
                }
                let path = self.locked_archives.remove(0);
                let password = std::mem::take(&mut self.archive_password);
                self.add_games_with_password(vec![path], Some(password))
            }
            Message::SkipArchive => {
                if !self.locked_archives.is_empty() {
                    self.locked_archives.remove(0);
                }
                self.archive_password.clear();
                Task::none()
            }
            Message::FixHomeMenu => self.fix_home_menu_task(),
            Message::HomeMenuFixed(res) => {
                self.games_busy = false;
                self.notifications.push(match res {
                    Ok(msg) => Notification::success(msg),
                    Err(e) => Notification::error(e),
                });
                Task::none()
            }
            Message::SetUpCustomInstall => self.set_up_custom_install_task(),
            Message::CustomInstallSetUp(res) => {
                self.custom_install.setting_up = false;
                self.refresh_custom_install();
                self.notifications.push(match res {
                    Ok(msg) => Notification::success(msg),
                    Err(e) => Notification::error(e),
                });
                Task::none()
            }
            Message::OpenCustomInstallFolder => {
                match backup_core::custom_install::create_folder(self.data_dir) {
                    Ok(dir) => Task::done(Message::Open(dir.into_os_string())),
                    Err(e) => {
                        self.notifications
                            .push(Notification::error(format!("{e:#}")));
                        Task::none()
                    }
                }
            }
            Message::ToggleDirectInstall(on) => {
                self.config.set_direct_cia_install(on);
                update_config(&mut self.config, ConfigMessage::Write).map(Message::Config)
            }
            Message::ThemesAdded(results) => {
                self.refresh_installed_themes();
                for res in results {
                    self.notifications.push(match res {
                        Ok(name) => Notification::success(format!("Added {name} to /Themes")),
                        Err(e) => Notification::error(e),
                    });
                }
                self.get_drive_info_task()
            }
            Message::RefreshGamebrew => self.load_gamebrew_task(true),
            Message::GotGamebrew(res) => {
                self.gamebrew.list = match res {
                    Ok(entries) => GamebrewList::Loaded(entries),
                    Err(e) => GamebrewList::Errored(e),
                };
                self.gamebrew_details_task()
            }
            Message::SearchGamebrew(term) => {
                self.gamebrew.search = term.to_lowercase();
                self.gamebrew.page = 0;
                self.gamebrew_details_task()
            }
            Message::GamebrewPage(page) => {
                self.gamebrew.page = page;
                self.gamebrew_details_task()
            }
            Message::GotGamebrewDetails(slug, details) => {
                self.gamebrew.details.insert(slug, details);
                Task::none()
            }
            Message::InstallGamebrew(entry, format) => self.install_gamebrew_task(entry, format),
            Message::ConfirmRepair(show) => {
                self.confirm_repair = show;
                Task::none()
            }
            Message::RepairSd => self.repair_sd_task(),
            Message::SdRepaired(res) => {
                self.games_busy = false;
                self.notifications.push(match res {
                    Ok(msg) => Notification::success(msg),
                    Err(e) => Notification::error(e),
                });
                self.refresh_games_task()
            }
            Message::KeyGuideStep(step) => {
                self.key_guide_step = step;
                Task::none()
            }
            Message::CancelGamebrewChoice => {
                self.gamebrew.choice = None;
                Task::none()
            }
            Message::GamebrewInstalled(res) => {
                self.gamebrew.installing = false;
                self.games_progress = None;
                self.games_busy = false;
                self.notifications.push(match res {
                    Ok(Outcome::Installed(msg)) => Notification::success(msg),
                    Ok(Outcome::Choose(slug)) => {
                        self.gamebrew.choice = Some(slug);
                        Notification::info(
                            "This download has a .3dsx and a .cia, pick one".to_owned(),
                        )
                    }
                    Err(e) => Notification::error(e),
                });
                self.refresh_games_task()
            }
            Message::FileDropped(path) if self.current_page == Page::Games => {
                self.add_games_task(vec![path])
            }
            Message::FileDropped(path) if self.current_page == Page::Themes => {
                self.add_themes_task(vec![path])
            }
            Message::FileDropped(_) => Task::none(),
            Message::PickGameFiles => {
                dialogs::init_file_dialog_task().then(dialogs::make_pick_3ds_games_dialog_task)
            }
            Message::AddGameFiles(paths) => self.add_games_task(paths),
            Message::ConvertGameFile(path) => self.convert_game_task(path),
            Message::GotTitleNames(res) => {
                match res {
                    Ok(names) => {
                        self.title_names.extend(names);
                        backup_core::games3ds::apply_names(&mut self.games3ds, &self.title_names);
                        self.load_icons();
                    }
                    Err(e) => self.notifications.push(Notification::error(e)),
                }
                Task::none()
            }
            Message::GameProgress(text) => {
                self.games_progress = Some(text);
                Task::none()
            }
            Message::GameFilesDone(results) => {
                self.games_busy = false;
                self.games_progress = None;
                for res in results {
                    self.notifications.push(match res {
                        Ok(msg) => Notification::success(msg),
                        Err(e) => Notification::error(e),
                    });
                }
                self.refresh_games_task()
            }
        }
    }
}
