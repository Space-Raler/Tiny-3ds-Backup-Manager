// SPDX-License-Identifier: GPL-3.0-only

use crate::{
    config::message::ConfigMessage,
    message::Message,
    state::AppState,
    ui::components::{
        my_button::{MyButtonKind, my_button},
        my_group::my_group,
    },
};
use backup_core::cfw::{
    CfwStatus, FINALIZE_STEPS, GUIDE_URL, Model, SdReport, SystemVersion, methods,
};
use iced::{
    Alignment, Element, Length, padding,
    widget::{column, pick_list, row, scrollable, text},
};
use lucide_icons::Icon;

fn open(url: &str) -> Message {
    Message::Open(url.into())
}

fn dropdown(state: &AppState, part: usize, width: u32) -> Element<'_, Message> {
    pick_list(
        backup_core::cfw::version_options(part),
        state.cfw.version[part].clone(),
        move |value| Message::SetVersionPart(part, value),
    )
    .width(width)
    .into()
}

fn walkthrough<'a>(
    steps: &'a [&'a str],
    step: Option<usize>,
    finalize: bool,
) -> Element<'a, Message> {
    let go = move |to| Message::CfwStep(finalize, to);
    let Some(step) = step else {
        return my_button()
            .label("Start step-by-step guide")
            .icon(Icon::ListChecks)
            .on_press(go(Some(0)))
            .into();
    };
    let step = step.min(steps.len() - 1);

    let back = my_button().label("Back");
    let back = if step > 0 {
        back.on_press(go(Some(step - 1)))
    } else {
        back
    };
    let last = step + 1 == steps.len();
    let next = my_button()
        .label(if last { "Finish" } else { "Done, next step" })
        .kind(MyButtonKind::Primary)
        .on_press(go((!last).then_some(step + 1)));

    column![
        text!("Step {} of {}", step + 1, steps.len()).size(16),
        text(steps[step]),
        row![back, next].spacing(5),
    ]
    .spacing(10)
    .into()
}

fn check(report: Option<&SdReport>) -> Element<'_, Message> {
    let Some(report) = report else {
        return column![
            text("Select your 3DS SD card to check it for custom firmware."),
            my_button()
                .label("Select SD card")
                .icon(Icon::HardDrive)
                .on_press(Message::PickMountPoint),
        ]
        .spacing(8)
        .into();
    };

    let verdict = match report.status {
        CfwStatus::Installed => {
            "✔ Custom firmware is installed: a console has run it from this card."
        }
        CfwStatus::Prepared => {
            "CFW files are on this card, but nothing shows a console has run them yet."
        }
        CfwStatus::NotFound => "No custom firmware files on this card.",
    };

    column![
        text(verdict).size(16),
        (!report.found.is_empty()).then(|| text!("Found: {}", report.found.join(", "))),
        (!report.looks_like_3ds_card).then_some(text(
            "⚠ There is no \"Nintendo 3DS\" folder here. Make sure this is your 3DS SD card."
        )),
        text("To be certain, power the console on while holding SELECT: a Luma3DS menu means CFW is installed."),
    ]
    .spacing(6)
    .into()
}

