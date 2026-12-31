use std::{
    env,
    fs::{self, OpenOptions},
    io::{self, Write},
    path::PathBuf,
};
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Position {
    Left,
    Center,
    Right,
}
#[derive(Clone, Copy, Debug)]
pub struct Config {
    pub size_percent: u32,
    pub offset_y: u32,
    pub position: Position,
    pub animation_ms: u64,
    pub accent: [u8; 3],
    pub focus_minutes: u32,
    pub break_minutes: u32,
    pub hide_fullscreen: bool,
    pub album_accent: bool,
    pub auto_expand_media: bool,
}
impl Default for Config {
    fn default() -> Self {
        Self {
            size_percent: 100,
            offset_y: 6,
            position: Position::Center,
            animation_ms: 230,
            accent: [78, 213, 172],
            focus_minutes: 25,
            break_minutes: 5,
            hide_fullscreen: true,
            album_accent: true,
            auto_expand_media: true,
        }
    }
}
const DEFAULT:&str="# Dynamic Island v0.4 — save and restart to apply\nsize_percent=100\nposition=top-center\noffset_y=6\nanimation_ms=230\naccent=#4ED5AC\nfocus_minutes=25\nbreak_minutes=5\nhide_fullscreen=true\nalbum_accent=true\nauto_expand_media=true\n";
fn invalid(s: impl Into<String>) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, s.into())
}
fn range(s: &str, min: u32, max: u32) -> Option<u32> {
    s.parse::<u32>().ok().filter(|n| (*n >= min) && (*n <= max))
}
fn parse(text: &str) -> io::Result<Config> {
    let mut cfg = Config::default();
    for (i, line) in text.trim_start_matches('\u{feff}').lines().enumerate() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') || line.starts_with(';') {
            continue;
        }
        let (key, value) = line
            .split_once('=')
            .ok_or_else(|| invalid(format!("config line {}: expected key=value", i + 1)))?;
        let value = value.trim();
        let bad = || invalid(format!("config line {}: invalid {}", i + 1, key.trim()));
        match key.trim() {
            "size_percent" => cfg.size_percent = range(value, 70, 130).ok_or_else(bad)?,
            "offset_y" => cfg.offset_y = range(value, 0, 100).ok_or_else(bad)?,
            "animation_ms" => cfg.animation_ms = range(value, 100, 600).ok_or_else(bad)? as u64,
            "focus_minutes" => cfg.focus_minutes = range(value, 1, 120).ok_or_else(bad)?,
            "break_minutes" => cfg.break_minutes = range(value, 1, 60).ok_or_else(bad)?,
            "position" => {
                cfg.position = match value {
                    "top-left" => Position::Left,
                    "top-center" => Position::Center,
                    "top-right" => Position::Right,
                    _ => return Err(bad()),
                }
            }
            "accent" => {
                let h = value.strip_prefix('#').ok_or_else(bad)?;
                if h.len() != 6 || !h.bytes().all(|b| b.is_ascii_hexdigit()) {
                    return Err(bad());
                }
                let n = u32::from_str_radix(h, 16).map_err(|_| bad())?;
                cfg.accent = [(n >> 16) as u8, (n >> 8) as u8, n as u8];
            }
            "album_accent" => {
                cfg.album_accent = match value {
                    "true" => true,
                    "false" => false,
                    _ => return Err(bad()),
                }
            }
            "auto_expand_media" => {
                cfg.auto_expand_media = match value {
                    "true" => true,
                    "false" => false,
                    _ => return Err(bad()),
                }
            }
            "hide_fullscreen" => {
                cfg.hide_fullscreen = match value {
                    "true" => true,
                    "false" => false,
                    _ => return Err(bad()),
                }
            }
            _ => return Err(bad()),
        }
    }
    Ok(cfg)
}
pub fn load() -> io::Result<(Config, PathBuf)> {
    let root = PathBuf::from(
        env::var_os("LOCALAPPDATA").ok_or_else(|| io::Error::other("LOCALAPPDATA unavailable"))?,
    )
    .join("DynamicIsland");
    fs::create_dir_all(&root)?;
    let path = root.join("config.ini");
    match OpenOptions::new().write(true).create_new(true).open(&path) {
        Ok(mut f) => f.write_all(DEFAULT.as_bytes())?,
        Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {}
        Err(e) => return Err(e),
    }
    let existing = fs::read_to_string(&path)?;
    if !existing.lines().any(|l| {
        l.trim()
            .split_once('=')
            .is_some_and(|(k, _)| k.trim() == "album_accent")
    }) {
        let mut f = OpenOptions::new().append(true).open(&path)?;
        f.write_all(b"\n# v0.4: use colors sampled from album art\nalbum_accent=true\n")?;
    }
    Ok((
        parse(&fs::read_to_string(&path)?)
            .map_err(|e| invalid(format!("{}: {e}", path.display())))?,
        path,
    ))
}
fn update_minutes(text: &str, focus: u32, rest: u32) -> io::Result<String> {
    if !(1..=120).contains(&focus) || !(1..=60).contains(&rest) {
        return Err(invalid("Pomodoro duration out of range"));
    }
    update_options(
        text,
        &[
            ("focus_minutes", focus.to_string()),
            ("break_minutes", rest.to_string()),
        ],
    )
}
fn update_options(text: &str, options: &[(&str, String)]) -> io::Result<String> {
    parse(text)?;
    let mut result = String::new();
    let mut found = vec![false; options.len()];
    for line in text.split_inclusive('\n') {
        let key = line
            .trim_start_matches('\u{feff}')
            .trim()
            .split_once('=')
            .map(|(k, _)| k.trim());
        let index = options.iter().position(|(name, _)| key == Some(*name));
        if let Some(i) = index {
            found[i] = true;
            if line.starts_with('\u{feff}') {
                result.push('\u{feff}');
            }
            result.push_str(&format!("{}={}", options[i].0, options[i].1));
            if line.ends_with("\r\n") {
                result.push_str("\r\n");
            } else if line.ends_with('\n') {
                result.push('\n');
            }
        } else {
            result.push_str(line);
        }
    }
    for i in 0..options.len() {
        if !found[i] {
            if !result.is_empty() && !result.ends_with('\n') {
                result.push('\n');
            }
            result.push_str(&format!("{}={}\n", options[i].0, options[i].1));
        }
    }
    Ok(result)
}
pub fn save_minutes(path: &std::path::Path, focus: u32, rest: u32) -> io::Result<()> {
    let existing = fs::read_to_string(path)?;
    let next = update_minutes(&existing, focus, rest)?;
    save_config(path, &next)
}
pub fn save_auto_expand_media(path: &std::path::Path, enabled: bool) -> io::Result<()> {
    let existing = fs::read_to_string(path)?;
    let next = update_options(&existing, &[("auto_expand_media", enabled.to_string())])?;
    save_config(path, &next)
}
fn save_config(path: &std::path::Path, next: &str) -> io::Result<()> {
    let temp = path.with_extension(format!("ini.{}.tmp", std::process::id()));
    let mut f = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&temp)?;
    let result = (|| {
        f.write_all(next.as_bytes())?;
        f.sync_all()?;
        drop(f);
        // Replace only the configuration file, leaving the old file intact on failure.
        fs::rename(&temp, path)
    })();
    if result.is_err() {
        let _ = fs::remove_file(&temp);
    }
    result
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn updates_minutes_only_and_preserves_other_settings() {
        let original = "# personal\r\nsize_percent=110\r\nfocus_minutes=25\r\naccent=#AABBCC\r\nbreak_minutes=5";
        let updated = update_minutes(original, 42, 8).unwrap();
        assert_eq!(updated,"# personal\r\nsize_percent=110\r\nfocus_minutes=42\r\naccent=#AABBCC\r\nbreak_minutes=8");
        let c = parse(&updated).unwrap();
        assert_eq!(
            (c.focus_minutes, c.break_minutes, c.size_percent),
            (42, 8, 110)
        );
        assert!(update_minutes(original, 0, 8).is_err());
        assert!(update_minutes("size_percent=90", 20, 4)
            .unwrap()
            .contains("break_minutes=4"));
    }
    #[test]
    fn media_auto_expand_defaults_on_and_persists_without_touching_other_settings() {
        let original = "# config\r\nfocus_minutes=42\r\nsize_percent=90\r\n";
        assert!(parse(original).unwrap().auto_expand_media);
        let disabled = update_options(original, &[("auto_expand_media", "false".into())]).unwrap();
        assert!(disabled.starts_with(original));
        assert!(!parse(&disabled).unwrap().auto_expand_media);
        let enabled = update_options(&disabled, &[("auto_expand_media", "true".into())]).unwrap();
        let cfg = parse(&enabled).unwrap();
        assert!(cfg.auto_expand_media);
        assert_eq!(cfg.focus_minutes, 42);
        assert_eq!(cfg.size_percent, 90);
        assert_eq!(enabled.matches("auto_expand_media=").count(), 1);
        assert!(parse("auto_expand_media=yes").is_err());
    }
    #[test]
    fn validates_config() {
        let c = parse(DEFAULT).unwrap();
        assert_eq!(c.position, Position::Center);
        assert_eq!(c.accent, [78, 213, 172]);
        assert!(parse("size_percent=900").is_err());
        assert!(parse("accent=#ZZ0055").is_err());
        assert_eq!(
            parse("position=top-right").unwrap().position,
            Position::Right
        );
    }
}
