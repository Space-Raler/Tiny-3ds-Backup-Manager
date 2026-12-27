// SPDX-License-Identifier: GPL-3.0-only

//! Finds games on an SD card: installed 3DS titles, .3ds/.cci/.cia files and
//! .nds files.

use crate::{
    config::contents::ConversionFormat,
    icons::{self, Icon},
    tools,
};
use anyhow::{Context, Result, anyhow, bail};
use std::{
    collections::HashMap,
    fs::{self, File},
    io::{self, Read, Seek, SeekFrom, Write},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    thread,
    time::Duration,
};

#[derive(Debug, Clone)]
pub struct Game3ds {
    pub name: String,
    pub info: String,
    pub size: u64,
    /// Set for game files, not for installed titles
    pub path: Option<PathBuf>,
    /// Set for installed titles
    pub title_id: Option<String>,
    /// False while the name is only a placeholder
    pub named: bool,
}

impl Game3ds {
    /// Matches part of the name or title ID, ignoring case
    pub fn matches_search(&self, term: &str) -> bool {
        let term = term.trim().to_lowercase();
        self.name.to_lowercase().contains(&term)
            || self
                .title_id
                .as_ref()
                .is_some_and(|id| id.to_lowercase().contains(&term))
    }
}

/// Deletes a DS game file from the card, and its save if asked. TWiLight Menu
/// keeps saves beside the game or in a "saves" folder there.
pub fn delete_ds(sd: &Path, game: &Path, delete_save: bool) -> Result<()> {
    if extension(game) != "nds" || !game.starts_with(sd) {
        bail!("only DS games on the SD card can be deleted here");
    }
    fs::remove_file(game).with_context(|| format!("could not delete {}", game.display()))?;
    if delete_save && let (Some(dir), Some(name)) = (game.parent(), game.file_stem()) {
        let mut file = name.to_os_string();
        file.push(".sav");
        for save in [dir.join(&file), dir.join("saves").join(&file)] {
            if save.is_file() {
                fs::remove_file(save)?;
            }
        }
    }
    Ok(())
}

/// FAT32 can't hold a file of 4 GiB or more
const MAX_FILE: u64 = u32::MAX as u64;

fn destination(src: &Path, sd: &Path, ext: &str) -> Result<PathBuf> {
    let folder = sd.join(match ext {
        "cia" => "cias",
        "nds" => "roms/nds",
        "3dsx" => "3ds",
        _ => "roms",
    });
    fs::create_dir_all(&folder)?;
    let stem = src.file_stem().context("The file has no name")?;
    let mut name = stem.to_os_string();
    name.push(format!(".{ext}"));
    let dest = folder.join(name);
    if dest.exists() {
        bail!("{} is already on the SD card", dest.display());
    }
    Ok(dest)
}

/// Flushes to the card this often, so the percentage follows the real writing
/// and not the computer's write cache
const SYNC_EVERY: u64 = 8 * 1024 * 1024;

fn copy_with_progress(src: &Path, dest: &Path, progress: &mut dyn FnMut(u8)) -> io::Result<()> {
    let mut input = File::open(src)?;
    let total = input.metadata()?.len().max(1);
    let mut output = File::create(dest)?;
    let mut buf = vec![0; 1024 * 1024];
    let (mut done, mut synced, mut shown) = (0, 0, None);

    loop {
        let read = input.read(&mut buf)?;
        if read == 0 {
            break;
        }
        output.write_all(&buf[..read])?;
        done += read as u64;
        if done - synced >= SYNC_EVERY {
            output.sync_data()?;
            synced = done;
        }
        // 100 is only reached once everything is on the card
        let percent = (done * 100 / total).min(99) as u8;
        if shown != Some(percent) {
            shown = Some(percent);
            progress(percent);
        }
    }

    output.sync_all()?;
    progress(100);
    Ok(())
}

/// Copies one of your game files to the SD card
pub fn add(src: &Path, sd: &Path, progress: &mut dyn FnMut(u8)) -> Result<String> {
    let ext = extension(src);
    if !matches!(ext.as_str(), "3ds" | "cci" | "cia" | "nds" | "3dsx") {
        bail!("Only .3ds, .cci, .cia, .nds and .3dsx files can be added");
    }
    if fs::metadata(src)?.len() > MAX_FILE {
        bail!("The file is too big for a FAT32 SD card");
    }
    let dest = destination(src, sd, &ext)?;
    let part = dest.with_extension("part");
    if let Err(e) = copy_with_progress(src, &part, progress).and_then(|()| fs::rename(&part, &dest))
    {
        let _ = fs::remove_file(&part);
        return Err(e.into());
    }
    Ok(format!("Copied to {}", dest.display()))
}

