// SPDX-License-Identifier: GPL-3.0-only

//! 3DS HOME Menu themes from Themezer, added to the SD card for Anemone3DS

use crate::util::http::{get_bytes, get_string, timeout};
use anyhow::{Context, Result, bail};
use serde_json::Value;
use std::{
    fs,
    path::{Path, PathBuf},
};

pub const SITE: &str = "https://themezer.net/3ds/themes";

/// The listing Themezer serves its own 3DS app, Themezer-3DS
const API: &str = "https://3ds.themezer.net/app/v1";

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Sort {
    #[default]
    Popular,
    Trending,
    Newest,
}

impl Sort {
    fn key(self) -> &'static str {
        match self {
            Sort::Popular => "most-downloaded",
            Sort::Trending => "most-trending",
            Sort::Newest => "newest",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Theme {
    pub id: String,
    pub name: String,
    pub author: String,
    pub description: String,
    pub download_url: String,
    preview_urls: Vec<String>,
    filename: String,
}

#[derive(Debug, Clone, Default)]
pub struct Page {
    pub themes: Vec<Theme>,
    pub page: usize,
    pub pages: usize,
}

fn encode(text: &str) -> String {
    text.bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' => {
                char::from(b).to_string()
            }
            _ => format!("%{b:02X}"),
        })
        .collect()
}

/// A zip name that is safe on FAT32
fn zip_name(name: &str) -> String {
    let stem = name.trim();
    let stem = stem
        .strip_suffix(".zip")
        .unwrap_or(stem)
        .chars()
        .map(|c| {
            if c.is_control() || r#"<>:"/\|?*"#.contains(c) {
                '_'
            } else {
                c
            }
        })
        .take(150)
        .collect::<String>();
    format!("{}.zip", stem.trim_matches(['.', ' ']))
}

pub fn parse_page(json: &str) -> Result<Page> {
    let root: Value = serde_json::from_str(json).context("Themezer sent something unexpected")?;
    let items = root["items"]
        .as_array()
        .context("Themezer sent no theme list, its API may have changed")?;
    let number = |key: &str| root[key].as_u64().unwrap_or(1).max(1) as usize;

    let themes = items
        .iter()
        .filter_map(|item| {
            let text = |key: &str| item[key].as_str().unwrap_or_default().trim().to_owned();
            let id = match &item["hexId"] {
                Value::String(s) if !s.is_empty() => s.clone(),
                _ => match &item["id"] {
                    Value::String(s) => s.clone(),
                    Value::Number(n) => n.to_string(),
                    _ => return None,
                },
            };
            // used in file names
            let id = id
                .chars()
                .filter(char::is_ascii_alphanumeric)
                .collect::<String>();
            let download_url = text("downloadUrl");
            if id.is_empty() || !download_url.starts_with("https://") {
                return None;
            }
            let (name, author) = (text("name"), text("author"));
            let mut filename = text("canonicalFilename");
            if filename.is_empty() {
                filename = text("filename");
            }
            if filename.is_empty() {
                filename = format!("{name} by {author} (Themezer-{id})");
            }
            Some(Theme {
                preview_urls: [text("previewUrl"), text("iconUrl")]
                    .into_iter()
                    .filter(|url| url.starts_with("https://"))
                    .collect(),
                filename: zip_name(&filename),
                description: text("description"),
                id,
                name,
                author,
                download_url,
            })
        })
        .collect();

    Ok(Page {
        themes,
        page: number("page"),
        pages: number("pages"),
    })
}

/// `page` starts at 1
pub fn fetch_page(page: usize, search: &str, sort: Sort) -> Result<Page> {
    let url = format!(
        "{API}/themes?page={page}&q={}&sort={}",
        encode(search),
        sort.key()
    );
    parse_page(&get_string(&url, timeout::GENERIC_API)?)
}

