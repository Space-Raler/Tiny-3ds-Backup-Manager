// SPDX-License-Identifier: GPL-3.0-only

//! Repairs the SD card's file system with the operating system's own tool.
//! Nothing here formats the card.

use crate::tools;
use anyhow::{Context, Result, bail};
use std::{path::Path, process::Command};

const DONE: &str = "The SD card was checked and repaired where needed. Eject it safely, then try it in the 3DS";

fn output(command: &mut Command) -> Result<(Option<i32>, String)> {
    let out = command
        .output()
        .with_context(|| format!("could not start {:?}", command.get_program()))?;
    let mut log = String::from_utf8_lossy(&out.stdout).into_owned();
    log.push_str(&String::from_utf8_lossy(&out.stderr));
    Ok((out.status.code(), log.trim().to_owned()))
}

/// `E:\` -> `E:`, refusing the drive Windows runs from
fn windows_drive(path: &str, system: &str) -> Result<String> {
    let drive = path.trim_end_matches(['\\', '/']);
    let mut chars = drive.chars();
    if !matches!((chars.next(), chars.next(), chars.next()), (Some(c), Some(':'), None) if c.is_ascii_alphabetic())
    {
        bail!("{path} is not a drive letter");
    }
    if drive.eq_ignore_ascii_case(system) {
        bail!("{drive} is the Windows drive, select the SD card instead");
    }
    Ok(drive.to_ascii_uppercase())
}

fn windows(sd: &Path) -> Result<String> {
    let system = std::env::var("SystemDrive").unwrap_or_else(|_| "C:".into());
    let drive = windows_drive(&sd.to_string_lossy(), &system)?;
    // chkdsk needs administrator rights, this shows the Windows prompt
    let script = format!(
        "try {{ $p = Start-Process chkdsk.exe -ArgumentList '{drive}','/f','/x' -Verb RunAs -Wait -PassThru -ErrorAction Stop; exit $p.ExitCode }} catch {{ exit 100 }}"
    );
    let (code, _) = output(tools::command("powershell").args(["-NoProfile", "-Command", &script]))?;
    match code {
        Some(0..=2) => Ok(DONE.into()),
        Some(100) => bail!("repair not started, administrator permission is needed"),
        _ => bail!("chkdsk could not repair {drive}. Back up the card, it may need replacing"),
    }
}

fn macos(sd: &Path) -> Result<String> {
    if !sd.starts_with("/Volumes") {
        bail!("select the SD card under /Volumes");
    }
    let (code, log) = output(tools::command("diskutil").arg("repairVolume").arg(sd))?;
    if code != Some(0) {
        bail!("diskutil could not repair the card: {log}");
    }
    Ok(DONE.into())
}

/// The repair tool for a file system, as reported by findmnt
fn linux_checker(fs: &str) -> Result<(&'static str, &'static str)> {
    match fs {
        "vfat" | "msdos" => Ok(("fsck.fat", "-a")),
        "exfat" => Ok(("fsck.exfat", "-y")),
        other => bail!("can't repair a {other} drive, select the SD card"),
    }
}

fn linux(sd: &Path) -> Result<String> {
    let field = |name: &str| -> Result<String> {
        let (code, value) = output(
            tools::command("findmnt")
                .args(["-n", "-o", name, "--mountpoint"])
                .arg(sd),
        )?;
        if code != Some(0) || value.is_empty() {
            bail!("{} is not a mounted drive", sd.display());
        }
        Ok(value)
    };
    let (device, fs) = (field("SOURCE")?, field("FSTYPE")?);
    let (tool, flag) = linux_checker(&fs)?;
    if !device.starts_with("/dev/") {
        bail!("{device} is not a disk");
    }
    // /usr/sbin is often missing from a normal user's PATH
    let program = ["/usr/sbin", "/sbin", "/usr/bin"]
        .iter()
        .map(|dir| Path::new(dir).join(tool))
        .find(|path| path.is_file())
        .with_context(|| format!("{tool} is missing, install dosfstools or exfatprogs"))?;

    let (code, log) = output(tools::command("udisksctl").args(["unmount", "-b", &device]))?;
    if code != Some(0) {
        bail!("could not unmount the card, close anything using it: {log}");
    }
    let checked = output(tools::command("pkexec").arg(program).args([flag, &device]));
    // mount it again whatever happened
    let remounted = output(tools::command("udisksctl").args(["mount", "-b", &device]));
    let (code, log) = checked?;
    match code {
        Some(0 | 1) => {}
        Some(126 | 127) => bail!("repair not started, administrator permission is needed"),
        _ => bail!("{tool} could not repair the card: {log}"),
    }
    if !matches!(remounted, Ok((Some(0), _))) {
        return Ok(format!("{DONE}. Unplug it and plug it in again to use it here"));
    }
    Ok(DONE.into())
}

pub fn repair(sd: &Path) -> Result<String> {
    if cfg!(target_os = "windows") {
        windows(sd)
    } else if cfg!(target_os = "macos") {
        macos(sd)
    } else {
        linux(sd)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_accepts_other_drive_letters() {
        assert_eq!(windows_drive(r"e:\", "C:").unwrap(), "E:");
        assert!(windows_drive(r"C:\", "C:").is_err());
        assert!(windows_drive(r"E:\folder", "C:").is_err());
        assert!(windows_drive("E:'; calc", "C:").is_err());
    }

    #[test]
    fn only_repairs_sd_file_systems() {
        assert_eq!(linux_checker("vfat").unwrap().0, "fsck.fat");
        assert!(linux_checker("ext4").is_err());
    }
}
