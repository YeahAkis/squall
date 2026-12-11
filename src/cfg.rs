use std::fs;
use std::mem;
use std::path::{Path, PathBuf};

use crate::fsutil::walk_files;

#[derive(Debug, Clone, PartialEq)]
pub enum Kind {
    Bool,
    Number {
        float: bool,
        min: Option<f64>,
        max: Option<f64>,
    },
    Choice(Vec<String>),
    Text,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Entry {
    pub section: String,
    pub key: String,
    pub value: String,
    pub default: Option<String>,
    pub description: String,
    pub kind: Kind,
    line: usize,
}

#[derive(Debug, Clone)]
pub struct ConfigFile {
    pub entries: Vec<Entry>,
    lines: Vec<String>,
}

#[derive(Default)]
struct Pending {
    description: Vec<String>,
    type_name: String,
    default: Option<String>,
    choices: Vec<String>,
    min: Option<f64>,
    max: Option<f64>,
}

impl ConfigFile {
    pub fn parse(text: &str) -> ConfigFile {
        let lines: Vec<String> = text.split_inclusive('\n').map(str::to_string).collect();
        let mut entries = Vec::new();
        let mut section = String::new();
        let mut pending = Pending::default();
        for (index, raw) in lines.iter().enumerate() {
            let line = raw.trim();
            if line.is_empty() {
                continue;
            }
            if let Some(comment) = line.strip_prefix("##") {
                pending.description.push(comment.trim().to_string());
            } else if let Some(comment) = line.strip_prefix('#') {
                read_hint(comment.trim(), &mut pending);
            } else if line.starts_with('[') && line.ends_with(']') {
                section = line[1..line.len() - 1].to_string();
                pending = Pending::default();
            } else if let Some((key, value)) = line.split_once('=') {
                let finished = mem::take(&mut pending);
                entries.push(finish_entry(
                    &section,
                    key.trim(),
                    value.trim(),
                    finished,
                    index,
                ));
            }
        }
        ConfigFile { entries, lines }
    }

    pub fn set(&mut self, index: usize, value: &str) {
        let Some(entry) = self.entries.get_mut(index) else {
            return;
        };
        let original = &self.lines[entry.line];
        let ending = if original.ends_with("\r\n") {
            "\r\n"
        } else if original.ends_with('\n') {
            "\n"
        } else {
            ""
        };
        let key_part = original
            .split_once('=')
            .map_or(entry.key.as_str(), |(key, _)| key.trim_end());
        self.lines[entry.line] = format!("{key_part} = {value}{ending}");
        entry.value = value.to_string();
    }

    pub fn text(&self) -> String {
        self.lines.concat()
    }
}

fn read_hint(comment: &str, pending: &mut Pending) {
    if let Some(rest) = comment.strip_prefix("Setting type:") {
        pending.type_name = rest.trim().to_string();
    } else if let Some(rest) = comment.strip_prefix("Default value:") {
        pending.default = Some(rest.trim().to_string());
    } else if let Some(rest) = comment.strip_prefix("Acceptable values:") {
        pending.choices = rest
            .split(',')
            .map(|part| part.trim().to_string())
            .collect();
    } else if let Some(rest) = comment.strip_prefix("Acceptable value range:") {
        let numbers: Vec<f64> = rest
            .split_whitespace()
            .filter_map(|word| word.parse().ok())
            .collect();
        if let [min, max] = numbers[..] {
            pending.min = Some(min);
            pending.max = Some(max);
        }
    }
}

fn finish_entry(section: &str, key: &str, value: &str, pending: Pending, line: usize) -> Entry {
    let type_name = pending.type_name.to_lowercase();
    let kind = if type_name == "boolean" {
        Kind::Bool
    } else if !pending.choices.is_empty() {
        Kind::Choice(pending.choices)
    } else if matches!(
        type_name.as_str(),
        "single" | "double" | "decimal" | "float"
    ) {
        Kind::Number {
            float: true,
            min: pending.min,
            max: pending.max,
        }
    } else if type_name.starts_with("int")
        || type_name.starts_with("uint")
        || type_name == "byte"
        || type_name == "sbyte"
    {
        Kind::Number {
            float: false,
            min: pending.min,
            max: pending.max,
        }
    } else {
        Kind::Text
    };
    Entry {
        section: section.to_string(),
        key: key.to_string(),
        value: value.to_string(),
        default: pending.default,
        description: pending.description.join(" "),
        kind,
        line,
    }
}

pub fn list_configs(profile_dir: &Path) -> Vec<PathBuf> {
    let root = profile_dir.join("BepInEx").join("config");
    walk_files(&root)
        .into_iter()
        .filter(|path| {
            path.extension()
                .is_some_and(|extension| extension.eq_ignore_ascii_case("cfg"))
        })
        .collect()
}

pub fn read(path: &Path) -> Option<ConfigFile> {
    Some(ConfigFile::parse(&fs::read_to_string(path).ok()?))
}