/// The converter shipped with the app, or else the user's PATH copy
fn tool(name: &str) -> PathBuf {
    tools::find(name).unwrap_or_else(|| name.into())
}

/// Converts CIA to CCI/3DS and back, including encrypted dumps, with
/// rom-converto. Makerom remains a fallback for decrypted files. `.3ds` and `.cci` are the same
/// cartridge image container here, so changing between those extensions only
/// copies the file.
/// The hidden `.<name>.<random>.tmp` files rom-converto writes next to `output`
fn scratch_files(output: &Path) -> Vec<PathBuf> {
    let (Some(folder), Some(name)) = (output.parent(), output.file_name()) else {
        return Vec::new();
    };
    let prefix = format!(".{}.", name.to_string_lossy());
    fs::read_dir(folder)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| {
            let name = e.file_name().to_string_lossy().into_owned();
            name.starts_with(&prefix) && name.ends_with(".tmp")
        })
        .map(|e| e.path())
        .collect()
}

/// How much the converter has written so far. It fills a scratch file and only
/// renames it to `output` at the end.
fn written_size(output: &Path) -> Option<u64> {
    if let Ok(metadata) = fs::metadata(output) {
        return Some(metadata.len());
    }
    scratch_files(output)
        .iter()
        // the path, not the entry: Windows listings lag behind a file being written
        .filter_map(|path| fs::metadata(path).ok())
        .map(|m| m.len())
        .max()
}

fn run_converter(
    command: &mut Command,
    source_size: u64,
    output_path: &Path,
    progress: &mut dyn FnMut(u8),
) -> Result<Option<()>> {
    let mut child = match command
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
    {
        Ok(child) => child,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(error.into()),
    };

    let stdout = child.stdout.take().expect("stdout was piped");
    let stderr = child.stderr.take().expect("stderr was piped");
    let stdout_reader = thread::spawn(move || {
        let mut stdout = stdout;
        let mut bytes = Vec::new();
        let _ = stdout.read_to_end(&mut bytes);
        bytes
    });
    let stderr_reader = thread::spawn(move || {
        let mut stderr = stderr;
        let mut bytes = Vec::new();
        let _ = stderr.read_to_end(&mut bytes);
        bytes
    });

    progress(0);
    let mut shown = 0u8;
    let status = loop {
        match child.try_wait()? {
            Some(status) => break status,
            None => {
                if let Some(written) = written_size(output_path) {
                    // Output size gives a useful estimate while the converter writes. Keep it
                    // below 100 because the only confirmed completion is a successful exit.
                    let estimated = written
                        .saturating_mul(100)
                        .checked_div(source_size.max(1))
                        .unwrap_or(0)
                        .min(95) as u8;
                    if estimated > shown {
                        shown = estimated;
                        progress(shown);
                    }
                }
                thread::sleep(Duration::from_millis(200));
            }
        }
    };
    let stdout = stdout_reader.join().unwrap_or_default();
    let stderr = stderr_reader.join().unwrap_or_default();
    if !status.success() {
        bail!(
            "converter failed: {}{}",
            String::from_utf8_lossy(&stdout),
            String::from_utf8_lossy(&stderr)
        );
    }
    Ok(Some(()))
}

