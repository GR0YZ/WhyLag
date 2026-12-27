use semver::Version;
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::path::Path;

const ASSET: &str = "WhyLag.exe";
const LIMIT: usize = 32 * 1024 * 1024;
// GitHub keeps these IDs stable across account and repository renames.
const REPO_ID: &str = match option_env!("WHYLAG_REPO_ID") {
    Some(id) => id,
    None => "1513577549",
};
const OWNER_ID: &str = match option_env!("WHYLAG_OWNER_ID") {
    Some(r) => r,
    None => "275778663",
};

#[derive(Deserialize)]
struct Repo {
    id: u64,
    owner: Owner,
    full_name: String,
}
#[derive(Deserialize)]
struct Owner {
    id: u64,
}
#[derive(Deserialize)]
struct Release {
    tag_name: String,
    draft: bool,
    prerelease: bool,
    assets: Vec<Asset>,
}
#[derive(Deserialize)]
struct Asset {
    name: String,
    size: usize,
    digest: Option<String>,
}

fn trusted(repo: &Repo) -> bool {
    repo.id.to_string() == REPO_ID && repo.owner.id.to_string() == OWNER_ID
}

fn repo_api_path() -> String {
    format!("/repositories/{REPO_ID}")
}

fn download_path(repo: &Repo, tag: &str) -> String {
    format!("/{}/releases/download/{tag}/{ASSET}", repo.full_name)
}

fn candidate<'a>(release: &'a Release, current: &str) -> Result<Option<&'a Asset>, String> {
    let tag = release
        .tag_name
        .strip_prefix('v')
        .ok_or("Некорректный тег")?;
    let version = Version::parse(tag).map_err(|_| "Некорректный тег")?;
    if release.draft
        || release.prerelease
        || !version.pre.is_empty()
        || !version.build.is_empty()
        || version <= Version::parse(current).map_err(|_| "Некорректная версия")?
    {
        return Ok(None);
    }
    let asset = release
        .assets
        .iter()
        .find(|a| a.name == ASSET)
        .ok_or("Нет сборки Windows")?;
    if asset.size > LIMIT || asset.digest.is_none() {
        return Err("Нет подходящего файла с SHA-256".into());
    }
    Ok(Some(asset))
}

fn verify(asset: &Asset, data: &[u8]) -> Result<(), String> {
    if asset.name != ASSET
        || asset.size != data.len()
        || data.len() > LIMIT
        || !data.starts_with(b"MZ")
    {
        return Err("Повреждён файл обновления".into());
    }
    let digest = format!("sha256:{:x}", Sha256::digest(data));
    if asset.digest.as_ref() != Some(&digest) {
        return Err("Ошибка проверки SHA-256".into());
    }
    Ok(())
}

// Keep the old image, even if placing the staged executable fails.
fn replace(current: &Path, staged: &Path, backup: &Path) -> std::io::Result<()> {
    if backup.try_exists()? {
        return Err(std::io::ErrorKind::AlreadyExists.into());
    }
    std::fs::rename(current, backup)?;
    if let Err(e) = std::fs::rename(staged, current) {
        std::fs::rename(backup, current)?;
        return Err(e);
    }
    Ok(())
}

#[cfg(windows)]
pub static INSTALL: std::sync::Mutex<()> = std::sync::Mutex::new(());

#[cfg(windows)]
pub fn check() -> Result<Option<String>, String> {
    use std::{env, io::Write};
    let api = repo_api_path();
    let json = get("api.github.com", &api, 1024 * 1024)?;
    let repo: Repo = serde_json::from_slice(&json).map_err(|_| "Некорректный ответ GitHub")?;
    if !trusted(&repo) {
        return Err("Изменился репозиторий или его владелец".into());
    }
    let latest = format!("{api}/releases/latest");
    let json = get("api.github.com", &latest, 1024 * 1024)?;
    let release: Release =
        serde_json::from_slice(&json).map_err(|_| "Не удалось прочитать релиз")?;
    let Some(asset) = candidate(&release, env!("CARGO_PKG_VERSION"))? else {
        return Ok(None);
    };
    let tag = &release.tag_name;
    let data = get("github.com", &download_path(&repo, tag), asset.size)?;
    verify(asset, &data)?;
    let path = env::current_exe().map_err(|e| e.to_string())?;
    let dir = path.parent().ok_or("Нет папки приложения")?;
    let err = |e: std::io::Error| format!("Ошибка записи ({})", e.raw_os_error().unwrap_or(0));
    let mut tmp = tempfile::NamedTempFile::new_in(dir).map_err(err)?;
    tmp.write_all(&data).map_err(err)?;
    tmp.as_file().sync_all().map_err(err)?;
    let staged = tmp.into_temp_path();
    let backup = tempfile::Builder::new()
        .prefix("WhyLag-backup-")
        .tempdir_in(dir)
        .map_err(err)?
        .keep()
        .join(ASSET);
    let _install = INSTALL.lock().map_err(|_| "Установка прервана")?;
    replace(&path, &staged, &backup).map_err(err)?;
    Ok(Some(tag.clone()))
}

