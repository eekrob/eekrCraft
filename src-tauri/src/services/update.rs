use crate::{
    game_commands::GameActivity,
    models::{ComponentStage, ComponentStatus, UpdateChannel, unix_now},
};
use reqwest::{Client, Url};
use serde::{Deserialize, Serialize};
use std::time::Duration;
use tauri::{AppHandle, Manager, State, ipc::Channel};
use tauri_plugin_opener::OpenerExt;
use tauri_plugin_updater::{Update, UpdaterExt};
use tokio::sync::Mutex;

use super::{launch::Launcher, storage};

const REPO: &str = "https://github.com/eekrob/eekrCraft";
const RELEASES: &str = "https://api.github.com/repos/eekrob/eekrCraft/releases";
pub const STATUS: ComponentStatus = ComponentStatus {
    name: "eekrUpdate",
    stage: ComponentStage::Available,
};

#[derive(Default)]
pub struct Updates {
    session: Mutex<UpdateSession>,
}

#[derive(Default)]
struct UpdateSession {
    candidate: Option<Update>,
    package: Option<Vec<u8>>,
    on_close: bool,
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
    size: u64,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Candidate {
    version: String,
    notes: Option<String>,
    date: Option<String>,
    bytes: Option<u64>,
}

#[derive(Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct VersionEntry {
    version: String,
    opened_at: u64,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateOverview {
    version: String,
    history: Vec<VersionEntry>,
    upgraded: bool,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DownloadProgress {
    phase: &'static str,
    downloaded: u64,
    total: Option<u64>,
}

#[tauri::command]
pub async fn update_overview(
    app: AppHandle,
    updates: State<'_, Updates>,
) -> Result<UpdateOverview, String> {
    let _operation = updates.session.lock().await;
    let version = app.package_info().version.to_string();
    let path = app
        .path()
        .app_local_data_dir()
        .map_err(error)?
        .join("versions.json");
    let mut history: Vec<VersionEntry> = storage::read_json(&path).await?.unwrap_or_default();
    let changed = history.first().is_none_or(|entry| entry.version != version);
    let upgraded = changed && !history.is_empty();
    if changed {
        history.insert(
            0,
            VersionEntry {
                version: version.clone(),
                opened_at: unix_now(),
            },
        );
        history.truncate(100);
        let history_copy = history.clone();
        tokio::task::spawn_blocking(move || storage::write_json(&path, &history_copy))
            .await
            .map_err(error)??;
    }
    Ok(UpdateOverview {
        version,
        history,
        upgraded,
    })
}

#[tauri::command]
pub async fn check_update(
    app: AppHandle,
    updates: State<'_, Updates>,
    channel: UpdateChannel,
) -> Result<Option<Candidate>, String> {
    let mut session = updates.session.lock().await;
    let client = Client::builder()
        .https_only(true)
        .timeout(Duration::from_secs(20))
        .user_agent(concat!("eekrCraft/", env!("CARGO_PKG_VERSION")))
        .build()
        .map_err(error)?;
    let releases: Vec<Release> = if channel == UpdateChannel::Stable {
        let response = client
            .get(format!("{RELEASES}/latest"))
            .send()
            .await
            .map_err(error)?;
        if response.status() == reqwest::StatusCode::NOT_FOUND {
            Vec::new()
        } else {
            vec![
                response
                    .error_for_status()
                    .map_err(error)?
                    .json()
                    .await
                    .map_err(error)?,
            ]
        }
    } else {
        client
            .get(format!("{RELEASES}?per_page=100"))
            .send()
            .await
            .map_err(error)?
            .error_for_status()
            .map_err(error)?
            .json()
            .await
            .map_err(error)?
    };
    let current = &app.package_info().version;
    let latest = releases
        .into_iter()
        .filter_map(|release| {
            if release.draft
                || !release
                    .assets
                    .iter()
                    .any(|asset| asset.name == "latest.json")
            {
                return None;
            }
            let version = release
                .tag_name
                .strip_prefix('v')?
                .parse::<semver::Version>()
                .ok()?;
            let matching = match channel {
                UpdateChannel::Stable => !release.prerelease && version.pre.is_empty(),
                UpdateChannel::Beta => {
                    release.prerelease && version.pre.as_str().starts_with("beta.")
                }
                UpdateChannel::Nightly => {
                    release.prerelease && version.pre.as_str().starts_with("nightly.")
                }
            };
            (matching && &version > current).then_some((version, release))
        })
        .max_by(|a, b| a.0.cmp(&b.0));
    let Some((version, release)) = latest else {
        *session = UpdateSession::default();
        return Ok(None);
    };
    let expected = Url::parse(&format!(
        "{REPO}/releases/download/{}/eekrCraft-Setup.exe",
        release.tag_name
    ))
    .map_err(error)?;
    let metadata = Url::parse(&format!(
        "{REPO}/releases/download/{}/latest.json",
        release.tag_name
    ))
    .map_err(error)?;
    let update = app
        .updater_builder()
        .endpoints(vec![metadata])
        .map_err(error)?
        .timeout(Duration::from_secs(180))
        .build()
        .map_err(error)?
        .check()
        .await
        .map_err(error)?
        .ok_or_else(|| "Метаданные релиза не содержат обновление для этой платформы.".to_owned())?;
    if update.version != version.to_string() || update.download_url != expected {
        return Err("Метаданные обновления не соответствуют выбранному релизу.".into());
    }
    if session
        .candidate
        .as_ref()
        .is_none_or(|item| item.signature != update.signature)
    {
        session.package = None;
        session.on_close = false;
    }
    let candidate = Candidate {
        version: update.version.clone(),
        notes: update.body.clone(),
        date: update.date.map(|date| date.date().to_string()),
        bytes: release
            .assets
            .iter()
            .find(|asset| asset.name == "eekrCraft-Setup.exe")
            .map(|asset| asset.size),
    };
    session.candidate = Some(update);
    Ok(Some(candidate))
}

#[tauri::command]
pub async fn download_update(
    updates: State<'_, Updates>,
    version: String,
    progress: Channel<DownloadProgress>,
) -> Result<(), String> {
    let mut session = updates.session.lock().await;
    let candidate = session
        .candidate
        .as_ref()
        .filter(|item| item.version == version)
        .ok_or_else(|| "Проверьте наличие обновления ещё раз.".to_owned())?;
    if session.package.is_some() {
        return Ok(());
    }
    let mut downloaded = 0u64;
    let package = candidate
        .download(
            |chunk, total| {
                downloaded = downloaded.saturating_add(chunk as u64);
                let _ = progress.send(DownloadProgress {
                    phase: "download",
                    downloaded,
                    total,
                });
            },
            || {
                let _ = progress.send(DownloadProgress {
                    phase: "verify",
                    downloaded: 0,
                    total: None,
                });
            },
        )
        .await
        .map_err(error)?;
    session.package = Some(package);
    Ok(())
}

#[tauri::command]
pub async fn install_update(
    app: AppHandle,
    updates: State<'_, Updates>,
    game: State<'_, GameActivity>,
    version: String,
) -> Result<(), String> {
    let session = updates.session.lock().await;
    install(&app, &session, &game, &version).await
}

#[tauri::command]
pub async fn defer_update_install(
    updates: State<'_, Updates>,
    version: String,
    on_close: bool,
) -> Result<(), String> {
    let mut session = updates.session.lock().await;
    if session.package.is_none()
        || session
            .candidate
            .as_ref()
            .is_none_or(|item| item.version != version)
    {
        return Err("Сначала скачайте выбранное обновление.".into());
    }
    session.on_close = on_close;
    Ok(())
}

#[tauri::command]
pub async fn install_deferred_update(
    app: AppHandle,
    updates: State<'_, Updates>,
    game: State<'_, GameActivity>,
) -> Result<(), String> {
    let Ok(mut session) = updates.session.try_lock() else {
        return Ok(());
    };
    if !session.on_close {
        return Ok(());
    }
    let Some(version) = session.candidate.as_ref().map(|item| item.version.clone()) else {
        return Ok(());
    };
    session.on_close = false;
    install(&app, &session, &game, &version).await
}

async fn install(
    app: &AppHandle,
    session: &UpdateSession,
    game: &GameActivity,
    version: &str,
) -> Result<(), String> {
    let release = session
        .candidate
        .as_ref()
        .filter(|item| item.version == version)
        .ok_or_else(|| "Проверьте наличие обновления ещё раз.".to_owned())?;
    let package = session
        .package
        .as_ref()
        .ok_or_else(|| "Сначала скачайте обновление.".to_owned())?;
    let _active = game.reserve("Пока Minecraft запущен, обновление можно только скачать.")?;
    let launcher = app.state::<Launcher>();
    launcher
        .maintain(async {
            release.install(package).map_err(error)?;
            app.restart()
        })
        .await
}

#[tauri::command]
pub fn open_releases(app: AppHandle) -> Result<(), String> {
    app.opener()
        .open_url(format!("{REPO}/releases"), None::<&str>)
        .map_err(error)
}

fn error(value: impl std::fmt::Display) -> String {
    format!("eekrUpdate: {value}")
}