pub fn convert(
    src: &Path,
    sd: &Path,
    target: ConversionFormat,
    progress: &mut dyn FnMut(u8),
) -> Result<PathBuf> {
    let source_ext = extension(src);
    let target_ext = target.extension();
    if !matches!(source_ext.as_str(), "cia" | "3ds" | "cci") {
        bail!("Only .cia, .3ds and .cci files can be converted");
    }
    let dest = destination(src, sd, target_ext)?;
    let part = dest.with_extension(format!("part.{target_ext}"));
    let is_cart = |ext: &str| matches!(ext, "3ds" | "cci");

    if source_ext == target_ext {
        bail!("The file is already in .{target_ext} format");
    }
    if is_cart(&source_ext) && is_cart(target_ext) {
        if fs::metadata(src)?.len() > MAX_FILE {
            bail!("The file is too big for a FAT32 SD card");
        }
        if let Err(e) =
            copy_with_progress(src, &part, progress).and_then(|()| fs::rename(&part, &dest))
        {
            let _ = fs::remove_file(&part);
            return Err(e.into());
        }
        return Ok(dest);
    }

    // rom-converto supports CIA <-> CCI/3DS and produces an explicit output
    // path. Its output extension selects .cci versus .3ds.
    // an interrupted run leaves these behind: they waste space on the card and
    // would be mistaken for this run's progress
    for leftover in scratch_files(&part) {
        let _ = fs::remove_file(leftover);
    }
    let source_size = fs::metadata(src)?.len();
    let mut rom_command = tools::command(tool("rom-converto"));
    rom_command.args(["ctr", "convert"]).arg(src).arg(&part);
    let result: Result<()> = match run_converter(&mut rom_command, source_size, &part, progress) {
        Ok(Some(())) => Ok(()),
        Ok(None) => {
            let flag = if target == ConversionFormat::Cia {
                "-ccitocia"
            } else {
                "-ciatocci"
            };
            let mut makerom_command = tools::command(tool("makerom"));
            makerom_command.arg(flag).arg(src).arg("-o").arg(&part);
            match run_converter(&mut makerom_command, source_size, &part, progress) {
                Ok(Some(())) => Ok(()),
                Ok(None) => Err(anyhow!(
                    "Could not find the bundled/PATH rom-converto or makerom converter"
                )),
                Err(error) => Err(error).context(
                    "makerom conversion failed. Encrypted dumps require rom-converto; this fallback needs decrypted input",
                ),
            }
        }
        Err(error) => Err(error).context("Could not run rom-converto"),
    };
    if let Err(error) = result {
        let _ = fs::remove_file(&part);
        return Err(error);
    }

    let too_big = fs::metadata(&part).is_ok_and(|m| m.len() > MAX_FILE);
    if !part.is_file() || too_big {
        let _ = fs::remove_file(&part);
        bail!("Conversion did not create a valid output file (FAT32 limit is 4 GiB)");
    }
    fs::rename(&part, &dest)?;
    progress(100);
    Ok(dest)
}

fn extension(path: &Path) -> String {
    path.extension()
        .unwrap_or_default()
        .to_string_lossy()
        .to_ascii_lowercase()
}

/// Fills in names read from the titles themselves, keeping the ones already known
pub fn apply_names(games: &mut [Game3ds], names: &HashMap<String, String>) {
    for game in games.iter_mut().filter(|g| !g.named) {
        if let Some(name) = game.title_id.as_ref().and_then(|id| names.get(id)) {
            game.name.clone_from(name);
            game.named = true;
        }
    }
    games.sort_by_key(|g| g.name.to_lowercase());
}

pub fn scan(root: &Path) -> Vec<Game3ds> {
    let mut games = Vec::new();

    // Game files in the root and the usual folders
    files(root, 0, &mut games);
    for folder in ["cia", "cias", "roms", "games", "3ds"] {
        files(&root.join(folder), 3, &mut games);
    }
    let names = title_names(root, &games);

    // Installed: Nintendo 3DS/<id0>/<id1>/title/00040000/<title id low>
    for id0 in dirs(&root.join("Nintendo 3DS")) {
        for id1 in dirs(&id0) {
            for title in dirs(&id1.join("title/00040000")) {
                if only_save(&title) {
                    continue;
                }
                let low = file_name(&title).to_ascii_uppercase();
                let id = format!("00040000{low}");
                games.push(Game3ds {
                    name: names
                        .get(&id)
                        .cloned()
                        .unwrap_or_else(|| format!("Installed game {id}")),
                    info: format!("Installed on the console  ·  {id}"),
                    size: dir_size(&title),
                    path: None,
                    named: names.contains_key(&id),
                    title_id: Some(id),
                });
            }
        }
    }

    games.sort_by_key(|g| g.name.to_lowercase());
    games
}

/// Title ID to name. Later sources win: built-in, CIA files, then titles3ds.txt
fn title_names(root: &Path, games: &[Game3ds]) -> HashMap<String, String> {
    let mut names = HashMap::from([("000400000F800100".to_string(), "FBI".to_string())]);

    for path in games.iter().filter_map(|g| g.path.as_deref()) {
        if extension(path) == "cia"
            && let Some((id, name)) = cia_title(path)
        {
            names.insert(id, name);
        }
    }

    // One "TITLEID=Name" per line, in the root of the SD card
    let user = fs::read_to_string(root.join("titles3ds.txt")).unwrap_or_default();
    for line in user.trim_start_matches('\u{feff}').lines() {
        if let Some((id, name)) = line.split_once('=')
            && !name.trim().is_empty()
        {
            names.insert(id.trim().to_ascii_uppercase(), name.trim().to_string());
        }
    }

    names
}

