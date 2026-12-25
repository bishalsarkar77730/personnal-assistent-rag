use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use keyring::{Entry, Error};
use parking_lot::Mutex;
use windows::Win32::Foundation::{HLOCAL, LocalFree};
use windows::Win32::Security::Cryptography::{CRYPT_INTEGER_BLOB, CRYPTPROTECT_UI_FORBIDDEN, CryptProtectData, CryptUnprotectData};

use crate::config::{load_json, save_json};

pub const GEMINI: &str = "gemini-api-key";
pub const PHONE_LINK: &str = "phone-link-key";

static FILE: Mutex<Option<PathBuf>> = Mutex::new(None);

type Kept = BTreeMap<String, String>;

pub fn open(root: &Path) {
    *FILE.lock() = Some(root.join("keys.json"));
}

pub fn load(name: &str) -> Result<Option<String>> {
    let found = with_file(|path| Ok(load_json::<Kept>(path).unwrap_or_default().remove(name)))?;
    let Some(found) = found else {
        return Ok(from_windows(name));
    };
    match STANDARD.decode(found).map_err(Into::into).and_then(|bytes| reveal(&bytes)) {
        Ok(text) => Ok(Some(text)),
        Err(e) => {
            tracing::warn!(name, error = %format!("{e:#}"), "a key kept in the data folder cannot be read by this Windows account");
            Ok(Some(String::new()))
        }
    }
}

pub fn store(name: &str, text: &str) -> Result<()> {
    let hidden = STANDARD.encode(hide(text)?);
    with_file(|path| {
        let mut kept: Kept = load_json(path).unwrap_or_default();
        kept.insert(name.into(), hidden);
        save_json(path, &kept)
    })
}

pub fn delete(name: &str) -> Result<()> {
    with_file(|path| {
        let mut kept: Kept = load_json(path).unwrap_or_default();
        if kept.remove(name).is_none() { Ok(()) } else { save_json(path, &kept) }
    })
}

pub fn forget_windows_copies() -> bool {
    if separate_folder() {
        return true;
    }
    let kept = |name: &&&str| !matches!(entry(name).and_then(|e| e.delete_credential()), Ok(()) | Err(Error::NoEntry));
    [GEMINI, PHONE_LINK].iter().filter(kept).count() == 0
}

fn with_file<T>(act: impl FnOnce(&Path) -> Result<T>) -> Result<T> {
    let file = FILE.lock();
    act(file.as_deref().context("the data folder is not open yet")?)
}

fn separate_folder() -> bool {
    std::env::var_os("NOVA_DATA_DIR").is_some()
}

fn entry(name: &str) -> keyring::Result<Entry> {
    Entry::new("Nova Assistant", name)
}

fn from_windows(name: &str) -> Option<String> {
    if separate_folder() {
        return None;
    }
    let entry = entry(name).ok()?;
    let text = entry.get_password().ok()?;
    match store(name, &text) {
        Ok(()) => {
            let _ = entry.delete_credential();
        }
        Err(e) => tracing::warn!(name, error = %format!("{e:#}"), "a key could not be moved to the data folder"),
    }
    Some(text)
}

type Convert = unsafe fn(&CRYPT_INTEGER_BLOB, &mut CRYPT_INTEGER_BLOB) -> windows::core::Result<()>;

fn convert(bytes: &[u8], act: Convert) -> Result<Vec<u8>> {
    let input = CRYPT_INTEGER_BLOB { cbData: u32::try_from(bytes.len())?, pbData: bytes.as_ptr().cast_mut() };
    let mut output = CRYPT_INTEGER_BLOB::default();
    unsafe {
        act(&input, &mut output)?;
        let result = std::slice::from_raw_parts(output.pbData, output.cbData as usize).to_vec();
        LocalFree(Some(HLOCAL(output.pbData.cast())));
        Ok(result)
    }
}

fn hide(text: &str) -> Result<Vec<u8>> {
    convert(text.as_bytes(), |i, o| unsafe { CryptProtectData(i, None, None, None, None, CRYPTPROTECT_UI_FORBIDDEN, o) })
        .context("Windows could not protect the key")
}

fn reveal(bytes: &[u8]) -> Result<String> {
    let plain = convert(bytes, |i, o| unsafe { CryptUnprotectData(i, None, None, None, None, CRYPTPROTECT_UI_FORBIDDEN, o) })?;
    Ok(String::from_utf8(plain)?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_are_kept_in_the_folder_but_not_readable_in_it() {
        let d = tempfile::tempdir().unwrap();
        open(d.path());
        store("test-only", "secret नमस्ते").unwrap();
        let written = std::fs::read_to_string(d.path().join("keys.json")).unwrap();
        assert!(!written.contains("secret") && !written.contains(&STANDARD.encode("secret")[..8]));
        assert_eq!(load("test-only").unwrap().as_deref(), Some("secret नमस्ते"));
        std::fs::write(d.path().join("keys.json"), r#"{"test-only": "AAAA"}"#).unwrap();
        assert_eq!(load("test-only").unwrap().as_deref(), Some(""));
        delete("test-only").unwrap();
        assert_eq!(load("test-only").unwrap(), None);
    }
}