/// The preview image of a theme, cached on disk
pub fn preview(data_dir: &Path, theme: &Theme) -> Option<PathBuf> {
    let dir = data_dir.join("themezer");
    for ext in ["png", "jpg", "gif"] {
        let path = dir.join(format!("{}.{ext}", theme.id));
        if path.is_file() {
            return Some(path);
        }
    }
    fs::create_dir_all(&dir).ok()?;
    theme.preview_urls.iter().find_map(|url| {
        let bytes = get_bytes(url, timeout::GENERIC_API).ok()?;
        let ext = match bytes.as_slice() {
            [0x89, b'P', b'N', b'G', ..] => "png",
            [0xFF, 0xD8, 0xFF, ..] => "jpg",
            [b'G', b'I', b'F', b'8', ..] => "gif",
            _ => return None,
        };
        let path = dir.join(format!("{}.{ext}", theme.id));
        fs::write(&path, bytes).ok()?;
        Some(path)
    })
}

/// Downloads a theme and puts it in /Themes
pub fn install(sd: &Path, theme: &Theme) -> Result<String> {
    let bytes = get_bytes(&theme.download_url, timeout::GENERIC_DOWNLOAD)?;
    let temp = tempfile::tempdir()?;
    let zip = temp.path().join(&theme.filename);
    fs::write(&zip, bytes)?;
    add(sd, &zip)
}

/// Names of the themes in /Themes: zips, and unpacked theme folders
pub fn installed(sd: &Path) -> Vec<String> {
    let mut names = fs::read_dir(sd.join("Themes"))
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|entry| {
            let path = entry.path();
            let name = entry.file_name().to_string_lossy().into_owned();
            // skip macOS metadata files
            if name.starts_with("._") {
                None
            } else if path.join("body_LZ.bin").is_file() {
                Some(name)
            } else if path
                .extension()
                .is_some_and(|e| e.eq_ignore_ascii_case("zip"))
            {
                Some(path.file_stem()?.to_string_lossy().into_owned())
            } else {
                None
            }
        })
        .collect::<Vec<_>>();
    names.sort_by_key(|n| n.to_lowercase());
    names
}

/// Copies a theme zip to /Themes, where Anemone3DS looks for it
pub fn add(sd: &Path, source: &Path) -> Result<String> {
    let name = source.file_name().context("not a file")?;
    let shown = name.to_string_lossy().into_owned();
    let file = fs::File::open(source).with_context(|| format!("can't open {shown}"))?;
    let zip = zip::ZipArchive::new(file).with_context(|| format!("{shown} is not a zip"))?;
    if !zip
        .file_names()
        .any(|n| n.is_ok_and(|n| n.eq_ignore_ascii_case("body_LZ.bin")))
    {
        bail!("{shown} is not a theme (body_LZ.bin is missing)");
    }
    let dir = sd.join("Themes");
    fs::create_dir_all(&dir)?;
    fs::copy(source, dir.join(name))?;
    Ok(shown)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    #[test]
    fn reads_a_themezer_page() {
        let json = r#"{"page":2,"pages":5,"items":[
            {"id":1,"hexId":"1A2D6","name":"Night ","author":"me",
             "downloadUrl":"https://3ds.themezer.net/app/v1/themes/1A2D6/download",
             "filename":"a/b: c.zip","previewUrl":"https://x/p.png"},
            {"id":"2","name":"No download"}]}"#;
        let page = parse_page(json).unwrap();
        assert_eq!((page.page, page.pages, page.themes.len()), (2, 5, 1));
        assert_eq!(page.themes[0].name, "Night");
        assert_eq!(page.themes[0].filename, "a_b_ c.zip");
        assert!(parse_page("<html>").is_err());
        assert_eq!(encode("a b&c"), "a%20b%26c");
    }

    #[test]
    fn adds_only_themes() {
        let pc = tempfile::tempdir().unwrap();
        let card = tempfile::tempdir().unwrap();
        let bad = pc.path().join("page.zip");
        fs::write(&bad, "<html>").unwrap();
        assert!(add(card.path(), &bad).is_err());

        let good = pc.path().join("night.zip");
        let mut zip = zip::ZipWriter::new(fs::File::create(&good).unwrap());
        zip.start_file("body_LZ.bin", zip::write::SimpleFileOptions::default())
            .unwrap();
        zip.write_all(b"x").unwrap();
        zip.finish().unwrap();
        add(card.path(), &good).unwrap();
        assert!(card.path().join("Themes/night.zip").is_file());
    }
}
