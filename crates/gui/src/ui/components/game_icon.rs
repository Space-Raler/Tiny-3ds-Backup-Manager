// SPDX-License-Identifier: GPL-3.0-only

use crate::message::Message;
use iced::{
    Color, Element, border,
    widget::{container, image, text},
};

/// Muted colors for games without an icon, picked by name
const TILES: [(u8, u8, u8); 6] = [
    (94, 129, 172),
    (143, 111, 168),
    (176, 101, 112),
    (181, 133, 80),
    (92, 140, 108),
    (72, 137, 145),
];

/// The game's icon, or a tile with its first letter
pub fn game_icon<'a>(
    icon: Option<&(backup_core::icons::Icon, image::Handle)>,
    name: &str,
    size: f32,
) -> Element<'a, Message> {
    let radius = size / 5.0;
    if let Some((_, handle)) = icon {
        return image(handle.clone()).width(size).height(size).into();
    }
    let sum: usize = name.bytes().map(usize::from).sum();
    let (r, g, b) = TILES[sum % TILES.len()];
    let letter: String = name
        .chars()
        .find(|c| c.is_alphanumeric())
        .map_or_else(|| "?".into(), |c| c.to_uppercase().collect());
    container(text(letter).size(size * 0.45).color(Color::WHITE))
        .center(size)
        .style(move |_| container::Style {
            background: Some(Color::from_rgb8(r, g, b).into()),
            border: border::rounded(radius),
            ..Default::default()
        })
        .into()
}
