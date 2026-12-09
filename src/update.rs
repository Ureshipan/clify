use reqwest::blocking::Client;
use semver::Version;
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::{
    env::{
        self,
        consts::{ARCH, OS},
    },
    error::Error,
    fs::{self, File},
    io::{self, Cursor, Read},
    path::{Path, PathBuf},
    time::Duration,
};

pub const VERSION: &str = env!("CARGO_PKG_VERSION");
const API: &str = "https://api.github.com/repos/Ureshipan/clify/releases/latest";
const DOWNLOADS: &str = "https://github.com/Ureshipan/clify/releases/download";
const MAX_ARCHIVE: u64 = 128 * 1024 * 1024;
const MAX_BINARY: u64 = 256 * 1024 * 1024;
type Result<T> = std::result::Result<T, Box<dyn Error + Send + Sync>>;

#[derive(Deserialize)]
struct Release {
    tag_name: String,
    prerelease: bool,
    draft: bool,
    assets: Vec<Asset>,
}

#[derive(Deserialize)]
struct Asset {
    name: String,
    size: u64,
    digest: Option<String>,
}

fn archive(os: &str, arch: &str) -> Option<&'static str> {
    match (os, arch) {
        ("linux", "x86_64") => Some("clify-linux-x86_64.tar.gz"),
        ("linux", "aarch64") => Some("clify-linux-aarch64.tar.gz"),
        ("macos", "x86_64") => Some("clify-macos-x86_64.tar.gz"),
        ("macos", "aarch64") => Some("clify-macos-arm64.tar.gz"),
        ("windows", "x86_64") => Some("clify-windows-x64.zip"),
        ("windows", "aarch64") => Some("clify-windows-arm64.zip"),
        _ => None,
    }
}

pub fn supported() -> bool {
    archive(OS, ARCH).is_some()
        && !cfg!(feature = "desktop")
        && (OS != "linux" || cfg!(target_env = "gnu"))
        && (OS != "windows" || cfg!(target_env = "msvc"))
}

fn fetch(client: &Client, url: &str, limit: u64) -> Result<Vec<u8>> {
    let response = client
        .get(url)
        .send()
        .and_then(|r| r.error_for_status())
        .map_err(|e| e.without_url())?;
    let mut bytes = Vec::new();
    response.take(limit + 1).read_to_end(&mut bytes)?;
    if bytes.len() as u64 > limit {
        return Err("Размер ответа GitHub превысил ожидаемый".into());
    }
    Ok(bytes)
}

fn verified_binary(asset: &Asset, bytes: &[u8], dir: &Path) -> Result<PathBuf> {
    let digest = format!("sha256:{:x}", Sha256::digest(bytes));
    if bytes.len() as u64 != asset.size || Some(digest.as_str()) != asset.digest.as_deref() {
        return Err("Размер или SHA-256 архива не совпадает с данными релиза GitHub".into());
    }
    let name = if cfg!(windows) { "clify.exe" } else { "clify" };
    let path = dir.join(name);
    let mut output = File::create_new(&path)?;
    #[cfg(unix)]
    {
        let mut archive = tar::Archive::new(flate2::read::GzDecoder::new(Cursor::new(bytes)));
        let mut entries = archive.entries()?;
        let mut entry = entries.next().ok_or("Пустой архив")??;
        if !entry.header().entry_type().is_file() || entry.path()?.as_ref() != Path::new(name) {
            return Err("В архиве отсутствует исполняемый файл CLIFY".into());
        }
        let size = entry.size();
        copy_binary(&mut entry, size, &mut output)?;
        if entries.next().is_some() {
            return Err("Неожиданные файлы в архиве CLIFY".into());
        }
    }
    #[cfg(windows)]
    {
        let mut archive = zip::ZipArchive::new(Cursor::new(bytes))?;
        if archive.len() != 1 {
            return Err("Ожидался один файл в архиве CLIFY".into());
        }
        let mut entry = archive.by_name(name)?;
        let size = entry.size();
        copy_binary(&mut entry, size, &mut output)?;
    }
    output.sync_all()?;
    Ok(path)
}

fn copy_binary(input: impl Read, size: u64, output: &mut File) -> Result<()> {
    if !(1..=MAX_BINARY).contains(&size) || io::copy(&mut input.take(size + 1), output)? != size {
        return Err("Некорректный размер исполняемого файла CLIFY".into());
    }
    Ok(())
}