/// Icon of a game file, or of an installed title seen before
pub fn icon(data_dir: &Path, game: &Game3ds) -> Option<Icon> {
    let Some(path) = game.path.as_deref() else {
        return icons::load(data_dir, game.title_id.as_deref()?);
    };
    match extension(path).as_str() {
        "nds" => icons::from_nds(path),
        "3ds" | "cci" => icons::from_cartridge(path),
        "cia" => {
            let (id, mut file, smdh) = cia_smdh(path)?;
            let icon = icons::from_smdh(&read_at::<{ icons::SMDH_LEN }>(&mut file, smdh)?)?;
            // the installed title can use it too
            icons::save(data_dir, &id, &icon);
            Some(icon)
        }
        _ => None,
    }
}

/// Title ID and English name from a CIA's TMD and meta section
fn cia_title(path: &Path) -> Option<(String, String)> {
    let (id, mut file, smdh) = cia_smdh(path)?;
    // Entry 1 is English: a short description of 0x80 bytes of UTF-16
    let raw = read_at::<0x80>(&mut file, smdh + 8 + 0x200)?;
    let units = raw
        .as_chunks::<2>().0.iter()
        .map(|c| u16::from_le_bytes([c[0], c[1]]))
        .take_while(|&u| u != 0)
        .collect::<Vec<_>>();
    let name = String::from_utf16_lossy(&units).trim().to_string();
    (!name.is_empty()).then_some((id, name))
}

/// Title ID of a CIA and where its SMDH (icon and names) starts
fn cia_smdh(path: &Path) -> Option<(String, File, u64)> {
    let align = |n: u64| n.checked_next_multiple_of(64);
    let mut file = File::open(path).ok()?;
    let header = read_at::<0x20>(&mut file, 0)?;
    let word = |at: usize| {
        Some(u64::from(u32::from_le_bytes(
            header[at..at + 4].try_into().ok()?,
        )))
    };
    let (cert, ticket, tmd_size, meta_size) = (word(8)?, word(0xC)?, word(0x10)?, word(0x14)?);
    let content = u64::from_le_bytes(header[0x18..0x20].try_into().ok()?);

    let tmd = align(word(0)?)? + align(cert)? + align(ticket)?;
    // The title ID position depends on the signature type
    let signature = match u32::from_be_bytes(read_at(&mut file, tmd)?) {
        0x10000 | 0x10003 => 0x240,
        0x10001 | 0x10004 => 0x140,
        0x10002 | 0x10005 => 0x80,
        _ => return None,
    };
    let id = u64::from_be_bytes(read_at(&mut file, tmd + signature + 0x4C)?);

    // The SMDH (icon and names) is at 0x400 in the meta section, which is optional
    if meta_size < 0x400 + 0x408 {
        return None;
    }
    let meta = tmd
        .checked_add(align(tmd_size)?)?
        .checked_add(align(content)?)?;
    let smdh = meta.checked_add(0x400)?;
    if &read_at::<4>(&mut file, smdh)? != b"SMDH" {
        return None;
    }
    Some((format!("{id:016X}"), file, smdh))
}

/// What an uninstall that keeps the save leaves behind
pub(crate) fn only_save(title: &Path) -> bool {
    title.join("data").is_dir() && !title.join("content").is_dir()
}

fn dirs(path: &Path) -> Vec<PathBuf> {
    fs::read_dir(path)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()))
        .map(|e| e.path())
        .collect()
}

fn file_name(path: &Path) -> String {
    path.file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned()
}

fn dir_size(path: &Path) -> u64 {
    fs::read_dir(path)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| match e.metadata() {
            Ok(m) if m.is_dir() => dir_size(&e.path()),
            Ok(m) => m.len(),
            Err(_) => 0,
        })
        .sum()
}

