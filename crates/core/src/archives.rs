// SPDX-License-Identifier: GPL-3.0-only

//! Pulls the games and .3dsx apps out of .zip, .7z and .rar files.

use crate::tools;
use anyhow::{Context, Result, bail};
use std::{
    fs::{self, File},
    io::{self, Read, Seek},
    path::{Path, PathBuf},
    process::Stdio,
    time::{Duration, SystemTime},
};
use tempfile::TempDir;
use zip::result::ZipError;

fn extension(path: &Path) -> String {
    path.extension().unwrap_or_default().to_string_lossy().to_ascii_lowercase()
}

pub fn is_archive(path: &Path) -> bool {
    matches!(extension(path).as_str(), "zip" | "7z" | "rar")
}

fn wanted(path: &Path) -> bool {
    matches!(extension(path).as_str(), "cia" | "3ds" | "cci" | "nds" | "3dsx")
}

/// Reports how much of the archive's contents has been unpacked
struct Meter<'a> {
    total: u64,
    done: u64,
    shown: u8,
    progress: &'a mut dyn FnMut(u8),
}

impl<'a> Meter<'a> {
    fn new(total: u64, progress: &'a mut dyn FnMut(u8)) -> Self {
        progress(0);
        Self { total: total.max(1), done: 0, shown: 0, progress }
    }

    fn add(&mut self, bytes: usize) {
        self.done += bytes as u64;
        let percent = (self.done.saturating_mul(100) / self.total).min(100) as u8;
        if percent > self.shown {
            self.shown = percent;
            (self.progress)(percent);
        }
    }
}

struct Metered<'a, 'b>(&'a mut dyn Read, &'a mut Meter<'b>);

impl Read for Metered<'_, '_> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let n = self.0.read(buf)?;
        self.1.add(n);
        Ok(n)
    }
}

/// Only the file name is kept, so nothing can be written outside the folder
fn save(out: &Path, index: usize, name: &str, from: &mut dyn Read) -> io::Result<()> {
    if let Some(file) = Path::new(&name.replace('\\', "/")).file_name() {
        let dir = out.join(index.to_string());
        fs::create_dir_all(&dir)?;
        io::copy(from, &mut File::create(dir.join(file))?)?;
    }
    Ok(())
}

/// `false` when a (different) password is needed
fn unzip(
    src: &Path,
    out: &Path,
    password: Option<&str>,
    progress: &mut dyn FnMut(u8),
) -> Result<bool> {
    let mut zip = zip::ZipArchive::new(File::open(src)?)?;
    let total = zip.decompressed_size().and_then(|n| u64::try_from(n).ok()).unwrap_or(0);
    let mut meter = Meter::new(total, progress);
    for i in 0..zip.len() {
        let entry = match password {
            Some(p) => zip.by_index_decrypt(i, p.as_bytes()),
            None => zip.by_index(i),
        };
        let mut entry = match entry {
            Ok(entry) => entry,
            Err(ZipError::InvalidPassword) => return Ok(false),
            Err(ZipError::UnsupportedArchive(m)) if m == ZipError::PASSWORD_REQUIRED => {
                return Ok(false);
            }
            Err(e) => return Err(e.into()),
        };
        let name = entry.name()?.into_owned();
        if !entry.is_dir() && wanted(Path::new(&name)) {
            save(out, i, &name, &mut Metered(&mut entry, &mut meter))?;
        }
    }
    Ok(true)
}

/// Installed 7-Zip is several times faster than the built-in decoder. It only
/// gets archives without links or paths that lead outside, which older versions
/// of 7-Zip don't all block
fn safe_for_7zip(src: &Path) -> bool {
    let Ok(archive) = sevenz_rust2::Archive::open(src) else {
        // encrypted file names, for one: the built-in decoder handles those
        return false;
    };
    archive.files.iter().all(|f| {
        let name = f.name().replace('\\', "/");
        // the Unix file type is kept in the upper half of the attributes
        let link = (f.windows_attributes >> 16) & 0o170_000 == 0o120_000;
        !link && !name.starts_with('/') && !name.contains(':') && name.split('/').all(|p| p != "..")
    })
}

/// Picks the percentages out of 7-Zip's progress output
fn follow_percent(from: impl Read, progress: &mut dyn FnMut(u8)) -> io::Result<()> {
    let (mut number, mut at_start, mut shown) = (0u32, true, 0);
    progress(0);
    for byte in io::BufReader::new(from).bytes() {
        match byte? {
            b'\r' | b'\n' | 8 => (number, at_start) = (0, true),
            b' ' if at_start && number == 0 => {}
            d @ b'0'..=b'9' if at_start => {
                number = number.saturating_mul(10).saturating_add(u32::from(d - b'0'));
            }
            b'%' if at_start => {
                if let Ok(percent @ 0..=100) = u8::try_from(number)
                    && percent > shown
                {
                    shown = percent;
                    progress(percent);
                }
                at_start = false;
            }
            _ => at_start = false,
        }
    }
    Ok(())
}