#[cfg(windows)]
fn get(host: &str, path: &str, max: usize) -> Result<Vec<u8>, String> {
    use crate::monitor::wide;
    use std::{
        ffi::c_void,
        ptr::{null, null_mut},
    };
    use windows_sys::Win32::Networking::WinHttp::*;
    struct Handle(*mut c_void);
    impl Drop for Handle {
        fn drop(&mut self) {
            unsafe {
                WinHttpCloseHandle(self.0);
            }
        }
    }
    let fail = || {
        format!(
            "Ошибка сети ({})",
            std::io::Error::last_os_error().raw_os_error().unwrap_or(0)
        )
    };
    let handle = |h: *mut c_void| {
        if h.is_null() {
            Err(fail())
        } else {
            Ok(Handle(h))
        }
    };
    unsafe {
        let session = handle(WinHttpOpen(
            wide("WhyLag").as_ptr(),
            WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
            null(),
            null(),
            0,
        ))?;
        WinHttpSetTimeouts(session.0, 5000, 7000, 10000, 15000);
        let conn = handle(WinHttpConnect(session.0, wide(host).as_ptr(), 443, 0))?;
        let req = handle(WinHttpOpenRequest(
            conn.0,
            null(),
            wide(path).as_ptr(),
            null(),
            null(),
            null(),
            WINHTTP_FLAG_SECURE,
        ))?;
        if WinHttpSendRequest(req.0, null(), 0, null(), 0, 0, 0) == 0
            || WinHttpReceiveResponse(req.0, null_mut()) == 0
        {
            return Err(fail());
        }
        let mut code = 0u32;
        if WinHttpQueryHeaders(
            req.0,
            WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
            null(),
            (&mut code as *mut u32).cast(),
            &mut 4,
            null_mut(),
        ) == 0
        {
            return Err(fail());
        }
        match code {
            200 => (),
            404 => return Err("Релиз недоступен (404)".into()),
            _ => return Err(format!("GitHub HTTP {code}")),
        }
        let mut data = vec![];
        let mut buf = [0u8; 16384];
        loop {
            let mut n = 0;
            if WinHttpReadData(req.0, buf.as_mut_ptr().cast(), buf.len() as u32, &mut n) == 0 {
                return Err(fail());
            }
            if n == 0 {
                break;
            }
            if data.len() + n as usize > max {
                return Err("Превышен размер файла".into());
            }
            data.extend_from_slice(&buf[..n as usize]);
        }
        Ok(data)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn checks_source() {
        let mut r = Repo {
            id: REPO_ID.parse().unwrap(),
            full_name: "GR0YZ/WhyLag".into(),
            owner: Owner {
                id: OWNER_ID.parse().unwrap(),
            },
        };
        assert!(trusted(&r));
        assert_eq!(repo_api_path(), format!("/repositories/{}", r.id));
        r.full_name = "renamed-owner/WhyLag".into();
        assert!(trusted(&r));
        assert_eq!(
            download_path(&r, "v0.1.2"),
            "/renamed-owner/WhyLag/releases/download/v0.1.2/WhyLag.exe"
        );
        r.id += 1;
        assert!(!trusted(&r));
        r.id -= 1;
        r.owner.id += 1;
        assert!(!trusted(&r));
    }
    #[test]
    fn skips_preview_and_downgrade() {
        let mut r = Release {
            tag_name: String::new(),
            prerelease: false,
            draft: false,
            assets: vec![],
        };
        for v in ["v0.0.1", "v0.1.0", "v0.2.0-beta.1", "v1.0.0+build"] {
            r.tag_name = v.into();
            assert!(candidate(&r, "0.1.0").unwrap().is_none());
        }
        r.tag_name = "v0.10.0".into();
        assert!(candidate(&r, "0.9.9").is_err());
        r.assets.push(Asset {
            name: ASSET.into(),
            size: 3,
            digest: Some("sha256:example".into()),
        });
        assert_eq!(candidate(&r, "0.9.9").unwrap().unwrap().name, ASSET);
        r.draft = true;
        assert!(candidate(&r, "0.1.0").unwrap().is_none());
        r.tag_name = "v1/../file".into();
        assert!(candidate(&r, "0.1.0").is_err());
    }
    #[test]
    fn refuses_modified_or_unhashed_bytes() {
        let mut a = Asset {
            name: ASSET.to_string(),
            size: 3,
            digest: None,
        };
        assert!(verify(&a, b"MZ1").is_err());
        a.digest = Some(format!("sha256:{:x}", Sha256::digest(b"MZ1")));
        assert!(verify(&a, b"MZ1").is_ok());
        assert!(verify(&a, b"MZ2").is_err());
        assert!(verify(&a, b"MZ").is_err());
    }
    #[test]
    fn rollback_then_upgrade() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("app");
        let backup = dir.path().join("old");
        let staged = dir.path().join("new");
        std::fs::write(&file, b"old").unwrap();
        assert!(replace(&file, &staged, &backup).is_err());
        assert_eq!(std::fs::read(&file).unwrap(), b"old");
        std::fs::write(&staged, b"new").unwrap();
        replace(&file, &staged, &backup).unwrap();
        assert_eq!(std::fs::read(&file).unwrap(), b"new");
        assert_eq!(std::fs::read(&backup).unwrap(), b"old");
    }
}
