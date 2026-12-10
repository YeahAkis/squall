use squall::cfg::ConfigFile;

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
