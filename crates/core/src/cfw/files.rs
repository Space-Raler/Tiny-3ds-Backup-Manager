// SPDX-License-Identifier: GPL-3.0-only

//! Downloads what each method needs and places it on the SD card

use super::{CfwStatus, Method, Model, SystemVersion, detect, methods};
use crate::util::http::{get_bytes, timeout};
use anyhow::{Context, Result, bail};
use std::{
    fs,
    io::{Cursor, Read},
    path::{Path, PathBuf},
};
use zip::ZipArchive;

const SAFEB9S: &str = "https://github.com/d0k3/SafeB9SInstaller/releases/download/v0.0.7/SafeB9SInstaller-20170605-122940.zip";
const BOOT9STRAP: &str =
    "https://github.com/SciresM/boot9strap/releases/download/1.4/boot9strap-1.4.zip";
const OTHERAPP: &str =
    "https://github.com/TuxSH/universal-otherapp/releases/latest/download/otherapp.bin";
const LUMA_API: &str = "https://api.github.com/repos/LumaTeam/Luma3DS/releases/latest";
const MSET9_API: &str = "https://api.github.com/repos/hacks-guide/MSET9/releases/latest";
const FINALIZE: &str = "https://github.com/hacks-guide/finalize/releases/latest/download/";

#[derive(Debug, PartialEq, Eq)]
enum Source {
    /// Saved as this path
    File(String, &'static str),
    /// Every entry goes to the SD root
    Zip(String),
    /// Same, with the URL looked up in the latest GitHub release
    LatestZip(&'static str),
    /// Only these entries, each saved as the paired path
    Pick(String, &'static [(&'static str, &'static str)]),
}

fn region_name(region: char) -> &'static str {
    match region {
        'U' => "usa",
        'E' => "eur",
        'J' => "jpn",
        'K' => "kor",
        'C' => "cnh",
        _ => "twn",
    }
}

fn soundhax_url(model: Model, v: SystemVersion) -> Result<String> {
    let base = format!(
        "https://github.com/nedwill/soundhax/raw/master/soundhax-{}",
        region_name(v.region)
    );
    if model == Model::New {
        return Ok(format!("{base}-n3ds.m4a"));
    }
    if v.major <= 2 && matches!(v.region, 'K' | 'C' | 'T') {
        bail!("There is no Soundhax file for this version and region, see the guide");
    }
    let file_version = match v.major {
        1 => "pre2.1",
        2 if v.minor == 1 && v.nver < 4 => "pre2.1",
        2 => "v2.1and2.2",
        3 | 4 => "v3.xand4.x",
        _ => "post5.0",
    };
    Ok(format!("{base}-o3ds-{file_version}.m4a"))
}

fn skaterhax_url(v: SystemVersion) -> String {
    let file_version = match v.region {
        'U' if v.minor == 17 => "v11.17",
        'U' | 'K' => "pre17",
        _ => "all",
    };
    format!(
        "https://hacksguidewiki.sfo3.digitaloceanspaces.com/hacksguidewiki/Super-skaterhax-{}-{file_version}.zip",
        region_name(v.region)
    )
}

fn sources(method: Method, model: Model, v: SystemVersion) -> Result<Vec<Source>> {
    use Source::{File, LatestZip, Pick, Zip};

    let boot9strap = || {
        [
            Pick(
                BOOT9STRAP.into(),
                &[
                    ("boot9strap.firm", "boot9strap/boot9strap.firm"),
                    ("boot9strap.firm.sha", "boot9strap/boot9strap.firm.sha"),
                ],
            ),
            Pick(
                SAFEB9S.into(),
                &[("SafeB9SInstaller.bin", "SafeB9SInstaller.bin")],
            ),
            LatestZip(LUMA_API),
        ]
    };

    Ok(match method {
        Method::Soundhax => {
            let mut list = vec![
                File(soundhax_url(model, v)?, "soundhax.m4a"),
                File(OTHERAPP.into(), "otherapp.bin"),
            ];
            list.extend(boot9strap());
            list
        }
        Method::SslothBrowser => {
            let mut list = vec![File(OTHERAPP.into(), "arm11code.bin")];
            list.extend(boot9strap());
            list
        }
        Method::Safecerthax => boot9strap().into(),
        // The guide's zip is self-contained
        Method::SuperSkaterhax => vec![Zip(skaterhax_url(v))],
        Method::Mset9 => vec![LatestZip(MSET9_API)],
    })
}

/// Picks the release asset that is a zip
fn latest_zip_url(json: &[u8]) -> Result<String> {
    let release: serde_json::Value = serde_json::from_slice(json)?;
    release["assets"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|a| a["browser_download_url"].as_str())
        .find(|url| url.ends_with(".zip"))
        .map(str::to_owned)
        .context("the latest release has no zip file")
}

type Staged = Vec<(PathBuf, Vec<u8>)>;

fn unpack(bytes: Vec<u8>, picks: Option<&[(&str, &str)]>, out: &mut Staged) -> Result<()> {
    let mut archive = ZipArchive::new(Cursor::new(bytes))?;
    let before = out.len();
    for i in 0..archive.len() {
        let mut entry = archive.by_index(i)?;
        if !entry.is_file() {
            continue;
        }
        let name = entry.enclosed_name().context("unsafe path in zip")?;
        let dest = match picks {
            None => name,
            Some(picks) => match picks.iter().find(|(from, _)| Path::new(from) == name) {
                Some((_, to)) => PathBuf::from(to),
                None => continue,
            },
        };
        let mut data = Vec::new();
        entry.read_to_end(&mut data)?;
        out.push((dest, data));
    }
    let got = out.len() - before;
    if got == 0 || picks.is_some_and(|p| got != p.len()) {
        bail!("a downloaded archive is missing expected files");
    }
    Ok(())
}

/// Everything is downloaded before the card is touched, so a failure writes nothing
fn stage(sources: Vec<Source>, fetch: impl Fn(&str) -> Result<Vec<u8>>) -> Result<Staged> {
    let mut out = Staged::new();
    for source in sources {
        match source {
            Source::File(url, dest) => out.push((dest.into(), fetch(&url)?)),
            Source::Zip(url) => unpack(fetch(&url)?, None, &mut out)?,
            Source::LatestZip(api) => {
                let url = latest_zip_url(&fetch(api)?)?;
                unpack(fetch(&url)?, None, &mut out)?;
            }
            Source::Pick(url, picks) => unpack(fetch(&url)?, Some(picks), &mut out)?,
        }
    }
    Ok(out)
}

fn write(sd: &Path, staged: Staged) -> Result<usize> {
    let count = staged.len();
    for (path, data) in staged {
        let dest = sd.join(path);
        fs::create_dir_all(dest.parent().context("invalid path")?)?;
        fs::write(&dest, data).with_context(|| format!("writing {}", dest.display()))?;
    }
    Ok(count)
}

fn fetch(url: &str) -> Result<Vec<u8>> {
    get_bytes(url, timeout::GENERIC_DOWNLOAD)
}

pub fn install_method_files(
    sd: &Path,
    method: Method,
    model: Model,
    version: SystemVersion,
) -> Result<String> {
    if !methods(model, version)?.contains(&method) {
        bail!("{} does not work on this console", method.name());
    }
    if detect(sd).status == CfwStatus::Installed {
        bail!("This SD card shows CFW is already installed, so nothing was written");
    }
    let count = write(sd, stage(sources(method, model, version)?, fetch)?)?;
    Ok(format!(
        "Copied {count} files for {} to the SD card",
        method.name()
    ))
}

fn finalize_sources() -> Vec<Source> {
    vec![
        Source::File(format!("{FINALIZE}finalize.romfs"), "finalize.romfs"),
        Source::File(
            format!("{FINALIZE}x_finalize_helper.firm"),
            "luma/payloads/x_finalize_helper.firm",
        ),
    ]
}

/// The finalize script and its helper payload
pub fn install_finalize_files(sd: &Path) -> Result<String> {
    let count = write(sd, stage(finalize_sources(), fetch)?)?;
    Ok(format!("Copied {count} finalize files to the SD card"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    use zip::{ZipWriter, write::SimpleFileOptions};

    fn zip(names: &[&str]) -> Vec<u8> {
        let mut w = ZipWriter::new(Cursor::new(Vec::new()));
        for name in names {
            w.start_file(*name, SimpleFileOptions::default()).unwrap();
            w.write_all(b"data").unwrap();
        }
        w.finish().unwrap().into_inner()
    }

    fn fake(url: &str) -> Result<Vec<u8>> {
        Ok(match url {
            BOOT9STRAP => zip(&["boot9strap.firm", "boot9strap.firm.sha"]),
            SAFEB9S => zip(&["SafeB9SInstaller.bin", "README.md"]),
            LUMA_API => br#"{"assets":[{"browser_download_url":"https://x/Luma.zip"}]}"#.to_vec(),
            "https://x/Luma.zip" => zip(&["boot.firm", "boot.3dsx"]),
            OTHERAPP => b"app".to_vec(),
            _ => bail!("unexpected {url}"),
        })
    }

    #[test]
    fn places_files_where_the_guide_says() {
        let sd = tempfile::tempdir().unwrap();
        let v = SystemVersion::parse("11.13.0-45U").unwrap();
        let list = sources(Method::SslothBrowser, Model::Old, v).unwrap();
        write(sd.path(), stage(list, fake).unwrap()).unwrap();
        for f in [
            "arm11code.bin",
            "boot.firm",
            "boot.3dsx",
            "boot9strap/boot9strap.firm",
            "boot9strap/boot9strap.firm.sha",
            "SafeB9SInstaller.bin",
        ] {
            assert!(sd.path().join(f).is_file(), "{f}");
        }
        assert!(!sd.path().join("README.md").exists());
    }

    #[test]
    fn rejects_zip_paths_outside_the_card() {
        let mut out = Staged::new();
        assert!(unpack(zip(&["../evil"]), None, &mut out).is_err());
    }

    #[test]
    fn builds_the_guides_download_links() {
        let v = SystemVersion::parse("11.3.0-36U").unwrap();
        assert!(
            soundhax_url(Model::Old, v)
                .unwrap()
                .ends_with("soundhax-usa-o3ds-post5.0.m4a")
        );
        let v = SystemVersion::parse("11.17.0-50E").unwrap();
        assert!(skaterhax_url(v).ends_with("Super-skaterhax-eur-all.zip"));
    }

    /// Downloads every method's files without touching any card. Needs internet:
    /// `cargo test -p backup-core live_downloads -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn live_downloads() {
        use Method::{Mset9, Safecerthax, Soundhax, SslothBrowser, SuperSkaterhax};
        let cases: &[(Method, Model, &str, &[&str])] = &[
            (
                Soundhax,
                Model::Old,
                "11.3.0-36U",
                &["soundhax.m4a", "boot.firm"],
            ),
            (Soundhax, Model::New, "11.3.0-36E", &["soundhax.m4a"]),
            (
                SslothBrowser,
                Model::New,
                "11.13.0-45E",
                &["arm11code.bin", "boot.firm"],
            ),
            (
                Safecerthax,
                Model::Old,
                "11.14.0-46J",
                &["SafeB9SInstaller.bin", "boot.firm"],
            ),
            (SuperSkaterhax, Model::New, "11.17.0-50U", &[]),
            (SuperSkaterhax, Model::New, "11.17.0-50E", &[]),
            (Mset9, Model::Old, "11.17.0-50U", &["mset9.py"]),
        ];
        let mut failed = Vec::new();
        let mut report = |name: String, result: Result<Staged>, expected: &[&str]| match result {
            Ok(files) => {
                let missing = expected
                    .iter()
                    .filter(|e| !files.iter().any(|(p, _)| p == Path::new(e)))
                    .collect::<Vec<_>>();
                println!("{name}: {} files, missing {missing:?}", files.len());
                if !missing.is_empty() {
                    println!("  got {:?}", files.iter().map(|f| &f.0).collect::<Vec<_>>());
                    failed.push(name);
                }
            }
            Err(e) => {
                println!("{name}: {e:#}");
                failed.push(name);
            }
        };
        for &(method, model, version, expected) in cases {
            let v = SystemVersion::parse(version).unwrap();
            let result = sources(method, model, v).and_then(|list| stage(list, fetch));
            report(format!("{} {version}", method.name()), result, expected);
        }
        let finalize = stage(finalize_sources(), fetch);
        report(
            "finalize".into(),
            finalize,
            &["finalize.romfs", "luma/payloads/x_finalize_helper.firm"],
        );
        assert!(failed.is_empty(), "failed: {failed:?}");
    }
}