fn files(dir: &Path, depth: u8, games: &mut Vec<Game3ds>) {
    for entry in fs::read_dir(dir).into_iter().flatten().flatten() {
        let path = entry.path();
        let Ok(meta) = entry.metadata() else { continue };
        if meta.is_dir() {
            if depth > 0 {
                files(&path, depth - 1, games);
            }
            continue;
        }
        let name = file_name(&path);
        // skip macOS metadata files
        if name.starts_with("._") {
            continue;
        }
        let info = match extension(&path).as_str() {
            "3ds" | "cci" => product_code(&path).map_or_else(
                || "Cartridge image".to_string(),
                |code| format!("Cartridge image, {code}"),
            ),
            "cia" => "CIA file, installable".to_string(),
            "nds" => "Nintendo DS game".to_string(),
            _ => continue,
        };
        games.push(Game3ds {
            name,
            info,
            size: meta.len(),
            path: Some(path),
            title_id: None,
            named: true,
        });
    }
}

fn read_at<const N: usize>(file: &mut File, offset: u64) -> Option<[u8; N]> {
    let mut buf = [0; N];
    file.seek(SeekFrom::Start(offset)).ok()?;
    file.read_exact(&mut buf).ok()?;
    Some(buf)
}

/// Product code (like CTR-P-AREE) from the first partition of an NCSD image
fn product_code(path: &Path) -> Option<String> {
    let mut file = File::open(path).ok()?;
    if &read_at::<4>(&mut file, 0x100)? != b"NCSD" {
        return None;
    }
    let partition = u64::from(u32::from_le_bytes(read_at(&mut file, 0x120)?)) * 0x200;
    let code = read_at::<16>(&mut file, partition + 0x150)?;
    let code = String::from_utf8_lossy(&code)
        .trim_end_matches('\0')
        .to_string();
    (!code.is_empty()).then_some(code)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn deletes_a_ds_game_and_optionally_its_save() {
        let card = tempfile::tempdir().unwrap();
        let sd = card.path();
        fs::create_dir_all(sd.join("saves")).unwrap();
        for file in ["a.nds", "b.nds", "saves/a.sav", "saves/b.sav", "c.cia"] {
            fs::write(sd.join(file), "x").unwrap();
        }
        delete_ds(sd, &sd.join("a.nds"), false).unwrap();
        delete_ds(sd, &sd.join("b.nds"), true).unwrap();
        assert!(!sd.join("a.nds").exists() && sd.join("saves/a.sav").exists());
        assert!(!sd.join("b.nds").exists() && !sd.join("saves/b.sav").exists());
        assert!(delete_ds(sd, &sd.join("c.cia"), true).is_err());
    }

    #[test]
    fn names_installed_titles() {
        let root = std::env::temp_dir().join(format!("names3ds-{}", std::process::id()));
        for low in ["00055d00", "00066e00"] {
            fs::create_dir_all(root.join("Nintendo 3DS/a/b/title/00040000").join(low)).unwrap();
        }
        // Minimal CIA: header, TMD at 0x40, no content, then meta
        let tmd_size = 0x200;
        let meta = 0x40 + tmd_size;
        let mut cia = vec![0; meta + 0x3AC0];
        cia[0..4].copy_from_slice(&0x20u32.to_le_bytes());
        cia[0x10..0x14].copy_from_slice(&(tmd_size as u32).to_le_bytes());
        cia[0x14..0x18].copy_from_slice(&0x3AC0u32.to_le_bytes());
        cia[0x40..0x44].copy_from_slice(&0x10004u32.to_be_bytes());
        cia[0x1CC..0x1D4].copy_from_slice(&0x0004_0000_0005_5D00u64.to_be_bytes());
        let smdh = meta + 0x400;
        cia[smdh..smdh + 4].copy_from_slice(b"SMDH");
        cia[smdh + 0x208..smdh + 0x20C].copy_from_slice(&[b'H', 0, b'i', 0]);
        fs::write(root.join("a.cia"), cia).unwrap();
        fs::write(root.join("titles3ds.txt"), "0004000000066e00 = Mine\n").unwrap();

        let mut games = scan(&root);
        assert!(games.iter().any(|g| {
            g.title_id.as_deref() == Some("0004000000055D00") && g.info.ends_with("055D00")
        }));
        let found = HashMap::from([
            ("0004000000055D00".to_string(), "From keys".to_string()),
            ("0004000000066E00".to_string(), "Ignored".to_string()),
        ]);
        apply_names(&mut games, &found);
        let renamed: Vec<_> = games.iter().map(|g| g.name.as_str()).collect();
        // names already known are kept
        assert_eq!(renamed, ["a.cia", "Hi", "Mine"]);

        let names: Vec<_> = scan(&root).into_iter().map(|g| g.name).collect();
        fs::remove_dir_all(&root).unwrap();

        assert_eq!(names, ["a.cia", "Hi", "Mine"]);
    }

    #[test]
    fn copies_with_a_percentage() {
        let pc = tempfile::tempdir().unwrap();
        let card = tempfile::tempdir().unwrap();
        let src = pc.path().join("big.cia");
        let data = (0..20_000_000u32).map(|i| i as u8).collect::<Vec<_>>();
        fs::write(&src, &data).unwrap();

        let mut seen = Vec::new();
        add(&src, card.path(), &mut |p| seen.push(p)).unwrap();

        assert_eq!(fs::read(card.path().join("cias/big.cia")).unwrap(), data);
        assert!(seen.len() > 10 && seen.is_sorted());
        assert_eq!(seen.last(), Some(&100));
    }

    #[test]
    fn copies_ds_games_to_roms_nds() {
        let pc = tempfile::tempdir().unwrap();
        let card = tempfile::tempdir().unwrap();
        let src = pc.path().join("Game.NDS");
        fs::write(&src, [1; 8]).unwrap();

        add(&src, card.path(), &mut |_| {}).unwrap();

        assert_eq!(
            fs::read(card.path().join("roms/nds/Game.nds")).unwrap(),
            [1; 8]
        );
        let games = scan(card.path());
        assert_eq!(games.len(), 1);
        assert_eq!(games[0].info, "Nintendo DS game");
    }

    #[test]
    fn finds_installed_and_files() {
        let root = std::env::temp_dir().join(format!("games3ds-{}", std::process::id()));
        let title = root.join("Nintendo 3DS/a/b/title/00040000/00055d00/content");
        fs::create_dir_all(&title).unwrap();
        fs::write(title.join("0.app"), [0; 10]).unwrap();
        fs::create_dir_all(root.join("cias")).unwrap();
        fs::write(root.join("cias/Test.cia"), [0; 4]).unwrap();
        fs::write(root.join("cias/._Test.cia"), [0; 4]).unwrap();

        // uninstalled, save kept
        fs::create_dir_all(root.join("Nintendo 3DS/a/b/title/00040000/00077f00/data")).unwrap();

        let games = scan(&root);
        fs::remove_dir_all(&root).unwrap();

        assert_eq!(games.len(), 2);
        assert_eq!(games[0].name, "Installed game 0004000000055D00");
        assert_eq!(games[0].size, 10);
        assert_eq!(games[1].name, "Test.cia");

        let mut games = games;
        let found = HashMap::from([("0004000000055D00".to_string(), "Real name".to_string())]);
        apply_names(&mut games, &found);
        assert_eq!(games[0].name, "Real name");
        assert!(games[0].matches_search(" real "));
        assert!(games[0].matches_search("00055d"));
        assert!(!games[1].matches_search("00055d"));
        assert!(games[1].matches_search(""));
    }
}

