// SPDX-License-Identifier: GPL-3.0-only

//! Installs .cia files straight onto the console's SD card with
//! [custom-install](https://github.com/ihaveamac/custom-install).
//!
//! The user puts their own console's `boot9.bin` and `movable.sed` in the
//! `custom-install` folder of the data directory.

use crate::{
    tools,
    util::http::{get_bytes, timeout},
};
use anyhow::{Context, Result, bail};
use std::{
    collections::HashMap,
    fs,
    io::{self, Read, Write},
    path::{Path, PathBuf},
    process::Command,
};
use tempfile::NamedTempFile;

const PACKAGE: &str = "https://github.com/ihaveamac/custom-install/archive/4ef0fdaf55111fd84dffdf7c924135a99047a209.zip";
const SAVE3DS_REPO: &str = "https://github.com/wwylele/save3ds";
const SAVE3DS_COMMIT: &str = "4627a45ab239780951bed2331933facfdf7d5392";
const FINALIZER_URL: &str = "https://github.com/ihaveamac/custom-install/releases/download/v2.1/custom-install-finalize.3dsx";

const README: &str = "Put these two files from YOUR 3DS in this folder:

  boot9.bin    (dump it with GodMode9)
  movable.sed  (dump it with GodMode9)

How to dump them: https://wiki.hacks.guide/wiki/3DS:Dump_system_files

Optional: seeddb.bin, needed for some titles from 2015 or later.

Keep these files private, they are the keys of your console.
";

pub fn folder(data_dir: &Path) -> PathBuf {
    data_dir.join("custom-install")
}

/// Creates the folder and its instructions
pub fn create_folder(data_dir: &Path) -> Result<PathBuf> {
    let dir = folder(data_dir);
    fs::create_dir_all(&dir)?;
    fs::write(dir.join("README.txt"), README)?;
    Ok(dir)
}

fn python(dir: &Path) -> PathBuf {
    if cfg!(windows) {
        dir.join("venv/Scripts/python.exe")
    } else {
        dir.join("venv/bin/python")
    }
}

/// Written when setup has finished
fn marker(dir: &Path) -> PathBuf {
    dir.join("venv/tool-ready")
}

/// custom-install brings save3ds_fuse for Windows and macOS. On Linux it comes
/// with our packages, or is built during setup.
fn save3ds(dir: &Path) -> Option<PathBuf> {
    Some(dir.join("save3ds/bin/save3ds_fuse"))
        .filter(|p| p.is_file())
        .or_else(|| tools::find("save3ds_fuse"))
}

#[derive(Debug, Clone, Default)]
pub struct Status {
    pub boot9: bool,
    pub movable: bool,
    pub tool: bool,
}

#[derive(Debug, Clone, Default)]
pub struct FinalizeStatus {
    pub finalizer_valid: bool,
}

impl Status {
    pub fn ready(&self) -> bool {
        self.boot9 && self.movable && self.tool
    }
}

fn has_size(path: &Path, sizes: &[u64]) -> bool {
    fs::metadata(path).is_ok_and(|m| m.is_file() && sizes.contains(&m.len()))
}

pub fn status(data_dir: &Path) -> Status {
    let dir = folder(data_dir);
    Status {
        // full dump, or only the protected half
        boot9: has_size(&dir.join("boot9.bin"), &[0x10000, 0x8000]),
        movable: has_size(&dir.join("movable.sed"), &[0x120, 0x140]),
        tool: marker(&dir).is_file()
            && python(&dir).is_file()
            && (!cfg!(target_os = "linux") || save3ds(&dir).is_some()),
    }
}

/// Checks whether a valid custom-install finalizer is present on the SD card.
/// The computer cannot confirm whether it has been run on the 3DS.
pub fn finalize_status(sd: &Path) -> FinalizeStatus {
    let finalizer = sd.join("3ds/custom-install-finalize.3dsx");
    let finalizer_valid = fs::File::open(finalizer)
        .and_then(|mut file| {
            let mut magic = [0; 4];
            file.read_exact(&mut magic)?;
            Ok(file.metadata()?.len() >= 0x20 && magic == *b"3DSX")
        })
        .unwrap_or(false);
    FinalizeStatus { finalizer_valid }
}

fn run(command: &mut Command, what: &str) -> Result<String> {
    let output = command
        .output()
        .with_context(|| format!("{what}: could not start {:?}", command.get_program()))?;
    let mut log = String::from_utf8_lossy(&output.stdout).into_owned();
    log.push_str(&String::from_utf8_lossy(&output.stderr));
    if !output.status.success() {
        bail!("{what} failed: {}", tail(&log));
    }
    Ok(log)
}

