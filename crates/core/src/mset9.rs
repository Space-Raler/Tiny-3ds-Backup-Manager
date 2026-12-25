// SPDX-License-Identifier: GPL-3.0-only

//! Opens the SD card's mset9.py in a terminal window, where the user answers
//! its questions. Works on Windows, macOS and Linux.

use crate::tools;
use anyhow::{Context, Result, bail};
#[cfg(not(windows))]
use std::path::PathBuf;
use std::{path::Path, process::Command};

/// Starts it without waiting, and reaps it later
#[cfg(not(target_os = "macos"))]
fn spawn(mut command: Command) -> std::io::Result<()> {
    let mut child = command.spawn()?;
    std::thread::spawn(move || child.wait());
    Ok(())
}

pub fn run(sd: &Path, data_dir: &Path) -> Result<()> {
    let script = sd.join("mset9.py");
    if !script.is_file() {
        bail!("mset9.py is not on the SD card. Download the MSET9 files first");
    }
    let python = tools::python().context(tools::NO_PYTHON)?;
    open_terminal(&python.path, &script, data_dir)
}

#[cfg(windows)]
fn open_terminal(python: &Path, script: &Path, _data_dir: &Path) -> Result<()> {
    use std::os::windows::process::CommandExt;

    // `start` gives Python a new console with a working keyboard, and /k keeps
    // the window open if the script stops with an error
    let mut command = tools::command("cmd");
    command.raw_arg(format!(
        r#"/c start "MSET9" cmd /k ""{}" "{}"""#,
        python.display(),
        script.display()
    ));
    // keeps the launcher from holding the SD card busy
    if let Some(root) = std::env::var_os("SystemRoot") {
        command.current_dir(root);
    }
    spawn(command).context("Could not open a command window")
}

/// Quotes text for `sh`
#[cfg(all(unix, any(target_os = "macos", test)))]
fn quote(path: &Path) -> Vec<u8> {
    use std::os::unix::ffi::OsStrExt;
    let mut out = vec![b'\''];
    for &byte in path.as_os_str().as_bytes() {
        if byte == b'\'' {
            out.extend_from_slice(br"'\''");
        } else {
            out.push(byte);
        }
    }
    out.push(b'\'');
    out
}

/// The file Terminal opens on macOS
#[cfg(all(unix, any(target_os = "macos", test)))]
fn write_command_file(python: &Path, script: &Path, data_dir: &Path) -> Result<PathBuf> {
    use std::os::unix::fs::PermissionsExt;

    let mut text = b"#!/bin/sh\ncd /\n".to_vec();
    text.extend(quote(python));
    text.push(b' ');
    text.extend(quote(script));
    text.extend_from_slice(b"\necho\necho \"You can close this window now\"\n");

    let file = data_dir.join("run-mset9.command");
    std::fs::write(&file, text)?;
    std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o755))?;
    Ok(file)
}

#[cfg(target_os = "macos")]
fn open_terminal(python: &Path, script: &Path, data_dir: &Path) -> Result<()> {
    let file = write_command_file(python, script, data_dir)?;
    let status = Command::new("/usr/bin/open")
        .args(["-a", "Terminal"])
        .arg(file)
        .status()
        .context("Could not open Terminal")?;
    if !status.success() {
        bail!("Could not open Terminal");
    }
    Ok(())
}

/// Terminals and the flag each one takes before the command to run
#[cfg(all(unix, not(target_os = "macos")))]
const TERMINALS: &[(&str, &[&str])] = &[
    ("x-terminal-emulator", &["-e"]),
    ("xdg-terminal-exec", &[]),
    ("gnome-terminal", &["--"]),
    ("ptyxis", &["--"]),
    ("kgx", &["--"]),
    ("konsole", &["-e"]),
    ("xfce4-terminal", &["-x"]),
    ("mate-terminal", &["-x"]),
    ("tilix", &["-e"]),
    ("lxterminal", &["-e"]),
    ("qterminal", &["-e"]),
    ("kitty", &[]),
    ("alacritty", &["-e"]),
    ("foot", &[]),
    ("wezterm", &["start", "--"]),
    ("xterm", &["-e"]),
];

/// Runs the script in the first of these terminals that is installed
#[cfg(all(unix, not(target_os = "macos")))]
fn spawn_in_terminal(terminals: &[(PathBuf, &[&str])], python: &Path, script: &Path) -> Result<()> {
    for (terminal, flags) in terminals {
        let mut command = Command::new(terminal);
        command
            .args(*flags)
            .args(["sh", "-c"])
            .arg(r#""$1" "$2"; echo; echo "Press Enter to close"; read _"#)
            .arg("sh")
            .arg(python)
            .arg(script)
            // keeps the terminal from holding the SD card busy
            .current_dir("/");
        match spawn(command) {
            Ok(()) => return Ok(()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => return Err(e).context("Could not open a terminal"),
        }
    }
    bail!(
        "No terminal program was found. Open one yourself and run: python3 '{}'",
        script.display()
    )
}

#[cfg(all(unix, not(target_os = "macos")))]
fn open_terminal(python: &Path, script: &Path, _data_dir: &Path) -> Result<()> {
    let terminals = TERMINALS
        .iter()
        .map(|&(name, flags)| (PathBuf::from(name), flags))
        .collect::<Vec<_>>();
    spawn_in_terminal(&terminals, python, script)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn needs_the_script() {
        let sd = tempfile::tempdir().unwrap();
        assert!(run(sd.path(), sd.path()).is_err());
    }

    #[cfg(unix)]
    #[test]
    fn command_file_runs_odd_paths() {
        let data = tempfile::tempdir().unwrap();
        let sd = data.path().join("NO NAME's $(card)");
        std::fs::create_dir(&sd).unwrap();
        let script = sd.join("mset9.py");
        std::fs::write(&script, "print('ran mset9')\n").unwrap();
        let python = tools::python().unwrap().path;
        let file = write_command_file(&python, &script, data.path()).unwrap();
        let output = Command::new(file).output().unwrap();
        assert!(String::from_utf8_lossy(&output.stdout).starts_with("ran mset9"));
    }

    #[cfg(all(unix, not(target_os = "macos")))]
    #[test]
    fn skips_missing_terminals() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let log = dir.path().join("log");
        let term = dir.path().join("term");
        // a stand-in terminal: drops -e and runs the command
        std::fs::write(
            &term,
            format!(
                "#!/bin/sh\nshift\n\"$@\" </dev/null > '{}'\n",
                log.display()
            ),
        )
        .unwrap();
        std::fs::set_permissions(&term, std::fs::Permissions::from_mode(0o755)).unwrap();
        let script = dir.path().join("my card.py");
        std::fs::write(&script, "print('ran mset9')\n").unwrap();

        let flags: &[&str] = &["-e"];
        let list = [(dir.path().join("missing"), flags), (term, flags)];
        let python = tools::python().unwrap().path;
        spawn_in_terminal(&list, &python, &script).unwrap();
        for _ in 0..100 {
            if std::fs::read_to_string(&log).is_ok_and(|s| s.contains("ran mset9")) {
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        panic!("the script did not run");
    }
}
