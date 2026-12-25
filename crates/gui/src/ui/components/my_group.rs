// SPDX-FileCopyrightText: 2026 Manuel Quarneti <mq1@ik.me>
// SPDX-License-Identifier: GPL-3.0-only

use crate::ui::components::my_card::my_card;
use iced::{
    Element, Length,
    widget::{column, row, rule},
};
use lucide_icons::Icon;

pub struct MyGroup<'a, Msg> {
    pub title: &'a str,
    pub icon: Option<Icon>,
    pub content: Element<'a, Msg>,
    pub trailing: Option<Element<'a, Msg>>,
}

impl<'a, Msg> MyGroup<'a, Msg> {
    pub fn new(title: &'a str, content: impl Into<Element<'a, Msg>>) -> Self {
        Self {
            title,
            icon: None,
            content: content.into(),
            trailing: None,
        }
    }

    pub fn icon(mut self, icon: Icon) -> Self {
        self.icon = Some(icon);
        self
    }

    pub fn trailing(mut self, trailing: impl Into<Element<'a, Msg>>) -> Self {
        self.trailing = Some(trailing.into());
        self
    }
}

impl<'a, Msg> From<MyGroup<'a, Msg>> for Element<'a, Msg>
where
    Msg: Clone + 'a,
{
    fn from(group: MyGroup<'a, Msg>) -> Element<'a, Msg> {
        my_card(
            column![
                row![
                    group.icon.map(|icon| icon.widget()),
                    iced::widget::text(group.title).width(Length::Fill),
                    group.trailing,
                ]
                .spacing(5),
                rule::horizontal(1),
                group.content
            ]
            .spacing(10)
            .padding(5),
        )
        .padding(5)
        .into()
    }
}

pub fn my_group<'a, Msg>(title: &'a str, content: impl Into<Element<'a, Msg>>) -> MyGroup<'a, Msg> {
    MyGroup::new(title, content)
}