fn tail(log: &str) -> String {
    let lines = log
        .split(['\n', '\r'])
        .filter(|l| !l.trim().is_empty())
        .collect::<Vec<_>>();
    lines[lines.len().saturating_sub(6)..].join("\n")
}

/// Downloads custom-install into its own Python environment, and on Linux
/// builds save3ds_fuse if none is found. Takes a few minutes.
pub fn setup(data_dir: &Path) -> Result<String> {
    let dir = create_folder(data_dir)?;
    let system_python = tools::python().context(tools::NO_PYTHON)?;
    run(
        tools::command(&system_python.path)
            .args(["-m", "venv", "--clear"])
            .arg(dir.join("venv")),
        "Creating the Python environment (on Linux install python3-venv)",
    )?;
    run(
        tools::command(python(&dir)).args(["-m", "pip", "install", PACKAGE]),
        "Installing custom-install",
    )?;
    if cfg!(target_os = "linux") && save3ds(&dir).is_none() {
        run(
            tools::command("cargo")
                .args([
                    "install",
                    "--locked",
                    "--git",
                    SAVE3DS_REPO,
                    "--rev",
                    SAVE3DS_COMMIT,
                ])
                .args(["--no-default-features", "--root"])
                .arg(dir.join("save3ds"))
                .arg("save3ds_fuse"),
            "Building save3ds_fuse (needs Rust's cargo)",
        )?;
    }
    fs::write(marker(&dir), PACKAGE)?;
    Ok("custom-install is set up".into())
}

/// Downloads the official custom-install finalizer to the selected SD card.
pub fn install_finalize(sd: &Path) -> Result<String> {
    let bytes = get_bytes(FINALIZER_URL, timeout::GENERIC_DOWNLOAD)
        .context("Could not download custom-install-finalize.3dsx")?;
    if bytes.len() < 0x20 || &bytes[..4] != b"3DSX" {
        bail!("The downloaded custom-install finalizer is not a valid 3DSX file");
    }

    let homebrew = sd.join("3ds");
    fs::create_dir_all(&homebrew)
        .with_context(|| format!("Could not create {}", homebrew.display()))?;
    let destination = homebrew.join("custom-install-finalize.3dsx");
    let mut temporary = NamedTempFile::new_in(&homebrew).with_context(|| {
        format!(
            "Could not create a temporary file in {}",
            homebrew.display()
        )
    })?;
    temporary.write_all(&bytes)?;
    temporary.as_file().sync_all()?;
    temporary
        .persist(&destination)
        .map_err(|error| error.error)
        .with_context(|| format!("Could not install {}", destination.display()))?;

    Ok(format!(
        "Installed custom-install-finalize.3dsx to {}",
        destination.display()
    ))
}

/// Turns the tool's Python tracebacks into something readable
fn explain(log: &str) -> Option<&'static str> {
    if log.contains("CorruptBootromError") {
        Some("boot9.bin is not a good dump, dump it again with GodMode9")
    } else if log.contains("MovableSed") {
        Some("movable.sed is not a good dump, dump it again with GodMode9")
    } else if log.contains("Could not find id0") {
        Some("movable.sed is not from the console that uses this SD card")
    } else {
        None
    }
}

/// custom-install exits with success even when an install fails, and only
/// prints this after a title went in
fn succeeded(log: &str) -> bool {
    log.contains("FINAL STEP:")
}

/// custom-install counts each part of a title from 0, this adds them up
struct Progress {
    total_mib: f64,
    finished_mib: f64,
    /// read and size of the part being copied
    part: (f64, f64),
}

impl Progress {
    fn new(bytes: u64) -> Self {
        Self {
            total_mib: (bytes as f64 / 1_048_576.0).max(0.1),
            finished_mib: 0.0,
            part: (0.0, 0.0),
        }
    }

    /// Reads lines like ` 45.2%  10.0 MiB / 22.1 MiB`
    fn read(&mut self, line: &str) -> Option<u8> {
        let (_, sizes) = line.split_once('%')?;
        let (read, size) = sizes.split_once('/')?;
        let mib = |s: &str| s.trim().strip_suffix("MiB")?.trim().parse::<f64>().ok();
        let (read, size) = (mib(read)?, mib(size)?);
        // a new part has started
        if read < self.part.0 || size != self.part.1 {
            self.finished_mib += self.part.1;
        }
        self.part = (read, size);
        let percent = (self.finished_mib + read.min(size)) * 100.0 / self.total_mib;
        Some(percent.clamp(0.0, 99.0) as u8)
    }
}