/// `false` when a (different) password is needed
fn un7z_installed(
    program: PathBuf,
    src: &Path,
    out: &Path,
    password: Option<&str>,
    progress: &mut dyn FnMut(u8),
) -> Result<bool> {
    // a file, so a long error list can't fill a pipe and stall 7-Zip
    let mut errors = tempfile::tempfile()?;
    let mut child = tools::command(program)
        .args(["x", "-y", "-bsp1"])
        .arg(format!("-p{}", password.unwrap_or("")))
        .arg(format!("-o{}", out.display()))
        .arg(src)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(errors.try_clone()?)
        .spawn()?;
    if let Some(stdout) = child.stdout.take() {
        follow_percent(stdout, progress)?;
    }
    if child.wait()?.success() {
        progress(100);
        return Ok(true);
    }
    let mut log = String::new();
    errors.rewind()?;
    errors.read_to_string(&mut log)?;
    if log.to_lowercase().contains("wrong password") {
        return Ok(false);
    }
    bail!("7-Zip could not open the .7z: {}", log.trim())
}

fn un7z(
    src: &Path,
    out: &Path,
    password: Option<&str>,
    progress: &mut dyn FnMut(u8),
) -> Result<bool> {
    use sevenz_rust2::{ArchiveReader, Error, Password};
    let mut run = || -> std::result::Result<(), Error> {
        let password = password.map_or_else(Password::empty, Password::from);
        let mut archive = ArchiveReader::new(File::open(src)?, password)?;
        // the multi-threaded decoder is the part most likely to stall
        archive.set_thread_count(1);
        let total = archive.archive().files.iter().map(|f| f.size()).sum();
        let mut meter = Meter::new(total, progress);
        let mut i = 0;
        archive.for_each_entries(|entry, reader| {
            i += 1;
            let reader = &mut Metered(reader, &mut meter);
            if !entry.is_directory() && wanted(Path::new(entry.name())) {
                save(out, i, entry.name(), reader)?;
            } else {
                // solid archives have to be read in order
                io::copy(reader, &mut io::sink())?;
            }
            Ok(true)
        })
    };
    match run() {
        Ok(()) => Ok(true),
        Err(Error::PasswordRequired | Error::MaybeBadPassword(_)) => Ok(false),
        Err(e) => Err(e.into()),
    }
}

/// RAR has no free library, so an installed program does it
fn unrar(src: &Path, out: &Path, password: Option<&str>) -> Result<bool> {
    let (name, program) = ["unrar", "unar", "7z"]
        .into_iter()
        .find_map(|n| tools::find(n).map(|p| (n, p)))
        .or_else(|| tools::seven_zip().map(|p| ("7z", p)))
        .context("to open .rar files install unrar (sudo apt install unrar)")?;
    let mut command = tools::command(program);
    match name {
        "unrar" => command
            .args(["x", "-y"])
            .arg(format!("-p{}", password.unwrap_or("-")))
            .arg(src)
            .arg(out.join("")),
        "unar" => command
            .args(["-f", "-p", password.unwrap_or(""), "-o"])
            .arg(out)
            .arg(src),
        _ => command
            .args(["x", "-y"])
            .arg(format!("-p{}", password.unwrap_or("")))
            .arg(format!("-o{}", out.display()))
            .arg(src),
    };
    let output = command.stdin(Stdio::null()).output()?;
    if output.status.success() {
        return Ok(true);
    }
    let log = format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    let lower = log.to_lowercase();
    if lower.contains("password") || lower.contains("encrypted") {
        return Ok(false);
    }
    bail!("{name} could not open the .rar: {}", log.trim())
}

fn collect(dir: &Path, found: &mut Vec<PathBuf>) -> io::Result<()> {
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        // links are neither, so they are never followed
        let kind = entry.file_type()?;
        if kind.is_dir() {
            collect(&entry.path(), found)?;
        } else if kind.is_file() && wanted(&entry.path()) {
            found.push(entry.path());
        }
    }
    Ok(())
}

/// Unpacked files, deleted when this is dropped
pub struct Extracted {
    // held while the files are in use, so `remove_leftovers` leaves them alone.
    // Declared first: Windows can't delete a folder with an open file in it
    _lock: File,
    _dir: TempDir,
}

const WORK: &str = "extracting";
const LOCK: &str = "lock";

