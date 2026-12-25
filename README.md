<img alt="Tiny3DSBackupManager logo" width="128" src="crates/gui/assets/icon-256x256.png" align="left">

### Tiny3DSBackupManager
A small desktop app that manages your 3DS SD card: games, custom firmware setup, homebrew, themes and file conversion.

<br clear="left">

## Features

### Game title listing
- Lists the games installed on your console and the `.3ds`, `.cci` and `.cia` files on the SD card, with their sizes.
- Names installed games from matching `.cia` files, your own list, or the console itself once your key files are set up (see below).
- Copies game files to the card with a progress percentage.

### Easy custom firmware (CFW) setup
- Checks whether the card already has CFW.
- Asks for your console model and system version, then picks the method that [3ds.hacks.guide](https://3ds.hacks.guide/) recommends (Soundhax, SSLoth, safecerthax, super-skaterhax or MSET9).
- Downloads that method's files to the SD card and walks you through it one step at a time.
- Runs the MSET9 script for you in a terminal (Linux).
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

### `.cia` and `.3ds` conversion
- Converts game files in either direction using [makerom](https://github.com/3DSGuy/Project_CTR). Choose the target format in Settings.
- Files must be decrypted first, for example with GodMode9.

## Install

### Linux (Debian, Ubuntu, Linux Mint)

Download the `.deb` from the Releases page, then run this in the folder you saved it to:

```sh
sudo apt install ./tiny3dsbackupmanager_*.deb
```

Open **Tiny3DSBackupManager** from your app menu. makerom and save3ds_fuse are included.

### Other platforms

There are no ready-made builds for Windows or macOS yet, and the app has not been tested on them. You can try building it from source with Rust (see `rust-version` in `Cargo.toml`) and a C compiler:

```sh
cargo build --release
```

The program is created in `target/release/`. For conversion, install makerom and add it to your PATH. The MSET9 button only works on Linux.

### Building the .deb

You need Rust, a C compiler, git, make, the OpenSSL development files and the dpkg tools.

```sh
./build-deb.sh
```

The package is created in `dist/`.

## Installing .cia files straight to the console

This is optional. On the Games page:

1. Click **Key files folder** and put your own console's `boot9.bin` and `movable.sed` in it.
2. Click **Set up tool**. This downloads [custom-install](https://github.com/ihaveamac/custom-install) and takes a few minutes.
3. After installing games, run `custom-install-finalize` on the 3DS.

Keep these key files private. Without them, `.cia` files are copied to `/cias`.

## Naming installed games yourself

Create `titles3ds.txt` in the root of the SD card, one title per line:

```
000400000F800100=FBI
```

## Legal

Use only with backups of games you own. Not affiliated with or endorsed by Nintendo.

## Credits and license

Based on code by Manuel Quarneti, modified by space-raler. GPL-3.0-only, see [COPYING](COPYING).
