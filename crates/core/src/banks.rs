// SPDX-License-Identifier: GPL-3.0-only

//! Title banks: several "Nintendo 3DS" folders on one card, laid out like
//! [3DSBank](https://github.com/RocketRobz/3DSBank) so both can manage them.
//! The active bank is `/Nintendo 3DS`, the others wait in `/3DSBank/SlotN`.
//! Folders are only ever renamed, never deleted.

use anyhow::{Context, Result, bail};
use std::{
    collections::BTreeSet,
    fs,
    path::{Path, PathBuf},
};

/// 3DSBank has this many slots
pub const MAX_BANKS: u8 = 40;
pub const PRESETS: [&str; 6] = [
    "Games",
    "Favorites",
    "Homebrew",
    "Virtual Console",
    "Kids",
    "Testing",
];

const SECTION: &str = "[3DSBANK]";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Bank {
    pub number: u8,
    pub name: String,
    pub active: bool,
    pub favorite: bool,
    /// title IDs of the games installed in it
    pub games: Vec<String>,
}

fn store(sd: &Path) -> PathBuf {
    sd.join("3DSBank")
}

fn slot(sd: &Path, number: u8) -> PathBuf {
    store(sd).join(format!("Slot{number}"))
}

fn current(sd: &Path) -> PathBuf {
    sd.join("Nintendo 3DS")
}

fn read_ini(sd: &Path) -> Vec<String> {
    fs::read_to_string(store(sd).join("3DSBank.ini"))
        .unwrap_or_default()
        .lines()
        .map(str::to_owned)
        .collect()
}

/// Line number of `key` in the 3DSBank section
fn find(lines: &[String], key: &str) -> Option<usize> {
    let mut inside = false;
    lines.iter().position(|line| {
        let line = line.trim();
        if line.starts_with('[') {
            inside = line.eq_ignore_ascii_case(SECTION);
        }
        inside
            && line
                .split_once('=')
                .is_some_and(|(k, _)| k.trim().eq_ignore_ascii_case(key))
    })
}

fn get<'a>(lines: &'a [String], key: &str) -> Option<&'a str> {
    let line = &lines[find(lines, key)?];
    line.split_once('=').map(|(_, value)| value.trim())
}

/// Sets one value, leaving every other line as it was
fn set(sd: &Path, key: &str, value: &str) -> Result<()> {
    let mut lines = read_ini(sd);
    let entry = format!("{key} = {value}");
    if let Some(at) = find(&lines, key) {
        lines[at] = entry;
    } else if let Some(at) = lines
        .iter()
        .position(|l| l.trim().eq_ignore_ascii_case(SECTION))
    {
        lines.insert(at + 1, entry);
    } else {
        lines.extend([SECTION.to_owned(), entry]);
    }
    fs::create_dir_all(store(sd))?;
    let part = store(sd).join("3DSBank.ini.part");
    fs::write(&part, lines.join("\n") + "\n")?;
    fs::rename(&part, store(sd).join("3DSBank.ini")).context("could not save 3DSBank.ini")
}

/// Number of the bank in `/Nintendo 3DS`, if there is one
fn active(sd: &Path) -> Option<u8> {
    if !current(sd).is_dir() {
        return None;
    }
    let noted = get(&read_ini(sd), "FOLDER_SLOT")
        .and_then(|v| v.parse::<u8>().ok())
        .unwrap_or(0);
    // never point at a number that a stored folder already uses
    if noted < MAX_BANKS && !slot(sd, noted).exists() {
        Some(noted)
    } else {
        (0..MAX_BANKS).find(|&n| !slot(sd, n).exists())
    }
}

fn favorites(sd: &Path) -> BTreeSet<u8> {
    fs::read_to_string(store(sd).join("favorites.txt"))
        .unwrap_or_default()
        .lines()
        .filter_map(|line| line.trim().parse().ok())
        .collect()
}

fn games_in(folder: &Path) -> Vec<String> {
    let dirs = |path: &Path| {
        fs::read_dir(path)
            .into_iter()
            .flatten()
            .flatten()
            .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()))
    };
    let mut games = Vec::new();
    for id0 in dirs(folder) {
        for id1 in dirs(&id0.path()) {
            for title in dirs(&id1.path().join("title/00040000")) {
                if crate::games3ds::only_save(&title.path()) {
                    continue;
                }
                games.push(format!(
                    "00040000{}",
                    title.file_name().to_string_lossy().to_ascii_uppercase()
                ));
            }
        }
    }
    games.sort_unstable();
    games
}

/// Favorites first, then by number
pub fn list(sd: &Path) -> Vec<Bank> {
    let ini = read_ini(sd);
    let favorites = favorites(sd);
    let active = active(sd);
    let mut banks: Vec<Bank> = (0..MAX_BANKS)
        .filter_map(|number| {
            let is_active = active == Some(number);
            let folder = if is_active {
                current(sd)
            } else {
                slot(sd, number)
            };
            folder.is_dir().then(|| Bank {
                number,
                name: get(&ini, &format!("SLOT_NAME_{number}"))
                    .filter(|name| !name.is_empty())
                    .map_or_else(|| format!("Slot {number}"), str::to_owned),
                active: is_active,
                favorite: favorites.contains(&number),
                games: games_in(&folder),
            })
        })
        .collect();
    banks.sort_by_key(|bank| (!bank.favorite, bank.number));
    banks
}

