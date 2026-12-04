//! "Other apps" in Settings → About: the author's other programs, downloaded
//! straight from the latest GitHub release of their repository.

use serde::Serialize;
use std::io::Write;
use std::path::{Path, PathBuf};
use tauri::{AppHandle, Emitter, Manager};

/// Only these repositories can be downloaded from.
const REPOS: &[&str] = &["RubintRuben/ytdownloader"];

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct Release {
    pub version: String,
    pub file: String,
    pub size: u64,
    url: String,
}

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
struct Progress {
    repo: String,
    received: u64,
    total: u64,
}

fn client() -> Result<reqwest::Client, String> {
    // reqwest's TLS comes without a crypto provider here (same setup as the
    // updater plugin, which installs this one too).
    let _ = rustls::crypto::ring::default_provider().install_default();
    reqwest::Client::builder()
        .user_agent(concat!("Reverse/", env!("CARGO_PKG_VERSION")))
        .build()
        .map_err(|e| e.to_string())
}

fn check_repo(repo: &str) -> Result<(), String> {
    if REPOS.contains(&repo) {
        Ok(())
    } else {
        Err("Unknown app".into())
    }
}

/// The installer of a repository's latest release: a setup program if there
/// is one, else an MSI, else the (portable) program itself.
pub async fn latest(repo: &str) -> Result<Release, String> {
    check_repo(repo)?;
    let url = format!("https://api.github.com/repos/{repo}/releases/latest");
    let resp = client()?
        .get(url)
        .header("Accept", "application/vnd.github+json")
        .send()
        .await
        .map_err(|e| e.to_string())?;
    if !resp.status().is_success() {
        return Err(format!("GitHub: {}", resp.status()));
    }
    let v: serde_json::Value = resp.json().await.map_err(|e| e.to_string())?;
    let assets = v["assets"].as_array().cloned().unwrap_or_default();
    let name = |a: &serde_json::Value| a["name"].as_str().unwrap_or("").to_lowercase();
    let rank = |a: &serde_json::Value| {
        let n = name(a);
        if n.ends_with(".exe") && (n.contains("setup") || n.contains("install")) {
            0
        } else if n.ends_with(".msi") {
            1
        } else if n.ends_with(".exe") {
            2
        } else {
            9
        }
    };
    let asset = assets.iter().filter(|a| rank(a) < 9).min_by_key(|a| rank(a)).ok_or("No Windows download in the latest release")?;
    Ok(Release {
        version: v["tag_name"].as_str().unwrap_or("").trim_start_matches('v').to_string(),
        file: asset["name"].as_str().unwrap_or("download.exe").to_string(),
        size: asset["size"].as_u64().unwrap_or(0),
        url: asset["browser_download_url"].as_str().unwrap_or("").to_string(),
    })
}

/// A file name in `dir` that is free (the program may be running from an
/// earlier download, so it cannot always be replaced).
fn free_path(dir: &Path, file: &str) -> PathBuf {
    let p = dir.join(file);
    if !p.exists() || std::fs::OpenOptions::new().write(true).open(&p).is_ok() {
        return p;
    }
    let (stem, ext) = file.rsplit_once('.').unwrap_or((file, ""));
    (1..100).map(|i| dir.join(format!("{stem} ({i}).{ext}"))).find(|p| !p.exists()).unwrap_or(p)
}

/// Downloads the latest release into the Downloads folder, reporting
/// progress as "app-download" events. Returns the saved file.
pub async fn download(app: &AppHandle, repo: &str) -> Result<PathBuf, String> {
    let rel = latest(repo).await?;
    let dir = app.path().download_dir().map_err(|e| e.to_string())?;
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let dest = free_path(&dir, &rel.file);
    let part = dest.with_extension("part");
    let mut resp = client()?.get(&rel.url).send().await.map_err(|e| e.to_string())?;
    if !resp.status().is_success() {
        return Err(format!("GitHub: {}", resp.status()));
    }
    let total = resp.content_length().unwrap_or(rel.size);
    let mut file = std::fs::File::create(&part).map_err(|e| e.to_string())?;
    let mut received = 0u64;
    let mut last_emit = 0u64;
    let result: Result<(), String> = async {
        while let Some(chunk) = resp.chunk().await.map_err(|e| e.to_string())? {
            file.write_all(&chunk).map_err(|e| e.to_string())?;
            received += chunk.len() as u64;
            if received - last_emit > 512 * 1024 || received == total {
                last_emit = received;
                let _ = app.emit("app-download", Progress { repo: repo.to_string(), received, total });
            }
        }
        file.flush().map_err(|e| e.to_string())
    }
    .await;
    drop(file);
    if let Err(e) = result {
        let _ = std::fs::remove_file(&part);
        return Err(e);
    }
    if total > 0 && received != total {
        let _ = std::fs::remove_file(&part);
        return Err("The download was cut off".into());
    }
    let _ = std::fs::remove_file(&dest);
    std::fs::rename(&part, &dest).map_err(|e| e.to_string())?;
    Ok(dest)
}

/// Starts a downloaded installer / program (only ones in the Downloads folder).
pub fn open(app: &AppHandle, path: &Path) -> Result<(), String> {
    let dir = app.path().download_dir().map_err(|e| e.to_string())?;
    let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("").to_lowercase();
    if path.parent() != Some(dir.as_path()) || !path.is_file() || !matches!(ext.as_str(), "exe" | "msi") {
        return Err("Not a downloaded app".into());
    }
    let mut cmd = if ext == "msi" {
        let mut c = std::process::Command::new("msiexec");
        c.arg("/i").arg(path);
        c
    } else {
        std::process::Command::new(path)
    };
    cmd.current_dir(&dir).spawn().map(|_| ()).map_err(|e| e.to_string())
}