/// Runs the command and returns its whole output, passing on percentages as
/// they are printed
fn run_with_progress(
    mut command: Command,
    mut tracker: Progress,
    progress: &mut dyn FnMut(u8),
) -> Result<(bool, String)> {
    let (mut reader, writer) = io::pipe()?;
    command.stdout(writer.try_clone()?).stderr(writer);
    let mut child = command.spawn().context("could not start custom-install")?;
    // holds the write ends of the pipe, reading would never finish
    drop(command);

    let (mut log, mut line, mut shown) = (Vec::new(), Vec::new(), None);
    let mut buf = [0; 4096];
    loop {
        let read = reader.read(&mut buf)?;
        if read == 0 {
            break;
        }
        log.extend_from_slice(&buf[..read]);
        for &byte in &buf[..read] {
            if byte != b'\r' && byte != b'\n' {
                line.push(byte);
                continue;
            }
            if let Some(percent) = tracker.read(&String::from_utf8_lossy(&line))
                && shown != Some(percent)
            {
                shown = Some(percent);
                progress(percent);
            }
            line.clear();
        }
    }
    let success = child.wait()?.success();
    Ok((success, String::from_utf8_lossy(&log).into_owned()))
}

/// Installs one .cia on the SD card. custom-install-finalize has to be run on
/// the console afterwards.
pub fn install(
    data_dir: &Path,
    sd: &Path,
    cia: &Path,
    progress: &mut dyn FnMut(u8),
) -> Result<String> {
    let status = status(data_dir);
    if !status.ready() {
        bail!("custom-install is not ready, see Custom Install in Settings");
    }
    if !sd.join("Nintendo 3DS").is_dir() {
        bail!("there is no \"Nintendo 3DS\" folder, put the SD card in your 3DS once first");
    }
    let dir = folder(data_dir);
    let mut command = tools::command(python(&dir));
    // keeps modules next to the current directory from being imported
    command
        .current_dir(&dir)
        .args(["-I", "-X", "utf8", "-u", "-m", "custominstall"]); // -u: percentages arrive while it works
    command.arg("--boot9").arg(dir.join("boot9.bin"));
    command.arg("--movable").arg(dir.join("movable.sed"));
    if dir.join("seeddb.bin").is_file() {
        command.arg("--seeddb").arg(dir.join("seeddb.bin"));
    }
    command.arg("--sd").arg(sd).arg(cia);
    if let Some(path) = save3ds(&dir) {
        command.env("CUSTOM_INSTALL_SAVE3DS_PATH", path);
    }
    let tracker = Progress::new(fs::metadata(cia)?.len());
    let (success, log) = run_with_progress(command, tracker, progress)?;
    let _ = fs::write(dir.join("last-install.log"), &log);
    if !success || !succeeded(&log) {
        let reason = explain(&log).map_or_else(|| tail(&log), str::to_owned);
        bail!("custom-install could not install it: {reason}");
    }
    let name = cia.file_name().unwrap_or_default().to_string_lossy();
    Ok(format!(
        "Installed {name}. Now run custom-install-finalize on the 3DS"
    ))
}

/// Re-registers the installed titles for the HOME Menu without touching their
/// files. custom-install-finalize has to be run on the console afterwards.
pub fn fix_home_menu(data_dir: &Path, sd: &Path, keep_backup: bool) -> Result<String> {
    if !status(data_dir).ready() {
        bail!("custom-install is not ready, see Custom Install in Settings");
    }
    if !sd.join("Nintendo 3DS").is_dir() {
        bail!("there is no \"Nintendo 3DS\" folder on this card");
    }
    // Linux switches a damaged card to read-only, find out before doing anything
    NamedTempFile::new_in(sd).context(
        "the SD card is read-only. Check its lock switch, or repair the card, then try again",
    )?;
    let dir = folder(data_dir);
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)?
        .as_secs();
    let backup = dir.join(format!("title.db.backup-{stamp}"));
    let mut command = tools::command(python(&dir));
    command
        .current_dir(&dir)
        .args(["-I", "-X", "utf8", "-c", include_str!("fix_home.py")])
        .arg(dir.join("boot9.bin"))
        .arg(dir.join("movable.sed"))
        .arg(sd)
        .arg(&backup)
        .arg(save3ds(&dir).unwrap_or_default());
    if dir.join("seeddb.bin").is_file() {
        command.arg(dir.join("seeddb.bin"));
    }
    let output = command
        .output()
        .context("could not start the HOME Menu fix")?;
    let errors = String::from_utf8_lossy(&output.stderr);
    let _ = fs::write(dir.join("last-home-fix.log"), errors.as_bytes());
    if !output.status.success() {
        let reason = explain(&errors).map_or_else(|| tail(&errors), str::to_owned);
        bail!("could not fix the HOME Menu: {reason}");
    }
    let summary = String::from_utf8_lossy(&output.stdout);
    let (done, skipped) = summary.trim().split_once(' ').unwrap_or(("?", "?"));
    install_finalize(sd).context("titles were registered, but the finalizer is missing")?;
    let message = format!(
        "Re-registered {done} title(s), skipped {skipped}. Now run custom-install-finalize on the 3DS."
    );
    if !keep_backup && fs::remove_file(&backup).is_ok() {
        return Ok(message);
    }
    Ok(format!("{message} title.db backup: {}", backup.display()))
}