pub fn cfw(state: &AppState) -> Element<'_, Message> {
    let report = state.cfw.report.as_ref();
    let installed = report.is_some_and(|r| r.status == CfwStatus::Installed);
    let model = state.config.console_model();
    let version_text = state.config.console_version();

    let model_button = |label, value| {
        my_button()
            .label(label)
            .kind(if model == Some(value) {
                MyButtonKind::Primary
            } else {
                MyButtonKind::Secondary
            })
            .on_press(Message::Config(ConfigMessage::SetConsoleModel(value)))
    };

    let console = column![
        text("Which console do you have?"),
        row![
            model_button("Old 3DS / 3DS XL / 2DS", Model::Old),
            model_button("New 3DS / New 3DS XL / New 2DS XL", Model::New),
        ]
        .spacing(5),
        text("System version, from the bottom right of the top screen in System Settings:"),
        row![
            dropdown(state, 0, 100),
            dropdown(state, 1, 70),
            text("."),
            dropdown(state, 2, 70),
            text("."),
            dropdown(state, 3, 60),
            text("-"),
            dropdown(state, 4, 70),
            dropdown(state, 5, 60),
        ]
        .spacing(4)
        .align_y(Alignment::Center),
    ]
    .spacing(8);

    let choice = model.filter(|_| !version_text.is_empty()).map(|model| {
        SystemVersion::parse(version_text).and_then(|v| Ok((model, v, methods(model, v)?)))
    });

    let method_group: Element<'_, Message> = match choice {
        None => my_group(
            "Your method",
            text("Pick your console and type its version first."),
        )
        .icon(Icon::Route)
        .into(),
        Some(Err(e)) => my_group("Your method", text(e.to_string()))
            .icon(Icon::Route)
            .into(),
        Some(Ok((model, version, list))) => {
            let method = state
                .cfw
                .method
                .filter(|m| list.contains(m))
                .unwrap_or(list[0]);

            let alternatives = (list.len() > 1).then(|| {
                list.iter()
                    .map(|&m| {
                        my_button()
                            .label(m.name())
                            .kind(if m == method {
                                MyButtonKind::Primary
                            } else {
                                MyButtonKind::Secondary
                            })
                            .on_press(Message::UseCfwMethod(m))
                            .into()
                    })
                    .collect::<iced::widget::Row<'_, _>>()
                    .spacing(5)
            });

            let download = my_button()
                .label(if state.cfw.busy {
                    "Downloading..."
                } else {
                    "Download files to SD card"
                })
                .icon(Icon::Download)
                .kind(MyButtonKind::Primary);
            let download = if report.is_some() && !installed && !state.cfw.busy {
                download.on_press(Message::InstallCfwFiles(method, model, version))
            } else {
                download
            };

            let content = column![
                text!("The guide's method for you: {}", list[0].name()).size(16),
                alternatives,
                row![
                    download,
                    my_button()
                        .label("Open this guide page")
                        .icon(Icon::ExternalLink)
                        .on_press(open(method.guide_url())),
                ]
                .spacing(5),
                installed.then_some(text(
                    "This card already has CFW, so the install files are disabled."
                )),
                matches!(method, backup_core::cfw::Method::Mset9).then(|| {
                    my_button()
                        .label("Run MSET9 script")
                        .icon(Icon::Route)
                        .on_press(Message::RunMset9)
                }),
                walkthrough(method.steps(), state.cfw.step, false),
            ]
            .spacing(10);

            my_group("Your method", content).icon(Icon::Route).into()
        }
    };

    let finalize = my_button()
        .label("Download finalize scripts")
        .icon(Icon::Download);
    let finalize = if report.is_some() && !state.cfw.busy {
        finalize.on_press(Message::InstallFinalizeFiles)
    } else {
        finalize
    };

    let finalize = column![
        text("After CFW is installed: copies the finalize script, which installs the usual homebrew and backs up your console."),
        finalize,
        walkthrough(FINALIZE_STEPS, state.cfw.finalize_step, true),
    ]
    .spacing(10);

    scrollable(
        column![
            row![
                text("Steps are summarised from 3ds.hacks.guide. Keep it open while you work."),
                my_button()
                    .label("Guide")
                    .icon(Icon::BookOpen)
                    .on_press(open(GUIDE_URL)),
            ]
            .spacing(10)
            .align_y(Alignment::Center),
            my_group("1. CFW check", check(report)).icon(Icon::SearchCheck),
            my_group("2. Your console", console).icon(Icon::Gamepad2),
            method_group,
            my_group("3. Finalizing setup", finalize).icon(Icon::ListChecks),
        ]
        .spacing(10)
        .padding(padding::all(10).right(20))
        .width(Length::Fill),
    )
    .into()
}
