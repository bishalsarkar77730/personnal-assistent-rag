use std::path::{Path, PathBuf};

use anyhow::{Result, anyhow, ensure};
use serde::Serialize;
use windows::Win32::Foundation::ERROR_SUCCESS;
use windows::Win32::System::Registry::{
    HKEY, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_READ, KEY_WOW64_32KEY, KEY_WOW64_64KEY, REG_SAM_FLAGS, RRF_RT_REG_EXPAND_SZ,
    RRF_RT_REG_SZ, RegCloseKey, RegEnumKeyExW, RegGetValueW, RegOpenKeyExW,
};
use windows::core::{HSTRING, PCWSTR, PWSTR};

const CLIENTS: &str = r"SOFTWARE\Clients\StartMenuInternet";
const CHOSEN: &str = r"SOFTWARE\Microsoft\Windows\Shell\Associations\UrlAssociations\https\UserChoice";
const MISSING: &str = "no such browser on this PC";

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Browser {
    pub id: String,
    pub name: String,
    #[serde(skip)]
    program: PathBuf,
}

struct Key(HKEY);

impl Drop for Key {
    fn drop(&mut self) {
        let _ = unsafe { RegCloseKey(self.0) };
    }
}

impl Key {
    fn open(root: HKEY, path: &str, view: REG_SAM_FLAGS) -> Option<Self> {
        let mut key = HKEY::default();
        let opened = unsafe { RegOpenKeyExW(root, &HSTRING::from(path), None, KEY_READ | view, &mut key) };
        (opened == ERROR_SUCCESS).then(|| Self(key))
    }

    fn children(&self) -> Vec<String> {
        let mut names = Vec::new();
        for index in 0.. {
            let mut buffer = [0u16; 256];
            let mut length = buffer.len() as u32;
            let status = unsafe { RegEnumKeyExW(self.0, index, Some(PWSTR(buffer.as_mut_ptr())), &mut length, None, None, None, None) };
            if status != ERROR_SUCCESS {
                break;
            }
            names.push(String::from_utf16_lossy(&buffer[..length as usize]));
        }
        names
    }

    fn text(&self, path: &str, value: &str) -> Option<String> {
        let mut buffer = [0u16; 1024];
        let mut bytes = size_of_val(&buffer) as u32;
        let (path, value) = (HSTRING::from(path), HSTRING::from(value));
        let kinds = RRF_RT_REG_SZ | RRF_RT_REG_EXPAND_SZ;
        let status = unsafe {
            RegGetValueW(
                self.0,
                PCWSTR(path.as_ptr()),
                PCWSTR(value.as_ptr()),
                kinds,
                None,
                Some(buffer.as_mut_ptr().cast()),
                Some(&mut bytes),
            )
        };
        let length = (bytes as usize / 2).saturating_sub(1).min(buffer.len());
        (status == ERROR_SUCCESS).then(|| String::from_utf16_lossy(&buffer[..length])).filter(|t| !t.is_empty())
    }
}

fn program_of(command: &str) -> Option<PathBuf> {
    let command = command.trim();
    let program = match command.strip_prefix('"') {
        Some(rest) => rest.split('"').next()?,
        None => {
            let end = command.to_lowercase().find(".exe")? + 4;
            command.get(..end)?
        }
    };
    let path = PathBuf::from(program);
    (path.is_absolute() && path.extension().is_some_and(|e| e.eq_ignore_ascii_case("exe"))).then_some(path)
}

pub fn installed() -> Vec<Browser> {
    let mut found: Vec<Browser> = Vec::new();
    for (root, view) in [(HKEY_CURRENT_USER, KEY_WOW64_64KEY), (HKEY_LOCAL_MACHINE, KEY_WOW64_64KEY), (HKEY_LOCAL_MACHINE, KEY_WOW64_32KEY)]
    {
        let Some(clients) = Key::open(root, CLIENTS, view) else { continue };
        for id in clients.children() {
            let Some(program) = clients.text(&format!(r"{id}\shell\open\command"), "").as_deref().and_then(program_of) else { continue };
            let outdated = program.file_name().is_some_and(|n| n.eq_ignore_ascii_case("iexplore.exe"));
            if outdated || !program.is_file() || found.iter().any(|b| b.program == program) {
                continue;
            }
            let name = clients.text(&id, "").filter(|n| !n.starts_with('@')).unwrap_or_else(|| id.clone());
            found.push(Browser { id, name, program });
        }
    }
    found.sort_by_key(|b| b.name.to_lowercase());
    found
}

pub fn windows_default() -> Option<String> {
    let choice = Key::open(HKEY_CURRENT_USER, CHOSEN, KEY_WOW64_64KEY)?.text("", "ProgId")?;
    let classes = [(HKEY_CURRENT_USER, r"SOFTWARE\Classes"), (HKEY_LOCAL_MACHINE, r"SOFTWARE\Classes")];
    let command = classes.iter().find_map(|(root, path)| {
        Key::open(*root, &format!(r"{path}\{choice}"), KEY_WOW64_64KEY).and_then(|k| k.text(r"shell\open\command", ""))
    })?;
    let program = program_of(&command)?;
    installed().into_iter().find(|b| same_file(&b.program, &program)).map(|b| b.name)
}

fn same_file(a: &Path, b: &Path) -> bool {
    a.as_os_str().eq_ignore_ascii_case(b.as_os_str())
}

pub fn open(id: &str, address: &str) -> Result<()> {
    let browser = installed().into_iter().find(|b| b.id == id).ok_or_else(|| anyhow!(MISSING))?;
    let address = crate::system::checked_url(address)?;
    ensure!(!address.as_str().contains(['"', ' ']), "that web address cannot be opened");
    std::process::Command::new(&browser.program)
        .arg(address.as_str())
        .spawn()
        .map(drop)
        .map_err(|e| anyhow!("{} did not start: {e}", browser.name))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn programs_are_read_from_commands() {
        assert_eq!(program_of(r#""C:\Program Files\A\a.exe" --x"#), Some(PathBuf::from(r"C:\Program Files\A\a.exe")));
        assert_eq!(program_of(r"C:\Program Files\B\b.exe -- %1"), Some(PathBuf::from(r"C:\Program Files\B\b.exe")));
        assert_eq!(program_of("b.exe"), None);
        assert_eq!(program_of(""), None);
    }

    #[test]
    fn browsers_of_this_pc_are_listed() {
        let list = installed();
        println!("{:?} default {:?}", list.iter().map(|b| &b.name).collect::<Vec<_>>(), windows_default());
        assert!(list.iter().all(|b| b.program.is_file() && !b.name.is_empty()));
        assert!(list.windows(2).all(|w| w[0].program != w[1].program));
    }

    #[test]
    fn only_web_addresses_reach_a_browser() {
        assert!(open("no such browser", "https://example.com").is_err());
        if let Some(b) = installed().first() {
            for bad in ["file:///C:/x", "--load-extension=x", "javascript:alert(1)"] {
                assert!(open(&b.id, bad).is_err(), "{bad}");
            }
        }
    }
}
