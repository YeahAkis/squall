use std::fs::{self, Permissions};
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{SystemTime, UNIX_EPOCH};

use anyhow::{anyhow, bail, Context, Result};

use crate::fsutil::write_atomic;
use crate::paths::Paths;
use crate::profile::Profile;
use crate::steam::{Steam, SteamGame};

const OVERRIDES_HEADER: &str = "[Software\\\\Wine\\\\DllOverrides]";
const PRELOADERS: [&str; 3] = [
    "BepInEx.Preloader.dll",
    "BepInEx.Unity.Mono.Preloader.dll",
    "BepInEx.Unity.IL2CPP.dll",
];
const NATIVE_SCRIPTS: [&str; 2] = ["start_game_bepinex.sh", "run_bepinex.sh"];
const DOORSTOP_FILES: [&str; 3] = ["winhttp.dll", "doorstop_config.ini", ".doorstop_version"];
const WRAPPER_SCRIPT: &str = r#"#!/bin/sh
args="$(dirname "$0")/wrapper_args_$SteamAppId.txt"
if [ -z "$SteamAppId" ] || [ ! -f "$args" ]; then
  exec "$@"
fi
script=""
first=1
while IFS= read -r line || [ -n "$line" ]; do
  if [ "$first" = 1 ]; then
    script="$line"
    first=0
    continue
  fi
  set -- "$@" "$line"
done < "$args"
if [ -z "$script" ] || [ ! -x "$script" ]; then
  exec "$@"
fi
exec "$script" "$@"
"#;

pub fn set_dll_override(registry: &str, dll: &str) -> String {
    let wanted = format!("\"{dll}\"=\"native,builtin\"");
    let key_prefix = format!("\"{dll}\"=");
    let mut lines: Vec<String> = registry.split('\n').map(str::to_string).collect();
    match lines
        .iter()
        .position(|line| line.starts_with(OVERRIDES_HEADER))
    {
        Some(start) => {
            let end = (start + 1..lines.len())
                .find(|&index| lines[index].starts_with('['))
                .unwrap_or(lines.len());
            if let Some(index) =
                (start + 1..end).find(|&index| lines[index].starts_with(&key_prefix))
            {
                lines[index] = wanted;
            } else {
                let last = (start + 1..end)
                    .rev()
                    .find(|&index| !lines[index].trim().is_empty())
                    .unwrap_or(start);
                lines.insert(last + 1, wanted);
            }
        }
        None => {
            while lines.last().is_some_and(|line| line.trim().is_empty()) {
                lines.pop();
            }
            let now = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map(|elapsed| elapsed.as_secs())
                .unwrap_or(0);
            lines.push(String::new());
            lines.push(format!("{OVERRIDES_HEADER} {now}"));
            lines.push(wanted);
            lines.push(String::new());
        }
    }
    lines.join("\n")
}

fn doorstop_major(profile_dir: &Path) -> u32 {
    fs::read_to_string(profile_dir.join(".doorstop_version"))
        .ok()
        .and_then(|text| {
            text.trim()
                .split('.')
                .next()
                .and_then(|major| major.parse().ok())
        })
        .unwrap_or(3)
}

fn preloader(profile_dir: &Path) -> Option<PathBuf> {
    PRELOADERS
        .iter()
        .map(|name| profile_dir.join("BepInEx").join("core").join(name))
        .find(|path| path.is_file())
}

pub fn doorstop_args(profile_dir: &Path, proton: bool, modded: bool) -> Result<Vec<String>> {
    let modern = doorstop_major(profile_dir) >= 4;
    let (enable, target) = if modern {
        ("--doorstop-enabled", "--doorstop-target-assembly")
    } else {
        ("--doorstop-enable", "--doorstop-target")
    };
    if !modded {
        return Ok(vec![enable.to_string(), "false".to_string()]);
    }
    let path = preloader(profile_dir)
        .ok_or_else(|| anyhow!("BepInEx is not installed in this profile yet"))?;
    let shown = if proton {
        format!("Z:{}", path.display())
    } else {
        path.display().to_string()
    };
    Ok(vec![
        enable.to_string(),
        "true".to_string(),
        target.to_string(),
        shown,
    ])
}