/// Removes an installed game, its update and DLC from the SD card. The save
/// stays on the card unless `delete_save`.
pub fn uninstall(
    data_dir: &Path,
    sd: &Path,
    title_id: &str,
    delete_save: bool,
    keep_backup: bool,
) -> Result<String> {
    if !status(data_dir).ready() {
        bail!("custom-install is not ready, see Custom Install in Settings");
    }
    let low = title_id
        .strip_prefix("00040000")
        .filter(|low| low.len() == 8 && low.bytes().all(|b| b.is_ascii_hexdigit()))
        .context("only installed games can be uninstalled")?;
    NamedTempFile::new_in(sd).context("the SD card is read-only")?;
    let dir = folder(data_dir);
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)?
        .as_millis();
    let backup = data_dir.join("uninstall-backups").join(format!("{title_id}-{stamp}"));
    let output = tools::command(python(&dir))
        .current_dir(&dir)
        .args(["-I", "-X", "utf8", "-c", include_str!("uninstall.py")])
        .arg(dir.join("boot9.bin"))
        .arg(dir.join("movable.sed"))
        .arg(sd)
        .arg(low)
        .arg(if delete_save { "1" } else { "0" })
        .arg(&backup)
        .arg(save3ds(&dir).unwrap_or_default())
        .output()
        .context("could not start the uninstall")?;
    let errors = String::from_utf8_lossy(&output.stderr);
    let _ = fs::write(dir.join("last-uninstall.log"), errors.as_bytes());
    if !output.status.success() {
        let reason = explain(&errors).map_or_else(|| tail(&errors), str::to_owned);
        bail!("could not uninstall: {reason}");
    }
    let saved = if delete_save { "The save was deleted." } else { "The save was kept." };
    if !keep_backup && fs::remove_dir_all(&backup).is_ok() {
        return Ok(format!("Uninstalled. {saved}"));
    }
    Ok(format!("Uninstalled. {saved} Backup: {}", backup.display()))
}

/// Hashes every installed game file. Changes nothing on the card.
pub fn check_games(data_dir: &Path, sd: &Path) -> Result<String> {
    if !status(data_dir).ready() {
        bail!("custom-install is not ready, see Custom Install in Settings");
    }
    let dir = folder(data_dir);
    let output = tools::command(python(&dir))
        .current_dir(&dir)
        .args(["-I", "-X", "utf8", "-c", include_str!("check_games.py")])
        .arg(dir.join("boot9.bin"))
        .arg(dir.join("movable.sed"))
        .arg(sd.join("Nintendo 3DS"))
        .output()
        .context("could not start the game check")?;
    if !output.status.success() {
        let errors = String::from_utf8_lossy(&output.stderr);
        let reason = explain(&errors).map_or_else(|| tail(&errors), str::to_owned);
        bail!("could not check the games: {reason}");
    }
    Ok(String::from_utf8_lossy(&output.stdout).trim().to_owned())
}

/// Reads the names of installed titles with the console's keys, by title ID.
/// Empty when the keys or the tool are missing.
pub fn title_names(data_dir: &Path, sd: &Path) -> Result<HashMap<String, String>> {
    let root = sd.join("Nintendo 3DS");
    if !status(data_dir).ready() || !root.is_dir() {
        return Ok(HashMap::new());
    }
    let dir = folder(data_dir);
    let mut command = tools::command(python(&dir));
    command
        .current_dir(&dir)
        // titles can have any characters in their names
        .args(["-I", "-X", "utf8", "-c", include_str!("title_names.py")])
        .arg(dir.join("boot9.bin"))
        .arg(dir.join("movable.sed"))
        .arg(root);
    if dir.join("seeddb.bin").is_file() {
        command.arg(dir.join("seeddb.bin"));
    }
    let output = command.output().context("could not read the title names")?;
    let errors = String::from_utf8_lossy(&output.stderr);
    if !output.status.success() {
        let reason = explain(&errors).map_or_else(|| tail(&errors), str::to_owned);
        bail!("could not read the title names: {reason}");
    }
    let output = String::from_utf8_lossy(&output.stdout);
    for (id, icon) in parse_icons(&output) {
        crate::icons::save(data_dir, id, &icon);
    }
    Ok(parse_names(&output))
}

