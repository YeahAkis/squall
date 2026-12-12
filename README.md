<img src="./assets/banner.png" width="100%" alt="squall"/>

<div align="center">
    <p><b>A small, fast mod manager for Thunderstore games on Linux.</b></p>
    <a href="https://github.com/YeahAkis/squall/releases/latest"><img src="https://img.shields.io/badge/download-1.0-F0502D?style=for-the-badge&labelColor=161617" alt="Download"/></a>
    <a href="https://github.com/YeahAkis/squall/releases/tag/nightly"><img src="https://img.shields.io/badge/build-nightly-ECECEC?style=for-the-badge&labelColor=161617" alt="Nightly build"/></a>
    <a href="./LICENSE"><img src="https://img.shields.io/badge/license-GPL--3.0-ECECEC?style=for-the-badge&labelColor=161617" alt="GPL-3.0"/></a>
</div>

<br/>

<p align="center">
  <img src="./docs/img/games.webp" width="49%" alt="Game list"/>
  <img src="./docs/img/mods.webp" width="49%" alt="Installed mods"/>
  <img src="./docs/img/browse.webp" width="49%" alt="Browsing Thunderstore"/>
  <img src="./docs/img/config.webp" width="49%" alt="Config editor"/>
</p>

It targets BepInEx games that you own on Steam (Lethal Company, PEAK, and so on), runs natively, and gives each game its own profiles.

## Install

Grab a file from the [latest release](https://github.com/YeahAkis/squall/releases/latest). All of them are 64-bit x86.

| You have | Get | Then |
| --- | --- | --- |
| Fedora, Nobara | `.rpm` | `sudo dnf install ./squall-*.rpm` |
| Ubuntu, Debian, Mint, Pop!_OS | `.deb` | `sudo apt install ./squall-*.deb` |
| Arch, CachyOS, EndeavourOS | `.pkg.tar.zst` | `sudo pacman -U squall-*.pkg.tar.zst` |
| Steam Deck, or anything else | `.AppImage` | `chmod +x squall-*.AppImage` and run it |

There's also a plain `.tar.gz` with just the binary and its files. The AppImage needs FUSE; if yours doesn't have it, run it with `--appimage-extract-and-run`.

The [nightly build](https://github.com/YeahAkis/squall/releases/tag/nightly) is whatever is on the `main` branch and may be broken.

## Using it

1. Start `squall` and pick a game. Games installed in your Steam library are listed first. Hover a game to **Pin** it to the top, or **Set default** to have squall open it on start.
2. The first time you open a game it downloads the mod list from Thunderstore (about a minute for the biggest games). After that it only refreshes when something changed.
3. **Mods** shows what the current profile has. Flip the switch to turn a mod off without removing it. **Browse** searches all of Thunderstore. **Config** edits the settings files mods create.
4. Press **PLAY** to start the game through Steam with the profile's mods, or **Vanilla** to start it without them.
5. Profiles are the tabs under the banner. `+` makes a new one, right-click renames or deletes. **Share** makes a code (or a file) that a friend can paste into **Import code or file**. r2modman profiles on this computer show up in the import dialog.

Each game's page takes its colors from the game's banner. Turn off **Match the game banner** in Settings if you want the same dark look everywhere.

## Proton and native games

Windows games running through Proton work out of the box: squall copies the BepInEx loader into the game folder, sets the `winhttp` DLL override in the Proton prefix (the original `user.reg` is saved as `user.reg.squall.bak`), and passes the doorstop arguments to Steam. Start the game once from Steam first so Proton can create its prefix.

Games that run natively on Linux need one Steam launch option, set once per game: open **Settings**, press **Copy**, and paste the line into the game's Properties, Launch Options.

Flatpak Steam is sandboxed and may not be able to read squall's folder. If modded launches do nothing, give it access:

```
flatpak override --user --filesystem=xdg-data/squall com.valvesoftware.Steam
```

## Where things live

- Profiles and settings: `~/.local/share/squall`
- Downloaded mods, pictures and the mod list cache: `~/.cache/squall`

## Building

```
cargo build --release
cargo test
```

To install your own build with an app menu entry and icon:

```
cargo install --path .
install -Dm644 assets/squall.desktop ~/.local/share/applications/squall.desktop
install -Dm644 assets/logo.svg ~/.local/share/icons/hicolor/scalable/apps/squall.svg
```

The release files come from `packaging/build.sh`, which expects Ubuntu 22.04 so the result also runs on older distros. `packaging/setup.sh` installs what it needs.

## License

GPL-3.0-only, see `LICENSE`.

## Fonts

Inter (SIL Open Font License, see `assets/fonts/Inter-LICENSE.txt`).