fn install_latest() -> Result<Option<Version>> {
    let asset_name = archive(OS, ARCH).filter(|_| supported()).ok_or(
        "Для этой сборки используйте обновление из исходников с теми же параметрами Cargo",
    )?;
    let dirs = directories::ProjectDirs::from("org", "clify", "clify")
        .ok_or("Не удалось определить каталог данных")?;
    fs::create_dir_all(dirs.data_local_dir())?;
    let lock = File::options()
        .create(true)
        .truncate(false)
        .write(true)
        .open(dirs.data_local_dir().join("update.lock"))?;
    lock.try_lock()
        .map_err(|e| format!("Не удалось получить блокировку обновления ({e})"))?;
    let client = Client::builder()
        .user_agent(concat!("CLIFY/", env!("CARGO_PKG_VERSION")))
        .https_only(true)
        .timeout(Duration::from_secs(120))
        .connect_timeout(Duration::from_secs(10))
        .build()?;
    let release: Release = serde_json::from_slice(&fetch(&client, API, 1024 * 1024)?)?;
    let version = Version::parse(
        release
            .tag_name
            .strip_prefix('v')
            .ok_or("Некорректный тег релиза")?,
    )?;
    if release.draft
        || release.prerelease
        || !version.pre.is_empty()
        || version <= Version::parse(VERSION)?
    {
        return Ok(None);
    }
    let asset = release
        .assets
        .iter()
        .find(|a| a.name == asset_name)
        .ok_or("В релизе отсутствует архив для этой системы")?;
    if !(1..=MAX_ARCHIVE).contains(&asset.size) || asset.digest.is_none() {
        return Err("GitHub не предоставил размер или SHA-256 подходящего архива".into());
    }
    let url = format!("{DOWNLOADS}/v{version}/{asset_name}");
    let bytes = fetch(&client, &url, asset.size)?;
    let exe = env::current_exe()?.canonicalize()?;
    let dir = tempfile::Builder::new()
        .prefix(".clify-update-")
        .tempdir_in(exe.parent().ok_or("Каталог CLIFY недоступен")?)?;
    let binary = verified_binary(asset, &bytes, dir.path())?;
    // A replacement may require a newer system runtime (e.g. glibc). Verify
    // that the staged client actually starts before touching the installation.
    #[cfg(unix)]
    fs::set_permissions(&binary, exe.metadata()?.permissions())?;
    let probe = std::process::Command::new(&binary)
        .arg("--version")
        .output()?;
    if !probe.status.success()
        || String::from_utf8_lossy(&probe.stdout).trim() != format!("CLIFY {version}")
    {
        return Err(
            "Новая сборка не запускается на этой системе или её версия не совпадает с тегом".into(),
        );
    }
    install_binary(&exe, &binary)?;
    Ok(Some(version))
}

#[cfg(unix)]
fn install_binary(exe: &Path, binary: &Path) -> io::Result<()> {
    fs::rename(binary, exe)
}

#[cfg(windows)]
fn install_binary(exe: &Path, binary: &Path) -> io::Result<()> {
    // Windows keeps a running image mapped. Keep it available for rollback
    // until the verified replacement has moved into its final location.
    let old = binary.with_extension("previous.exe");
    fs::rename(exe, &old)?;
    if let Err(error) = fs::rename(binary, exe) {
        fs::rename(&old, exe)?;
        return Err(error);
    }
    if fs::remove_file(&old).is_err() {
        let _ = self_replace::self_delete_at(&old);
    }
    Ok(())
}

pub fn run() -> std::result::Result<(String, bool), String> {
    match install_latest() {
        Ok(Some(version)) => Ok((
            format!("CLIFY {version} установлен. Перезапустите клиент."),
            true,
        )),
        Ok(None) => Ok((format!("CLIFY {VERSION} · обновление не требуется"), false)),
        Err(e) => Err(format!("Обновление CLIFY: {e}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[cfg(windows)]
    use std::io::Write;

    fn packaged(data: &[u8]) -> Vec<u8> {
        #[cfg(unix)]
        {
            let gzip = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
            let mut tar = tar::Builder::new(gzip);
            let mut header = tar::Header::new_gnu();
            header.set_size(data.len() as u64);
            header.set_mode(0o755);
            tar.append_data(&mut header, "clify", data).unwrap();
            tar.into_inner().unwrap().finish().unwrap()
        }
        #[cfg(windows)]
        {
            let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
            zip.start_file("clify.exe", zip::write::SimpleFileOptions::default())
                .unwrap();
            zip.write_all(data).unwrap();
            zip.finish().unwrap().into_inner()
        }
    }

    #[test]
    fn verified_update_replaces_only_after_integrity_checks() {
        let dir = tempfile::tempdir().unwrap();
        let installed = dir.path().join("installed");
        let staging = tempfile::tempdir_in(dir.path()).unwrap();
        fs::write(&installed, b"old").unwrap();
        let bytes = packaged(b"new");
        let mut asset = Asset {
            name: archive(OS, ARCH).unwrap_or("test").into(),
            size: bytes.len() as u64,
            digest: None,
        };
        assert!(verified_binary(&asset, &bytes, staging.path()).is_err());
        asset.digest = Some(format!("sha256:{:x}", Sha256::digest(&bytes)));
        let mut damaged = bytes.clone();
        damaged[0] ^= 1;
        assert!(verified_binary(&asset, &damaged, staging.path()).is_err());
        assert_eq!(fs::read(&installed).unwrap(), b"old");
        let new = verified_binary(&asset, &bytes, staging.path()).unwrap();
        install_binary(&installed, &new).unwrap();
        assert_eq!(fs::read(&installed).unwrap(), b"new");
    }
}
