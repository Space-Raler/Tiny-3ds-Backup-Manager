// SPDX-License-Identifier: GPL-3.0-only

//! 3DS homebrew from <https://www.gamebrew.org/wiki/List_of_all_3DS_homebrew>

use crate::util::{
    http::{get_bytes, get_string, timeout},
    search::make_search_term,
};
use anyhow::{Context, Result, bail};
use scraper::{ElementRef, Html, Selector};
use serde::{Deserialize, Serialize};
use std::{
    fs,
    io::{Cursor, Read},
    path::{Component, Path, PathBuf},
    time::Duration,
};

const BASE: &str = "https://www.gamebrew.org";
pub const LIST_URL: &str = "https://www.gamebrew.org/wiki/List_of_all_3DS_homebrew";
const DOWNLOAD_PREFIX: &str = "https://dlhb.gamebrew.org/";

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Entry {
    pub title: String,
    pub page_url: String,
    pub description: String,
    pub category: String,
    pub kind: String,
    pub version: String,
    pub author: String,
}

impl Entry {
    /// Safe to use as a file or folder name
    pub fn slug(&self) -> String {
        let last = self.page_url.rsplit('/').next().unwrap_or_default();
        last.chars()
            .map(|c| {
                if c.is_ascii_alphanumeric() || c == '-' {
                    c
                } else {
                    '_'
                }
            })
            .collect()
    }

    pub fn matches_search(&self, lowercase_term: &str) -> bool {
        make_search_term(&[&self.title, &self.author, &self.kind]).contains(lowercase_term)
    }
}

/// What an entry's own page adds to the list
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Details {
    pub icon: Option<PathBuf>,
    pub download_url: Option<String>,
    /// Every download on the page, the first one isn't always the 3DS build
    pub download_urls: Vec<String>,
}

fn selector(css: &str) -> Selector {
    Selector::parse(css).expect("valid selector")
}

fn text_of(el: ElementRef<'_>) -> String {
    el.text()
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

fn absolute(url: &str) -> String {
    if url.starts_with('/') {
        format!("{BASE}{url}")
    } else {
        url.to_owned()
    }
}

/// Columns: Title, Description, Type, Version, Author(s), Updated
pub fn parse_list(html: &str) -> Vec<Entry> {
    let (cells, link) = (selector("td"), selector("a[href]"));
    let mut category = String::new();
    let mut entries = Vec::new();

    for el in Html::parse_document(html).select(&selector("h2, tr")) {
        if el.value().name() == "h2" {
            category = text_of(el).replace("[edit]", "").trim().to_owned();
            continue;
        }
        let tds = el.select(&cells).collect::<Vec<_>>();
        if tds.len() < 5 {
            continue;
        }
        let Some(href) = tds[0]
            .select(&link)
            .filter_map(|a| a.value().attr("href"))
            .find(|href| href.starts_with("/wiki/") || href.starts_with(&format!("{BASE}/wiki/")))
        else {
            continue;
        };
        entries.push(Entry {
            title: text_of(tds[0]),
            page_url: absolute(href),
            description: text_of(tds[1]),
            category: category.clone(),
            kind: text_of(tds[2]),
            version: text_of(tds[3]),
            author: text_of(tds[4]),
        });
    }
    entries
}

/// Returns the icon URL and the download URLs of an entry page
pub fn parse_page(html: &str) -> (Option<String>, Vec<String>) {
    let doc = Html::parse_document(html);
    let icon = doc
        .select(&selector("meta[property='og:image']"))
        .filter_map(|m| m.value().attr("content"))
        .map(absolute)
        .find(|url| !url.contains("Gb-logo"));
    let mut downloads: Vec<String> = Vec::new();
    for href in doc
        .select(&selector("a[href]"))
        .filter_map(|a| a.value().attr("href"))
        .filter(|href| href.starts_with(DOWNLOAD_PREFIX))
    {
        if !downloads.iter().any(|d| d == href) {
            downloads.push(href.to_owned());
        }
    }
    (icon, downloads)
}

/// The list, cached for a day
pub fn load_list(data_dir: &Path, force_refresh: bool) -> Result<Vec<Entry>> {
    let cache = data_dir.join("gamebrew-3ds.json");
    let cached = || -> Result<Vec<Entry>> { Ok(serde_json::from_slice(&fs::read(&cache)?)?) };
    let fresh = fs::metadata(&cache)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.elapsed().ok())
        .is_some_and(|age| age < Duration::from_hours(24));
    if fresh
        && !force_refresh
        && let Ok(list) = cached()
    {
        return Ok(list);
    }

    let downloaded = get_string(LIST_URL, timeout::GENERIC_API).and_then(|html| {
        let list = parse_list(&html);
        if list.is_empty() {
            bail!("no homebrew found on the page, gamebrew may have changed its layout");
        }
        fs::write(&cache, serde_json::to_vec(&list)?)?;
        Ok(list)
    });
    // an old list is better than none
    downloaded.or_else(|e| cached().map_err(|_| e))
}

