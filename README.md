![squall](assets/banner.png)

A small, fast mod manager for Thunderstore games on Linux. It targets BepInEx games that you own on Steam (Lethal Company, PEAK, and so on), runs natively, and gives each game its own profiles.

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

## Where things live

- Profiles and settings: `~/.local/share/squall`
- Downloaded mods, pictures and the mod list cache: `~/.cache/squall`

## Building

```
cargo build --release
cargo test
```

To install it with an app menu entry and icon:

```
cargo install --path .
install -Dm644 assets/squall.desktop ~/.local/share/applications/squall.desktop
install -Dm644 assets/logo.svg ~/.local/share/icons/hicolor/scalable/apps/squall.svg
```

## License

GPL-3.0-only, see `LICENSE`.

## Fonts

Inter (SIL Open Font License, see `assets/fonts/Inter-LICENSE.txt`).
