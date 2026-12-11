use std::collections::HashMap;
use std::fs;

use anyhow::{anyhow, Result};
use serde_json::Value;

use crate::fsutil::write_atomic;
use crate::ident::PackageId;
use crate::net::Http;
use crate::paths::Paths;

pub const SCHEMA_URL: &str = "https://thunderstore.io/api/experimental/schema/dev/latest/";
pub const ASSET_BASE: &str = "https://gcdn.thunderstore.io/assets/";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tracking {
    Subdir,
    State,
    None,
    SubdirNoFlatten,
    PackageZip,
}

impl Tracking {
    fn parse(text: &str) -> Tracking {
        match text {
            "state" => Tracking::State,
            "none" => Tracking::None,
            "subdir-no-flatten" => Tracking::SubdirNoFlatten,
            "package-zip" => Tracking::PackageZip,
            _ => Tracking::Subdir,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Rule {
    pub route: String,
    pub extensions: Vec<String>,
    pub tracking: Tracking,
    pub sub_rules: Vec<Rule>,
    pub is_default: bool,
}

impl Rule {
    pub fn last_component(&self) -> &str {
        self.route.rsplit('/').next().unwrap_or("")
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Game {
    pub slug: String,
    pub name: String,
    pub folder: String,
    pub steam_id: u32,
    pub steam_folder: String,
    pub exe_names: Vec<String>,
    pub index_url: String,
    pub rules: Vec<Rule>,
    pub cover: Option<String>,
    pub hero: Option<String>,
}

#[derive(Debug, Clone)]
pub struct Schema {
    pub games: Vec<Game>,
    pub loaders: HashMap<PackageId, String>,
}

pub fn default_rules() -> Vec<Rule> {
    let rule = |route: &str, extensions: &[&str], tracking: Tracking, is_default: bool| Rule {
        route: route.to_string(),
        extensions: extensions.iter().map(|text| text.to_string()).collect(),
        tracking,
        sub_rules: Vec::new(),
        is_default,
    };
    vec![
        rule("BepInEx/plugins", &[".dll"], Tracking::Subdir, true),
        rule("BepInEx/monomod", &[".mm.dll"], Tracking::Subdir, false),
        rule("BepInEx/patchers", &[], Tracking::Subdir, false),
        rule("BepInEx/core", &[], Tracking::Subdir, false),
        rule("BepInEx/config", &[".cfg"], Tracking::None, false),
    ]
}

pub fn parse(json: &[u8]) -> Result<Vec<Game>> {
    let root: Value = serde_json::from_slice(json)?;
    let entries = root
        .get("games")
        .and_then(Value::as_object)
        .ok_or_else(|| anyhow!("the schema has no games"))?;
    let mut games: Vec<Game> = entries
        .iter()
        .filter_map(|(slug, entry)| parse_game(slug, entry))
        .collect();
    games.sort_by_key(|game| game.name.to_lowercase());
    Ok(games)
}

fn text(value: &Value, key: &str) -> Option<String> {
    value
        .get(key)
        .and_then(Value::as_str)
        .map(str::to_string)
        .filter(|text| !text.is_empty())
}

fn parse_game(slug: &str, entry: &Value) -> Option<Game> {
    let options = entry.get("r2modman").and_then(Value::as_array)?;
    let r2 = options
        .iter()
        .find(|option| {
            text(option, "gameInstancetype")
                .as_deref()
                .unwrap_or("game")
                == "game"
        })
        .or_else(|| options.first())?;
    let loader = text(r2, "packageLoader")?;
    if !loader.eq_ignore_ascii_case("bepinex") {
        return None;
    }
    let steam_id = steam_id(entry, r2);
    let rules = r2
        .get("installRules")
        .and_then(Value::as_array)
        .map(|rules| rules.iter().map(parse_rule).collect::<Vec<_>>())
        .filter(|rules| !rules.is_empty())
        .unwrap_or_else(default_rules);
    let meta = entry
        .get("thunderstore")
        .and_then(|value| value.get("meta"));
    let plain_meta = entry.get("meta");
    let art = |keys: &[&str]| -> Option<String> {
        [meta, plain_meta]
            .into_iter()
            .flatten()
            .find_map(|meta| keys.iter().find_map(|key| text(meta, key)))
            .map(|path| asset_url(&path))
    };
    let name = plain_meta
        .and_then(|meta| text(meta, "displayName"))
        .or_else(|| {
            entry
                .get("thunderstore")
                .and_then(|value| text(value, "displayName"))
        })
        .or_else(|| text(entry, "label"))
        .unwrap_or_else(|| slug.to_string());
    Some(Game {
        slug: slug.to_string(),
        name,
        folder: text(r2, "internalFolderName").unwrap_or_else(|| slug.to_string()),
        steam_id,
        steam_folder: text(r2, "steamFolderName").unwrap_or_default(),
        exe_names: r2
            .get("exeNames")
            .and_then(Value::as_array)
            .map(|names| {
                names
                    .iter()
                    .filter_map(Value::as_str)
                    .map(str::to_string)
                    .collect()
            })
            .unwrap_or_default(),
        index_url: text(r2, "packageIndex").unwrap_or_else(|| {
            format!("https://thunderstore.io/c/{slug}/api/v1/package-listing-index/")
        }),
        rules,
        cover: art(&["cover", "iconUrl"]),
        hero: art(&["hero", "bannerUrl", "cover", "iconUrl"]),
    })
}

fn steam_id(entry: &Value, r2: &Value) -> u32 {
    find_steam_id(entry)
        .or_else(|| {
            r2.get("steamId").and_then(|value| {
                value
                    .as_u64()
                    .map(|id| id as u32)
                    .or_else(|| value.as_str()?.parse().ok())
            })
        })
        .unwrap_or(0)
}

fn find_steam_id(value: &Value) -> Option<u32> {
    match value {
        Value::Object(map) => {
            let is_steam = map
                .get("platform")
                .and_then(Value::as_str)
                .is_some_and(|platform| platform.starts_with("steam"));
            if is_steam {
                let identifier = map.get("identifier")?;
                return identifier
                    .as_u64()
                    .map(|id| id as u32)
                    .or_else(|| identifier.as_str()?.parse().ok());
            }
            map.values().find_map(find_steam_id)
        }
        Value::Array(items) => items.iter().find_map(find_steam_id),
        _ => None,
    }
}

fn parse_rule(value: &Value) -> Rule {
    Rule {
        route: text(value, "route").unwrap_or_default(),
        extensions: value
            .get("defaultFileExtensions")
            .and_then(Value::as_array)
            .map(|list| {
                list.iter()
                    .filter_map(Value::as_str)
                    .map(str::to_lowercase)
                    .collect()
            })
            .unwrap_or_default(),
        tracking: Tracking::parse(&text(value, "trackingMethod").unwrap_or_default()),
        sub_rules: value
            .get("subRoutes")
            .and_then(Value::as_array)
            .map(|list| list.iter().map(parse_rule).collect())
            .unwrap_or_default(),
        is_default: value
            .get("isDefaultLocation")
            .and_then(Value::as_bool)
            .unwrap_or(false),
    }
}

fn asset_url(path: &str) -> String {
    if path.starts_with("http://") || path.starts_with("https://") {
        path.to_string()
    } else {
        format!("{ASSET_BASE}{}", path.trim_start_matches('/'))
    }
}

pub fn loader_packages(json: &[u8]) -> Result<HashMap<PackageId, String>> {
    let root: Value = serde_json::from_slice(json)?;
    let mut loaders = HashMap::new();
    let Some(list) = root.get("modloaderPackages").and_then(Value::as_array) else {
        return Ok(loaders);
    };
    for item in list {
        let is_bepinex = text(item, "loader")
            .map(|loader| loader.eq_ignore_ascii_case("bepinex"))
            .unwrap_or(false);
        if !is_bepinex {
            continue;
        }
        let (Some(package), Some(folder)) = (text(item, "packageId"), text(item, "rootFolder"))
        else {
            continue;
        };
        loaders.insert(PackageId(package), folder);
    }
    Ok(loaders)
}

pub fn load_schema(http: &dyn Http, paths: &Paths) -> Result<Schema> {
    let cache = paths.cache.join("schema.json");
    let fresh = http.get(SCHEMA_URL).and_then(|bytes| {
        let games = parse(&bytes)?;
        let loaders = loader_packages(&bytes)?;
        Ok((bytes, Schema { games, loaders }))
    });
    match fresh {
        Ok((bytes, schema)) => {
            let _ = write_atomic(&cache, &bytes);
            Ok(schema)
        }
        Err(error) => {
            let bytes = fs::read(&cache).map_err(|_| error)?;
            Ok(Schema {
                games: parse(&bytes)?,
                loaders: loader_packages(&bytes)?,
            })
        }
    }
}

pub fn load(http: &dyn Http, paths: &Paths) -> Result<Vec<Game>> {
    Ok(load_schema(http, paths)?.games)
}