fn clean_name(name: &str) -> Result<String> {
    let name: String = name.chars().filter(|c| !c.is_control()).take(30).collect();
    let name = name.trim();
    if name.is_empty() {
        bail!("Type a name for the bank");
    }
    Ok(name.to_owned())
}

pub fn rename(sd: &Path, number: u8, name: &str) -> Result<()> {
    set(sd, &format!("SLOT_NAME_{number}"), &clean_name(name)?)
}

pub fn toggle_favorite(sd: &Path, number: u8) -> Result<()> {
    let mut marked = favorites(sd);
    if !marked.remove(&number) {
        marked.insert(number);
    }
    fs::create_dir_all(store(sd))?;
    let text: String = marked.iter().map(|n| format!("{n}\n")).collect();
    fs::write(store(sd).join("favorites.txt"), text).context("could not save the favorites")
}

/// Puts the active folder away, then lets `fill` make the new `/Nintendo 3DS`.
/// Everything is moved back if a step fails.
fn swap(
    sd: &Path,
    number: u8,
    fill: impl Fn(&Path) -> std::io::Result<()>,
    undo: impl Fn(&Path),
) -> Result<()> {
    fs::create_dir_all(store(sd))?;
    let current = current(sd);
    let stored = active(sd).map(|n| slot(sd, n));
    if let Some(stored) = &stored {
        // the list and 3DSBank need the number to be recorded with the folder
        fs::rename(&current, stored)
            .context("could not move the active bank, close anything that has the card open")?;
    }
    let restore = || {
        if let Some(stored) = &stored {
            let _ = fs::rename(stored, &current);
        }
    };
    if let Err(e) = fill(&current) {
        restore();
        return Err(e).context("could not open the bank");
    }
    if let Err(e) = set(sd, "FOLDER_SLOT", &number.to_string()) {
        undo(&current);
        restore();
        return Err(e);
    }
    Ok(())
}

/// Makes a stored bank the one the 3DS uses
pub fn switch(sd: &Path, number: u8) -> Result<()> {
    if active(sd) == Some(number) {
        return Ok(());
    }
    let from = slot(sd, number);
    if !from.is_dir() {
        bail!("That bank is no longer on the card");
    }
    swap(
        sd,
        number,
        |current| fs::rename(&from, current),
        |current| {
            let _ = fs::rename(current, &from);
        },
    )
}

/// Adds an empty bank and switches to it
pub fn create(sd: &Path, name: &str) -> Result<u8> {
    let name = clean_name(name)?;
    let used = active(sd);
    let number = (0..MAX_BANKS)
        .find(|&n| used != Some(n) && !slot(sd, n).exists())
        .with_context(|| format!("All {MAX_BANKS} banks are in use"))?;
    rename(sd, number, &name)?;
    swap(
        sd,
        number,
        |current| fs::create_dir(current),
        |current| {
            let _ = fs::remove_dir(current);
        },
    )?;
    Ok(number)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn title(sd: &Path, low: &str) {
        fs::create_dir_all(current(sd).join("a/b/title/00040000").join(low)).unwrap();
    }

    #[test]
    fn creates_and_switches_without_losing_games() {
        let card = tempfile::tempdir().unwrap();
        let sd = card.path();
        title(sd, "00055d00");

        assert_eq!(create(sd, "Homebrew").unwrap(), 1);
        assert!(slot(sd, 0).join("a/b/title/00040000/00055d00").is_dir());
        title(sd, "00066e00");

        let banks = list(sd);
        assert_eq!(banks.len(), 2);
        assert_eq!(banks[1].name, "Homebrew");
        assert!(banks[1].active);
        assert_eq!(banks[0].games, ["0004000000055D00"]);

        switch(sd, 0).unwrap();
        assert!(current(sd).join("a/b/title/00040000/00055d00").is_dir());
        assert!(slot(sd, 1).join("a/b/title/00040000/00066e00").is_dir());
        assert!(switch(sd, 7).is_err());
        assert!(current(sd).is_dir());
    }

    #[test]
    fn keeps_3dsbank_settings() {
        let card = tempfile::tempdir().unwrap();
        let sd = card.path();
        fs::create_dir_all(slot(sd, 0)).unwrap();
        fs::create_dir_all(slot(sd, 1)).unwrap();
        // 3DSBank was left without picking a slot
        fs::write(
            store(sd).join("3DSBank.ini"),
            "[3DSBANK]\nFOLDER_SLOT = 2\nSLOT_NAME_1 = Mine\nOTHER = 1\n",
        )
        .unwrap();

        assert!(list(sd).iter().all(|b| !b.active));
        toggle_favorite(sd, 1).unwrap();
        rename(sd, 0, "  Main\n ").unwrap();
        switch(sd, 1).unwrap();

        let banks = list(sd);
        assert_eq!(
            (banks[0].name.as_str(), banks[0].active, banks[0].favorite),
            ("Mine", true, true)
        );
        assert_eq!(banks[1].name, "Main");
        assert_eq!(get(&read_ini(sd), "OTHER"), Some("1"));
        assert!(rename(sd, 0, " ").is_err());
    }

    #[test]
    fn never_overwrites_a_stored_folder() {
        let card = tempfile::tempdir().unwrap();
        let sd = card.path();
        fs::create_dir_all(slot(sd, 0)).unwrap();
        title(sd, "00055d00");
        // the ini is missing, so it would claim slot 0 again
        switch(sd, 0).unwrap();
        assert!(slot(sd, 1).join("a/b/title/00040000/00055d00").is_dir());
    }
}