/// Deletes what was left behind when the app was closed during an extraction
pub fn remove_leftovers(data_dir: &Path) {
    let folders = |dir: PathBuf| {
        fs::read_dir(dir)
            .into_iter()
            .flatten()
            .flatten()
            .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()))
    };
    for folder in folders(data_dir.join(WORK)) {
        // another window of the app may be using it right now
        let unused = File::open(folder.path().join(LOCK)).is_ok_and(|f| f.try_lock().is_ok());
        if unused {
            let _ = fs::remove_dir_all(folder.path());
        }
    }
    // older versions unpacked straight into `.tmpXXXXXX` folders, without a lock
    for folder in folders(data_dir.to_path_buf()) {
        let name = folder.file_name().to_string_lossy().into_owned();
        let ours = name.strip_prefix(".tmp").is_some_and(|random| {
            random.len() == 6 && random.bytes().all(|b| b.is_ascii_alphanumeric())
        });
        let old = folder
            .metadata()
            .and_then(|m| m.modified())
            .is_ok_and(|t| {
                SystemTime::now()
                    .duration_since(t)
                    .is_ok_and(|age| age > Duration::from_secs(24 * 60 * 60))
            });
        if ours && old {
            let _ = fs::remove_dir_all(folder.path());
        }
    }
}

/// The files live as long as the returned value. `None` means the archive
/// needs a password, or the one given is wrong.
pub fn extract(
    data_dir: &Path,
    src: &Path,
    password: Option<&str>,
    progress: &mut dyn FnMut(u8),
) -> Result<Option<(Extracted, Vec<PathBuf>)>> {
    let work = data_dir.join(WORK);
    fs::create_dir_all(&work)?;
    let temp = tempfile::tempdir_in(&work)?;
    let lock = File::create(temp.path().join(LOCK))?;
    // without lock support the cleanup can't lock it either, and leaves it
    let _ = lock.try_lock();
    // its own folder, so nothing in the archive can land on the lock
    let out = temp.path().join("files");
    fs::create_dir(&out)?;
    let opened = match extension(src).as_str() {
        "zip" => unzip(src, &out, password, progress)?,
        "7z" => match tools::seven_zip() {
            Some(program) if safe_for_7zip(src) => {
                un7z_installed(program, src, &out, password, progress)?
            }
            _ => un7z(src, &out, password, progress)?,
        },
        _ => unrar(src, &out, password)?,
    };
    if !opened {
        return Ok(None);
    }
    let mut found = Vec::new();
    collect(&out, &mut found)?;
    if found.is_empty() {
        bail!("no games or .3dsx apps in {}", src.display());
    }
    found.sort();
    Ok(Some((Extracted { _lock: lock, _dir: temp }, found)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    #[test]
    fn extracts_games_and_reports_progress() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a.zip");
        let mut zip = zip::ZipWriter::new(File::create(&path).unwrap());
        let options = zip::write::SimpleFileOptions::default();
        zip.start_file("sub/game.nds", options).unwrap();
        zip.write_all(&[7; 100_000]).unwrap();
        zip.finish().unwrap();

        let mut seen = Vec::new();
        let (_temp, found) = extract(dir.path(), &path, None, &mut |p| seen.push(p)).unwrap().unwrap();
        assert!(found[0].ends_with("game.nds"));
        assert_eq!((seen.first(), seen.last()), (Some(&0), Some(&100)));
    }

    #[test]
    fn reads_7zip_progress() {
        let output = b"Path = 50% off.7z\n  0%\x08\x08\x08\x08    \x08\x08\x08\x08 42% - a 99%.cci\r100%";
        let mut seen = Vec::new();
        follow_percent(&output[..], &mut |p| seen.push(p)).unwrap();
        assert_eq!(seen, [0, 42, 100]);
    }

    // only Unix can change a folder's date from the test
    #[cfg(unix)]
    #[test]
    fn removes_leftovers_but_not_files_in_use() {
        let data = tempfile::tempdir().unwrap();
        let path = data.path().join("a.zip");
        let mut zip = zip::ZipWriter::new(File::create(&path).unwrap());
        zip.start_file("game.nds", zip::write::SimpleFileOptions::default()).unwrap();
        zip.write_all(b"x").unwrap();
        zip.finish().unwrap();

        // what a closed app leaves: the folder and its lock file, nobody holding it
        let left = data.path().join(WORK).join("left");
        fs::create_dir_all(left.join("files")).unwrap();
        File::create(left.join(LOCK)).unwrap();
        // old style folders: only old ones with exactly our naming go
        let day_ago = SystemTime::now() - Duration::from_secs(48 * 60 * 60);
        for name in [".tmpAb12Cd", ".tmpNewOne", ".tmp-keep", "themes"] {
            fs::create_dir(data.path().join(name)).unwrap();
            if name != ".tmpNewOne" {
                File::open(data.path().join(name)).unwrap().set_modified(day_ago).unwrap();
            }
        }

        let (in_use, found) = extract(data.path(), &path, None, &mut |_| {}).unwrap().unwrap();
        remove_leftovers(data.path());

        assert!(!left.exists());
        assert!(found[0].is_file());
        assert!(!data.path().join(".tmpAb12Cd").exists());
        for kept in [".tmpNewOne", ".tmp-keep", "themes"] {
            assert!(data.path().join(kept).is_dir(), "{kept}");
        }
        drop(in_use);
        assert!(!found[0].exists());
    }
}