pub fn prepare(profile: &Profile, game: &SteamGame, modded: bool) -> Result<()> {
    if game.proton {
        let registry = game.compat.join("pfx").join("user.reg");
        if modded {
            if !registry.is_file() {
                bail!("start the game once from Steam so Proton can set it up, then try again");
            }
            let text = fs::read_to_string(&registry).context("reading the Proton registry")?;
            let updated = set_dll_override(&text, "winhttp");
            if updated != text {
                let backup = registry.with_file_name("user.reg.squall.bak");
                if !backup.exists() {
                    fs::copy(&registry, &backup).context("backing up the Proton registry")?;
                }
                write_atomic(&registry, updated.as_bytes())?;
            }
        }
    }
    if modded && game.proton {
        if profile.dir.join("winhttp.dll").is_file() {
            let _ = fs::remove_file(game.dir.join(".doorstop_version"));
        }
        for name in DOORSTOP_FILES {
            let source = profile.dir.join(name);
            if source.is_file() {
                fs::copy(&source, game.dir.join(name))
                    .with_context(|| format!("copying {name} into the game folder"))?;
            }
        }
    }
    Ok(())
}

pub fn wrapper_path(paths: &Paths) -> PathBuf {
    paths.data.join("squall-wrapper.sh")
}

fn args_path(paths: &Paths, app_id: u32) -> PathBuf {
    paths.data.join(format!("wrapper_args_{app_id}.txt"))
}

fn shared_args_path(paths: &Paths) -> PathBuf {
    paths.data.join("wrapper_args.txt")
}

pub fn refresh_wrapper(paths: &Paths) -> Result<()> {
    let _ = fs::remove_file(shared_args_path(paths));
    if wrapper_path(paths).is_file() {
        install_wrapper(paths)?;
    }
    Ok(())
}

pub fn wrapper_line(paths: &Paths) -> String {
    format!("\"{}\" %command%", wrapper_path(paths).display())
}

pub fn install_wrapper(paths: &Paths) -> Result<PathBuf> {
    let path = wrapper_path(paths);
    write_atomic(&path, WRAPPER_SCRIPT.as_bytes())?;
    fs::set_permissions(&path, Permissions::from_mode(0o755))?;
    Ok(path)
}

fn make_executable(path: &Path) -> Result<()> {
    fs::set_permissions(path, Permissions::from_mode(0o755))?;
    Ok(())
}

fn write_native_args(paths: &Paths, profile: &Profile, app_id: u32, modded: bool) -> Result<()> {
    refresh_wrapper(paths)?;
    let args = args_path(paths, app_id);
    if !modded {
        let _ = fs::remove_file(&args);
        return Ok(());
    }
    let script = NATIVE_SCRIPTS
        .iter()
        .map(|name| profile.dir.join(name))
        .find(|path| path.is_file())
        .ok_or_else(|| {
            anyhow!("this profile has no BepInEx start script; install BepInEx first")
        })?;
    make_executable(&script)?;
    install_wrapper(paths)?;
    let mut lines = vec![script.display().to_string()];
    lines.extend(doorstop_args(&profile.dir, false, true)?);
    write_atomic(&args, (lines.join("\n") + "\n").as_bytes())
}

pub fn build_launch(
    steam: &Steam,
    paths: &Paths,
    profile: &Profile,
    app_id: u32,
    game: &SteamGame,
    modded: bool,
) -> Result<Command> {
    prepare(profile, game, modded)?;
    let mut command = steam.command();
    command.arg("-applaunch").arg(app_id.to_string());
    if game.proton {
        let loader_dir = if modded { &profile.dir } else { &game.dir };
        command.args(doorstop_args(loader_dir, true, modded)?);
    } else {
        write_native_args(paths, profile, app_id, modded)?;
    }
    Ok(command)
}

pub fn launch(
    steam: &Steam,
    paths: &Paths,
    profile: &Profile,
    app_id: u32,
    game: &SteamGame,
    modded: bool,
) -> Result<()> {
    let mut command = build_launch(steam, paths, profile, app_id, game, modded)?;
    command
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .context("starting Steam")?;
    Ok(())
}