/// Icon and download link of one entry, cached on disk
pub fn load_details(data_dir: &Path, entry: &Entry) -> Result<Details> {
    let dir = data_dir.join("gamebrew");
    let meta = dir.join(format!("{}.json", entry.slug()));
    // caches from older versions fail to parse and are fetched again
    if let Ok(bytes) = fs::read(&meta)
        && let Ok(mut details) = serde_json::from_slice::<Details>(&bytes)
    {
        // the saved path may point to an older data folder
        details.icon = details.icon.and_then(|p| Some(dir.join(p.file_name()?)));
        return Ok(details);
    }

    let (icon_url, download_urls) = parse_page(&get_string(&entry.page_url, timeout::GENERIC_API)?);
    fs::create_dir_all(&dir)?;
    let mut complete = true;
    let icon = icon_url.and_then(|url| match get_bytes(&url, timeout::GENERIC_API) {
        Ok(bytes) => {
            // the GUI picks its decoder by extension
            let path = dir.join(format!("{}.{}", entry.slug(), image_extension(&bytes)?));
            complete = fs::write(&path, bytes).is_ok();
            complete.then_some(path)
        }
        Err(_) => {
            complete = false;
            None
        }
    });
    let details = Details {
        icon,
        download_url: download_urls.first().cloned(),
        download_urls,
    };
    if complete {
        fs::write(meta, serde_json::to_vec(&details)?)?;
    }
    Ok(details)
}

/// `None` for formats the GUI can't show
fn image_extension(bytes: &[u8]) -> Option<&'static str> {
    match bytes {
        [0x89, b'P', b'N', b'G', ..] => Some("png"),
        [0xFF, 0xD8, 0xFF, ..] => Some("jpg"),
        [b'G', b'I', b'F', b'8', ..] => Some("gif"),
        _ => None,
    }
}

