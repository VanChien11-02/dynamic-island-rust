use std::{
    env,
    fs::{self, OpenOptions},
    io::{self, Write},
    os::windows::ffi::OsStrExt,
    path::{Path, PathBuf},
    ptr::null,
};
use windows_sys::Win32::{
    Foundation::HWND,
    UI::{
        Shell::ShellExecuteW,
        WindowsAndMessaging::{FindWindowW, SW_SHOWNORMAL},
    },
};
#[derive(Clone, Debug)]
pub struct Entry {
    pub name: String,
    pub path: PathBuf,
    pub available: bool,
}
pub struct Launcher {
    pub entries: Vec<Entry>,
    pub config_path: PathBuf,
}
fn candidate(paths: Vec<PathBuf>) -> PathBuf {
    paths.into_iter().find(|p| p.is_file()).unwrap_or_default()
}
fn env_path(name: &str) -> PathBuf {
    PathBuf::from(env::var_os(name).unwrap_or_default())
}
fn defaults() -> Vec<(String, PathBuf)> {
    let chrome = candidate(vec![
        env_path("ProgramFiles").join("Google/Chrome/Application/chrome.exe"),
        env_path("ProgramFiles(x86)").join("Google/Chrome/Application/chrome.exe"),
        env_path("LOCALAPPDATA").join("Google/Chrome/Application/chrome.exe"),
    ]);
    let code = candidate(vec![
        env_path("LOCALAPPDATA").join("Programs/Microsoft VS Code/Code.exe"),
        env_path("ProgramFiles").join("Microsoft VS Code/Code.exe"),
    ]);
    vec![
        ("Chrome".into(), chrome),
        ("VS Code".into(), code),
        ("Explorer".into(), env_path("WINDIR").join("explorer.exe")),
        (
            "SplitPair".into(),
            // Optional companion utility; set its path in launcher.ini if installed.
            PathBuf::new(),
        ),
    ]
}
fn valid_path(p: &Path) -> bool {
    p.is_absolute()
        && p.extension()
            .and_then(|s| s.to_str())
            .is_some_and(|s| s.eq_ignore_ascii_case("exe") || s.eq_ignore_ascii_case("lnk"))
}
fn parse(text: &str) -> Vec<Entry> {
    text.trim_start_matches('\u{feff}')
        .lines()
        .map(str::trim)
        .filter(|s| !s.is_empty() && !s.starts_with('#') && !s.starts_with(';'))
        .filter_map(|line| {
            let (name, path) = line.split_once('=')?;
            let name = name.trim();
            if name.is_empty() {
                return None;
            }
            let path = PathBuf::from(path.trim());
            Some(Entry {
                name: name.chars().take(36).collect(),
                available: valid_path(&path) && path.is_file(),
                path,
            })
        })
        .take(4)
        .collect()
}
impl Launcher {
    pub fn load() -> io::Result<Self> {
        let root = env_path("LOCALAPPDATA").join("DynamicIsland");
        fs::create_dir_all(&root)?;
        let path = root.join("launcher.ini");
        match OpenOptions::new().write(true).create_new(true).open(&path) {
            Ok(mut f) => {
                writeln!(
                    f,
                    "# Four shortcuts: label=absolute exe or lnk path; save then restart."
                )?;
                for (name, target) in defaults() {
                    writeln!(f, "{}={}", name, target.display())?;
                }
            }
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {}
            Err(e) => return Err(e),
        }
        Ok(Self {
            entries: parse(&fs::read_to_string(&path)?),
            config_path: path,
        })
    }
    pub fn launch(&self, hwnd: HWND, index: usize) -> io::Result<&'static str> {
        let e = self
            .entries
            .get(index)
            .ok_or_else(|| io::Error::other("No shortcut in this slot"))?;
        if !valid_path(&e.path) || !e.path.is_file() {
            return Err(io::Error::other("Shortcut target unavailable"));
        }
        // The existing SplitPair is a separate utility. Don't start a second instance.
        if e.path
            .file_name()
            .and_then(|n| n.to_str())
            .is_some_and(|n| n.eq_ignore_ascii_case("split-pair.exe"))
        {
            let class: Vec<u16> = "SplitPairTrayWindow"
                .encode_utf16()
                .chain(Some(0))
                .collect();
            if !unsafe { FindWindowW(class.as_ptr(), null()) }.is_null() {
                return Ok("SplitPair ready — Ctrl+Alt+T");
            }
        }
        let path: Vec<u16> = e.path.as_os_str().encode_wide().chain(Some(0)).collect();
        let verb: Vec<u16> = "open".encode_utf16().chain(Some(0)).collect();
        let result = unsafe {
            ShellExecuteW(
                hwnd,
                verb.as_ptr(),
                path.as_ptr(),
                null(),
                null(),
                SW_SHOWNORMAL,
            )
        } as isize;
        if result <= 32 {
            Err(io::Error::other(format!(
                "Could not launch app (ShellExecute {result})"
            )))
        } else {
            Ok("Launched")
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_four_absolute_program_shortcuts() {
        let e = parse(
            "A=C:\\missing.exe\nB=relative.exe\nC=C:\\unsafe.cmd\nD=C:\\a.lnk\nE=C:\\ignored.exe",
        );
        assert_eq!(e.len(), 4);
        assert!(!e[1].available);
        assert!(!valid_path(&e[2].path));
        assert!(valid_path(&e[3].path));
    }
}