fn parse_icons(output: &str) -> impl Iterator<Item = (&str, crate::icons::Icon)> {
    output.lines().filter_map(|line| {
        let mut parts = line.split('\t');
        let (id, _, hex) = (parts.next()?, parts.next()?, parts.next()?.trim());
        let smdh = (0..hex.len() / 2)
            .map(|i| u8::from_str_radix(hex.get(i * 2..i * 2 + 2)?, 16).ok())
            .collect::<Option<Vec<_>>>()?;
        Some((id, crate::icons::from_smdh(&smdh)?))
    })
}

fn parse_names(output: &str) -> HashMap<String, String> {
    output
        .lines()
        .filter_map(|line| line.split_once('\t'))
        .map(|(id, rest)| {
            let name = rest.split('\t').next().unwrap_or_default();
            (id.to_owned(), name.trim().to_owned())
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn checks_the_key_files() {
        let data = tempfile::tempdir().unwrap();
        let dir = create_folder(data.path()).unwrap();
        assert!(dir.join("README.txt").is_file());
        assert!(!status(data.path()).boot9);

        fs::write(dir.join("boot9.bin"), vec![0; 0x10000]).unwrap();
        fs::write(dir.join("movable.sed"), vec![0; 0x140]).unwrap();
        let found = status(data.path());
        assert!(found.boot9 && found.movable && !found.ready());

        fs::write(dir.join("movable.sed"), [0; 4]).unwrap();
        assert!(!status(data.path()).movable);
        assert!(install(data.path(), data.path(), Path::new("a.cia"), &mut |_| {}).is_err());
    }

    #[test]
    fn adds_up_the_parts() {
        let mut progress = Progress::new(30 * 1_048_576);
        assert_eq!(progress.read("  50.0%  10.0 MiB / 20.0 MiB"), Some(33));
        assert_eq!(progress.read(" 100.0%  20.0 MiB / 20.0 MiB"), Some(66));
        assert_eq!(progress.read("  50.0%  5.0 MiB / 10.0 MiB"), Some(83));
        assert_eq!(progress.read(" 100.0%  10.0 MiB / 10.0 MiB"), Some(99));
        assert_eq!(progress.read("Writing /title/x.app..."), None);
    }

    #[cfg(unix)]
    #[test]
    fn passes_on_percentages() {
        let mut command = Command::new("printf");
        command.arg(
            "Writing\\n 50.0%%  1.0 MiB / 2.0 MiB\\r 100.0%%  2.0 MiB / 2.0 MiB\\rFINAL STEP:\\n",
        );
        let mut seen = Vec::new();
        let tracker = Progress::new(2 * 1_048_576);
        let (ok, log) = run_with_progress(command, tracker, &mut |p| seen.push(p)).unwrap();
        assert!(ok && succeeded(&log));
        assert_eq!(seen, [50, 99]);
    }

    #[test]
    fn reads_title_names() {
        let names = parse_names("0004000000ABCD00\tMy Game\r\nnoise\n");
        assert_eq!(names.len(), 1);
        assert_eq!(names["0004000000ABCD00"], "My Game");

        let mut smdh = vec![0; crate::icons::SMDH_LEN];
        smdh[..4].copy_from_slice(b"SMDH");
        let hex: String = smdh.iter().map(|b| format!("{b:02x}")).collect();
        let line = format!("0004000000ABCD00\tMy Game\t{hex}\r\n");
        assert_eq!(parse_names(&line)["0004000000ABCD00"], "My Game");
        assert_eq!(parse_icons(&line).count(), 1);
    }

    #[test]
    fn reads_the_result() {
        assert!(explain("pyctr.crypto.engine.CorruptBootromError: x").is_some());
        assert!(explain("Writing...").is_none());
        assert!(succeeded(
            "Writing...\nFINAL STEP:\nRun custom-install-finalize"
        ));
        assert!(!succeeded("Couldn't read a.cia, likely corrupt"));
    }

    /// Needs internet, Python and cargo: `cargo test -p backup-core live_setup -- --ignored`
    #[test]
    #[ignore]
    fn live_setup() {
        let data = tempfile::tempdir().unwrap();
        setup(data.path()).unwrap();
        assert!(status(data.path()).tool);
    }
}