#[cfg(test)]
mod converter_progress_tests {
    use super::*;

    #[test]
    fn finds_only_this_outputs_scratch_files() {
        let dir = tempfile::tempdir().unwrap();
        for name in [
            ".game.part.cci.a1.tmp",
            ".other.part.cci.a1.tmp",
            "game.cci",
        ] {
            fs::write(dir.path().join(name), "x").unwrap();
        }
        assert_eq!(
            scratch_files(&dir.path().join("game.part.cci")),
            [dir.path().join(".game.part.cci.a1.tmp")]
        );
    }

    /// rom-converto writes to a hidden scratch file and renames it when done
    #[cfg(unix)]
    #[test]
    fn progress_moves_while_the_converter_uses_a_scratch_file() {
        let dir = tempfile::tempdir().unwrap();
        let out = dir.path().join("game.part.cci");
        let mut command = Command::new("sh");
        command.current_dir(dir.path()).args([
            "-c",
            "head -c 500 /dev/zero > .game.part.cci.a1B2.tmp; sleep 1; mv .game.part.cci.a1B2.tmp game.part.cci",
        ]);
        let mut seen = Vec::new();
        run_converter(&mut command, 1000, &out, &mut |p| seen.push(p)).unwrap();
        assert_eq!(seen, [0, 50]);
    }
}