fn extension(path: &Path) -> String {
    path.extension()
        .map(|e| e.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default()
}

fn is_safe(path: &Path) -> bool {
    path.components().all(|c| matches!(c, Component::Normal(_)))
}

/// Decides where each archive file goes on the SD card:
/// .cia to /cias, a ready made 3ds folder as is, otherwise the .3dsx folder to /3ds/<slug>
fn place(files: Vec<(PathBuf, Vec<u8>)>, slug: &str) -> Vec<(PathBuf, Vec<u8>)> {
    // folders holding a .3dsx, outermost first
    let mut app_dirs = files
        .iter()
        .filter(|(p, _)| extension(p) == "3dsx")
        .filter_map(|(p, _)| p.parent().map(Path::to_path_buf))
        .collect::<Vec<_>>();
    app_dirs.sort_by_key(|d| d.components().count());

    files
        .into_iter()
        .filter_map(|(path, data)| {
            if !is_safe(&path) {
                return None;
            }
            if extension(&path) == "cia" {
                return Some((Path::new("cias").join(path.file_name()?), data));
            }
            let parts = path.components().collect::<Vec<_>>();
            if let Some(i) = parts.iter().position(|c| c.as_os_str() == "3ds")
                && i + 1 < parts.len()
            {
                return Some((parts[i..].iter().collect(), data));
            }
            let rest = app_dirs.iter().find_map(|d| path.strip_prefix(d).ok())?;
            Some((Path::new("3ds").join(slug).join(rest), data))
        })
        .collect()
}

fn unpack(bytes: Vec<u8>, url: &str) -> Result<Vec<(PathBuf, Vec<u8>)>> {
    let name = url.rsplit('/').next().context("bad download link")?;
    let mut files = Vec::new();
    match extension(Path::new(name)).as_str() {
        "3dsx" | "cia" => files.push((PathBuf::from(name), bytes)),
        "zip" => {
            let mut zip = zip::ZipArchive::new(Cursor::new(bytes))?;
            for i in 0..zip.len() {
                let mut entry = zip.by_index(i)?;
                if entry.is_file() {
                    let path = entry.enclosed_name().context("unsafe path in zip")?;
                    let mut data = Vec::new();
                    entry.read_to_end(&mut data)?;
                    files.push((path, data));
                }
            }
        }
        "7z" => {
            let mut archive = sevenz_rust2::ArchiveReader::new(
                Cursor::new(bytes),
                sevenz_rust2::Password::empty(),
            )?;
            archive.for_each_entries(|entry, reader| {
                let mut data = Vec::new();
                reader.read_to_end(&mut data)?;
                if !entry.is_directory() {
                    files.push((PathBuf::from(entry.name().replace('\\', "/")), data));
                }
                Ok(true)
            })?;
        }
        other => bail!("can't unpack .{other} files, open the page and install it by hand"),
    }
    // some downloads only hold more archives, open those too
    let installable = |(p, _): &(PathBuf, _)| matches!(extension(p).as_str(), "3dsx" | "cia");
    if !files.iter().any(installable) {
        for (path, data) in std::mem::take(&mut files) {
            if matches!(extension(&path).as_str(), "zip" | "7z") {
                let dir = path.with_extension("");
                let inner = unpack(data, &path.to_string_lossy())?;
                files.extend(inner.into_iter().map(|(p, d)| (dir.join(p), d)));
            } else {
                files.push((path, data));
            }
        }
    }
    Ok(files)
}

/// Takes a `.cia` and installs it on the console's SD card. Returns false to
/// have the file copied to /cias instead.
pub type CiaInstaller<'a> = dyn FnMut(&Path) -> Result<bool> + 'a;

/// The two kinds of app a download can hold
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Format {
    /// .3dsx and its data, run from the Homebrew Launcher
    Threedsx,
    /// .cia, installed to the HOME Menu
    Cia,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    Installed(String),
    /// The download has both kinds, call `install` again with one of them
    Choose(String),
}

type Files = Vec<(PathBuf, Vec<u8>)>;

fn has(files: &Files, format: Format) -> bool {
    let wanted = match format {
        Format::Threedsx => "3dsx",
        Format::Cia => "cia",
    };
    files.iter().any(|(p, _)| extension(p) == wanted)
}

/// Adds the files of a further download if it has a kind still missing
fn merge(files: &mut Files, more: Files) {
    for format in [Format::Threedsx, Format::Cia] {
        if !has(files, format) && has(&more, format) {
            let cia = format == Format::Cia;
            files.extend(
                more.iter()
                    .filter(|(p, _)| (extension(p) == "cia") == cia)
                    .cloned(),
            );
        }
    }
}

fn write_to_sd(
    sd: &Path,
    files: Files,
    install_cia: &mut CiaInstaller<'_>,
) -> Result<(usize, usize, Vec<String>)> {
    let temp = tempfile::tempdir()?;
    let (mut copied, mut installed, mut errors) = (0, 0, Vec::new());
    for (path, data) in files {
        if extension(&path) == "cia" {
            let staged = temp.path().join(path.file_name().context("invalid path")?);
            fs::write(&staged, &data)?;
            match install_cia(&staged) {
                Ok(true) => {
                    installed += 1;
                    continue;
                }
                Ok(false) => {}
                // still copy it, so it can be installed on the console
                Err(e) => errors.push(format!("{e:#}")),
            }
        }
        let dest = sd.join(path);
        fs::create_dir_all(dest.parent().context("invalid path")?)?;
        fs::write(dest, data)?;
        copied += 1;
    }
    Ok((copied, installed, errors))
}

/// Puts a download that can't be installed into /downloads/<slug>, unpacked if possible
fn save_download(sd: &Path, bytes: Vec<u8>, url: &str, slug: &str) -> Result<()> {
    let name = url.rsplit('/').next().context("bad download link")?;
    let files = match unpack(bytes.clone(), url) {
        Ok(files) if !files.is_empty() => files,
        _ => vec![(PathBuf::from(name), bytes)],
    };
    let root = sd.join("downloads").join(slug);
    for (path, data) in files {
        if !is_safe(&path) {
            continue;
        }
        let dest = root.join(path);
        fs::create_dir_all(dest.parent().context("invalid path")?)?;
        fs::write(dest, data)?;
    }
    Ok(())
}

pub fn install(
    data_dir: &Path,
    sd: &Path,
    entry: &Entry,
    choice: Option<Format>,
    install_cia: &mut CiaInstaller<'_>,
) -> Result<Outcome> {
    let urls = load_details(data_dir, entry)?.download_urls;
    if urls.is_empty() {
        bail!("no download on this page, open it to see where to get it");
    }
    let slug = entry.slug();
    let (mut files, mut fallback, mut failure) = (Files::new(), None, None);
    for url in &urls {
        let bytes = match get_bytes(url, timeout::GENERIC_DOWNLOAD) {
            Ok(bytes) => bytes,
            Err(e) => {
                failure = Some(e);
                continue;
            }
        };
        match unpack(bytes.clone(), url) {
            Ok(unpacked) => merge(&mut files, place(unpacked, &slug)),
            // e.g. a .rar, which can still be saved as it is
            Err(e) => failure = Some(e),
        }
        if has(&files, Format::Threedsx) && has(&files, Format::Cia) {
            break;
        }
        fallback.get_or_insert((bytes, url));
    }
    if files.is_empty() {
        let Some((bytes, url)) = fallback else {
            return Err(failure.context("download failed")?);
        };
        save_download(sd, bytes, url, &slug)?;
        return Ok(Outcome::Installed(format!(
            "{} has no .3dsx or .cia, so it was saved to /downloads/{slug}. Open its page to see how to use it",
            entry.title
        )));
    }
    if has(&files, Format::Threedsx) && has(&files, Format::Cia) {
        let Some(choice) = choice else {
            return Ok(Outcome::Choose(slug));
        };
        files.retain(|(p, _)| (extension(p) == "cia") == (choice == Format::Cia));
    }
    let (copied, installed, errors) = write_to_sd(sd, files, install_cia)?;
    if !errors.is_empty() {
        bail!(
            "{}: direct install failed, the .cia was copied to /cias instead. {}",
            entry.title,
            errors.join(" ")
        );
    }
    Ok(Outcome::Installed(match installed {
        0 => format!("Installed {} ({copied} files)", entry.title),
        _ => format!(
            "Installed {} to the console. Now run custom-install-finalize on the 3DS",
            entry.title
        ),
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    const LIST: &str = r#"<h2><span>Applications</span></h2><table>
        <tr><th>Title</th><th>Description</th><th>Type</th><th>Version</th><th>Author(s)</th><th>Updated</th></tr>
        <tr><td><a href="/wiki/Yuki_FM_3DS" title="x">Yuki FM</a></td><td>File manager.</td>
            <td>File Browsers</td><td>2016</td><td>skiptirengu</td><td>2016/08/27</td></tr></table>
        <h2>Games</h2><table><tr><td><a href="/wiki/SM64_3DS">Super Mario 64</a></td><td>Port.</td>
            <td>Platform</td><td>2021</td><td>sm64-port</td><td>2021/08/21</td></tr></table>"#;

    #[test]
    fn reads_the_list_by_section() {
        let list = parse_list(LIST);
        assert_eq!(list.len(), 2);
        assert_eq!(list[0].title, "Yuki FM");
        assert_eq!(
            list[0].page_url,
            "https://www.gamebrew.org/wiki/Yuki_FM_3DS"
        );
        assert_eq!(list[1].category, "Games");
    }

    #[test]
    fn reads_icon_and_download() {
        let html = r#"<meta property="og:image" content="https://www.gamebrew.org/images/6/69/Yukifm2.png">
            <a href="https://github.com/x/y">src</a>
            <a href="https://dlhb.gamebrew.org/3dshomebrews/yukifm.7z">dl</a>"#;
        let (icon, download) = parse_page(html);
        assert!(icon.unwrap().ends_with("Yukifm2.png"));
        assert!(download[0].ends_with("yukifm.7z"));
    }

    #[test]
    fn names_icons_by_content() {
        assert_eq!(image_extension(b"\x89PNG\r\n"), Some("png"));
        assert_eq!(image_extension(b"<svg/>"), None);
    }

    fn placed(names: &[&str]) -> Vec<String> {
        let files = names.iter().map(|n| (PathBuf::from(n), vec![])).collect();
        place(files, "app")
            .into_iter()
            .map(|(p, _)| p.to_string_lossy().replace('\\', "/"))
            .collect()
    }

    #[test]
    fn sorts_archive_files_onto_the_card() {
        assert_eq!(placed(&["a/b.cia", "readme.txt"]), ["cias/b.cia"]);
        assert_eq!(placed(&["pkg/3ds/foo/foo.3dsx"]), ["3ds/foo/foo.3dsx"]);
        assert_eq!(
            placed(&["foo/foo.3dsx", "foo/data/x.bin", "other.txt"]),
            ["3ds/app/foo.3dsx", "3ds/app/data/x.bin"]
        );
        assert!(placed(&["../x.cia", "notes.txt"]).is_empty());
    }

    fn downloaded(name: &str) -> Files {
        place(vec![(PathBuf::from(name), vec![1])], "app")
    }

    #[test]
    fn installs_a_direct_download() {
        let sd = tempfile::tempdir().unwrap();
        write_to_sd(sd.path(), downloaded("app.3dsx"), &mut |_| Ok(false)).unwrap();
        assert!(sd.path().join("3ds/app/app.3dsx").is_file());
    }

    #[test]
    fn sends_cias_to_the_installer() {
        let sd = tempfile::tempdir().unwrap();
        let done =
            write_to_sd(sd.path(), downloaded("app.cia"), &mut |p| Ok(p.is_file())).unwrap();
        assert_eq!((done.0, done.1), (0, 1));
        assert!(!sd.path().join("cias").exists());

        let done = write_to_sd(sd.path(), downloaded("app.cia"), &mut |_| bail!("no")).unwrap();
        assert_eq!((done.0, done.1, done.2.len()), (1, 0, 1));
        assert!(sd.path().join("cias/app.cia").is_file());
    }

    #[test]
    fn collects_both_kinds_from_separate_downloads() {
        let mut files = downloaded("app.3dsx");
        merge(&mut files, downloaded("app.cia"));
        merge(&mut files, downloaded("old.cia"));
        assert!(has(&files, Format::Threedsx) && has(&files, Format::Cia));
        assert_eq!(files.len(), 2);
    }

    #[test]
    fn keeps_downloads_it_cannot_install() {
        let sd = tempfile::tempdir().unwrap();
        let url = "https://dlhb.gamebrew.org/x/game.nds";
        save_download(sd.path(), vec![1], url, "game").unwrap();
        assert!(sd.path().join("downloads/game/game.nds").is_file());
    }

    /// Needs internet: `cargo test -p backup-core live_gamebrew -- --ignored`
    #[test]
    #[ignore]
    fn live_gamebrew() {
        let dir = tempfile::tempdir().unwrap();
        let list = load_list(dir.path(), true).unwrap();
        assert!(list.len() > 100, "only {} entries", list.len());
        let found = list
            .iter()
            .take(5)
            .map(|e| load_details(dir.path(), e).unwrap());
        assert!(
            found
                .into_iter()
                .any(|d| d.icon.is_some() && d.download_url.is_some())
        );
    }
}
