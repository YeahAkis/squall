use squall::cfg::{toggle_flag, ConfigFile, Editor, Kind};
use std::fs;
use tempfile::tempdir;

const SAMPLE: &str = "## Settings file was created by plugin Mimics v2.7.4\n## Plugin GUID: x753.Mimics\n\n[General]\n\n## Enable the mod.\n# Setting type: Boolean\n# Default value: true\nEnabled = true\n\n## How many mimics spawn.\n# Setting type: Int32\n# Default value: 4\n# Acceptable value range: From 0 to 10\nCount = 4\n\n## Spawn chance.\n# Setting type: Single\n# Default value: 0.5\nChance = 0.5\n\n[Visual]\n\n## Which look to use.\n# Setting type: Style\n# Default value: Dark\n# Acceptable values: Dark, Light, Neon\nLook = Dark\n\n## A free text note.\n# Setting type: String\n# Default value: hello\nNote = hello world\n";

#[test]
fn set_value() {
    let mut file = ConfigFile::parse(SAMPLE);
    file.set(1, "7");
    file.set(3, "Neon");
    let text = file.text();
    assert!(text.contains("Count = 7\n"));
    assert!(text.contains("Look = Neon\n"));
    assert_eq!(file.entries[1].value, "7");
    let changed: Vec<_> = SAMPLE
        .lines()
        .zip(text.lines())
        .filter(|(a, b)| a != b)
        .collect();
    assert_eq!(changed.len(), 2);
    assert_eq!(SAMPLE.lines().count(), text.lines().count());
}

#[test]
fn keeps_line_endings() {
    let crlf = "[A]\r\n# Setting type: Boolean\r\nOn = true\r\nOff = false";
    let mut file = ConfigFile::parse(crlf);
    file.set(0, "false");
    file.set(1, "true");
    assert_eq!(
        file.text(),
        "[A]\r\n# Setting type: Boolean\r\nOn = false\r\nOff = true"
    );
}

#[test]
fn editor_follows_path() {
    let root = tempdir().unwrap();
    let config = root.path().join("BepInEx/config");
    fs::create_dir_all(&config).unwrap();
    fs::write(config.join("m.cfg"), "Name = m\n").unwrap();
    let mut editor = Editor::default();
    editor.refresh(root.path());
    editor.open(config.join("m.cfg"));
    fs::write(config.join("a.cfg"), "Name = a\n").unwrap();
    editor.refresh(root.path());
    editor.file.as_mut().unwrap().set(0, "edited");
    editor.save().unwrap();
    assert_eq!(
        fs::read_to_string(config.join("a.cfg")).unwrap(),
        "Name = a\n"
    );
    assert_eq!(
        fs::read_to_string(config.join("m.cfg")).unwrap(),
        "Name = edited\n"
    );

    fs::write(config.join("m.cfg"), "Name = game\n").unwrap();
    editor.refresh(root.path());
    assert_eq!(editor.file.as_ref().unwrap().entries[0].value, "game");

    fs::remove_file(config.join("m.cfg")).unwrap();
    editor.refresh(root.path());
    assert!(editor.open.is_none() && editor.file.is_none());
}

#[test]
fn unreadable_number_stays_text() {
    let file = ConfigFile::parse("# Setting type: Single\nChance = 0,5\n");
    assert_eq!(file.entries[0].kind, Kind::Text);
}

#[test]
fn flags_keep_every_value() {
    let text = "## Levels.\n# Setting type: LogLevel\n# Default value: Fatal, Error\n# Acceptable values: None, Fatal, Error, Info, All\n# Multiple values can be set at the same time by separating them with , (e.g. Debug, Warning)\nLogLevels = Fatal, Error\n";
    let file = ConfigFile::parse(text);
    let Kind::Flags(options) = &file.entries[0].kind else {
        panic!("not flags");
    };
    assert_eq!(
        toggle_flag("Fatal, Error", "Info", options),
        "Fatal, Error, Info"
    );
    assert_eq!(toggle_flag("Fatal, Error", "Fatal", options), "Error");
    assert_eq!(toggle_flag("Error", "Error", options), "None");
    assert_eq!(toggle_flag("None", "Info", options), "Info");
    assert_eq!(toggle_flag("Fatal, Error", "All", options), "All");
    assert_eq!(toggle_flag("All", "Info", options), "Info");
    let plain = ["A".to_string(), "B".to_string()];
    assert_eq!(toggle_flag("A", "A", &plain), "0");
}
