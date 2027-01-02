<img alt="Tiny3DSBackupManager logo" width="128" src="crates/gui/assets/icon-256x256.png" align="left">

### Tiny3DSBackupManager
A small desktop app that manages your 3DS SD card: games, custom firmware setup, homebrew, themes and file conversion.

<br clear="left">

## Screenshots

<table>
  <tr>
    <td width="50%" align="center"><img src="screenshots/tiny3ds-games-screenshot.png" alt="Games list"><br><sub>Games list</sub></td>
    <td width="50%" align="center"><img src="screenshots/tiny3ds-title-banks-screenshot.png" alt="Title banks"><br><sub>Title banks</sub></td>
  </tr>
  <tr>
    <td width="50%" align="center"><img src="screenshots/tiny3ds-homebrew-screenshot.png" alt="Homebrew downloads"><br><sub>Homebrew downloads</sub></td>
    <td width="50%" align="center"><img src="screenshots/tiny3ds-themes-screenshot.png" alt="Themes"><br><sub>Themes</sub></td>
  </tr>
</table>

## Features

### Game title listing
- Lists the games installed on your console and the `.3ds`, `.cci`, `.cia` and `.nds` files on the SD card, with their sizes.
- Copies DS games (`.nds`) to `/roms/nds`.
- Adds games and `.3dsx` apps from `.zip`, `.7z` and `.rar` files on your computer, including password-protected ones.
- `.7z` files extract faster if [7-Zip](https://www.7-zip.org/) is installed (on Linux: `sudo apt install 7zip` or `p7zip-full`; on macOS: `brew install sevenzip`). `.rar` files need `unrar`, `unar` or `7z` installed.
- Names installed games from matching `.cia` files, your own list, or the console itself once your key files are set up (see below).
- Copies game files to the card with a progress percentage.
- Settings can automatically find and remember a mounted 3DS SD card by its volume identity and 3DS folder IDs; the title bar shows used and total space.

- Shows each game's icon beside its name. Installed titles need the key files; encrypted `.3ds`/`.cci` dumps get a letter tile.

### Uninstalling games
- Turn it on in Settings (needs Custom Install set up) to get a trash button on installed games.
- Removes the game, update and DLC, and keeps the save unless you tick the box. The title database and save are backed up to the app's data folder first.

- DS games have a trash button too, with the option to delete their save.
- Settings > Backups deletes the automatic backups or stops keeping them.

### Title banks
- Keep several `Nintendo 3DS` folders on one card to go past the 300-title limit, each with its own games, saves and themes.
- Uses the same layout as [3DSBank](https://github.com/RocketRobz/3DSBank), so you can also switch on the console.
- Name banks, start one from a preset name, and pin favorites to the top.

### Easy custom firmware (CFW) setup
- Checks whether the card already has CFW.
- Asks for your console model and system version, then picks the method that [3ds.hacks.guide](https://3ds.hacks.guide/) recommends (Soundhax, SSLoth, safecerthax, super-skaterhax or MSET9).
- Downloads that method's files to the SD card and walks you through it one step at a time.
- Runs the MSET9 script for you in a terminal window, on Windows, macOS and Linux (needs Python 3).
- Copies the finalize scripts that install the usual homebrew and back up your console.

Some steps still happen on the 3DS itself. Keep the guide open while you work.

### Homebrew downloads
- Browse and search the [GameBrew](https://www.gamebrew.org/wiki/List_of_all_3DS_homebrew) 3DS list, with icons and descriptions.
- One-click install: `.3dsx` apps go to `/3ds`, and `.cia` files are installed to the console or copied to `/cias`.
- Unpacks `.zip` and `.7z` downloads, including archives nested inside them.

### Themes, straight from Themezer
- Browse [Themezer](https://themezer.net/3ds/themes) inside the app, with previews, search and Popular, Trending and Newest sorting.
- One click puts a theme in `/Themes`. You can also add theme zips from your computer.
- Click **Installed** to list the themes already on your SD card.
- Apply themes on the 3DS with [Anemone3DS](https://github.com/astronautlevel2/Anemone3DS).

### `.cia`, `.3ds` and `.cci` conversion
- Choose the default target format in Settings, then use **Automatically convert added files** to convert files as you add them. You can also convert an existing file from its row on the Games page.
- `.3ds` and `.cci` are both cartridge image formats. The downloads include [rom-converto](https://github.com/DevYukine/rom-converto) v0.28.0, which handles encrypted dumps. A program built directly with Cargo uses rom-converto from your PATH.
- [makerom](https://github.com/3DSGuy/Project_CTR) remains a fallback and requires decrypted input. It is included in the downloads, or can be put on your PATH for a source build.
- rom-converto's CIA output is unsigned and intended for custom firmware or emulators, not stock 3DS systems.
- Conversion shows a percentage while it runs. When custom-install is checked, converted CIA files are staged on the computer, installed, then deleted after custom-install reports success. Original source files are kept.

## Install

Download the file for your system from the Releases page. rom-converto and makerom are included in all of them.

| System | File |
|---|---|
| Windows 10 and 11 (64-bit) | `...-windows-x64-portable.exe` |
| macOS, Apple silicon (M1 and newer) | `...-macos-apple-silicon.dmg` |
| macOS, Intel | `...-macos-intel.dmg` |
| Debian, Ubuntu, Linux Mint | `.deb` |
| Fedora, openSUSE | `.rpm` |
| Any other recent Linux | `.AppImage` or `.tar.gz` |

The MSET9 script and custom-install need [Python 3](https://www.python.org/downloads/). Linux usually has it already.

### Windows

No installer: run the `.exe`. Settings are kept in a `Tiny3DSBackupManager-data` folder next to it, so keep it in a folder you can write to. It is not signed, so SmartScreen may warn you: choose **More info**, then **Run anyway**.

### macOS

Open the `.dmg` and drag the app to Applications. It is not signed with an Apple developer account, so macOS blocks it the first time. Either allow it under **System Settings > Privacy & Security > Open Anyway**, or run:

```sh
xattr -dr com.apple.quarantine /Applications/Tiny3DSBackupManager.app
```

The second way also unblocks the included converters. Allow access to removable volumes if asked.

### Linux

```sh
sudo apt install ./tiny3dsbackupmanager_*.deb              # Debian, Ubuntu, Mint
sudo dnf install ./Tiny3DSBackupManager-*.rpm              # Fedora
chmod +x Tiny3DSBackupManager-*.AppImage && ./Tiny3DSBackupManager-*.AppImage
```

For the `.tar.gz`, unpack it and run `bin/tiny3dsbackupmanager`. The AppImage and `.tar.gz` need OpenSSL 3, and setting up custom-install needs Python's `venv` module.

See [CHANGELOG.md](CHANGELOG.md) for what changed in each version.

## Building

GitHub builds everything: see [`.github/workflows/build.yml`](.github/workflows/build.yml). Every push leaves the files on the run's page under **Actions**. To publish a release, push a version tag:

```sh
git tag v0.04
git push origin v0.04
```

To build on your own computer you need Rust (see `rust-version` in `Cargo.toml`), a C compiler, git and curl:

| System | Command |
|---|---|
| Windows (Git Bash) | `bash packaging/windows.sh` |
| macOS | `bash packaging/macos.sh` |
| Linux (also needs make, OpenSSL development files, rpm and dpkg tools) | `bash packaging/linux.sh` |

The files are created in `dist/`.

## Installing .cia files straight to the console

This is optional. In Settings, follow **Dump custom-install key files** to dump the two files from your 3DS. Then on the Games page:

1. Click **Key files folder** and put the files from your console's SD card `gm9/out` folder there.
2. Click **Set up + add finalizer**. This sets up [custom-install](https://github.com/ihaveamac/custom-install) on the computer and copies `custom-install-finalize.3dsx` to `/3ds` on the selected SD card.
3. After installing games, run `custom-install-finalize` through Homebrew Launcher on the 3DS.

The Games page checks the computer-side tool and key files, and whether a valid finalizer file is present on the SD card. After installing games, run the finalizer through Homebrew Launcher on the 3DS; the computer cannot confirm that on-console step.

Keep these key files private. Without them, existing `.cia` files are copied to `/cias`. A newly converted CIA stays on the computer until custom-install is ready; after a successful install the temporary converted file is deleted.

## Naming installed games yourself

Create `titles3ds.txt` in the root of the SD card, one title per line:

```
000400000F800100=FBI
```

## Legal

Use only with backups of games you own. Not affiliated with or endorsed by Nintendo.

## Credits and license

Based on code by Manuel Quarneti, modified by space-raler. GPL-3.0-only, see [COPYING](COPYING).
