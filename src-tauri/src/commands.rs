use crate::models::{
    Account, AppState, GameInventory, GamePaths, HardwareInfo, JavaInstallation, Profile, Settings,
};
use crate::services::{core::Core, performance, runtime, storage::validate_absolute_path};
use crate::window::DesktopWindow;
use serde::Serialize;
use std::path::PathBuf;
use tauri::{AppHandle, Emitter, State, WebviewWindow, ipc::Channel};
use tauri_plugin_dialog::{DialogExt, FilePath};
use tauri_plugin_opener::OpenerExt;
use tokio::sync::oneshot;

#[tauri::command]
pub async fn get_app_state(
    core: State<'_, Core>,
    desktop: State<'_, DesktopWindow>,
) -> Result<AppState, String> {
    let state = core.state().await?;
    desktop.set_tray(state.settings.integrations.tray);
    Ok(state)
}

fn notify(window: &WebviewWindow, state: AppState) -> AppState {
    let _ = window.emit("launcher-state-changed", &state);
    state
}

#[tauri::command]
pub async fn save_settings(
    window: WebviewWindow,
    core: State<'_, Core>,
    desktop: State<'_, DesktopWindow>,
    settings: Settings,
) -> Result<AppState, String> {
    let state = core.save_settings(settings).await?;
    desktop.set_tray(state.settings.integrations.tray);
    Ok(notify(&window, state))
}

#[tauri::command]
pub async fn complete_first_run(
    window: WebviewWindow,
    core: State<'_, Core>,
    account: Account,
    profile: Option<Profile>,
) -> Result<AppState, String> {
    Ok(notify(
        &window,
        core.complete_first_run(account, profile).await?,
    ))
}

#[tauri::command]
pub async fn reset_first_run(
    window: WebviewWindow,
    core: State<'_, Core>,
) -> Result<AppState, String> {
    Ok(notify(&window, core.reset_first_run().await?))
}

#[tauri::command]
pub async fn save_profile(
    window: WebviewWindow,
    core: State<'_, Core>,
    id: Option<String>,
    profile: Profile,
) -> Result<AppState, String> {
    Ok(notify(&window, core.save_profile(id, profile).await?))
}

#[tauri::command]
pub async fn select_profile(
    window: WebviewWindow,
    core: State<'_, Core>,
    id: String,
) -> Result<AppState, String> {
    Ok(notify(&window, core.select_profile(id).await?))
}

#[tauri::command]
pub async fn delete_profile(
    window: WebviewWindow,
    core: State<'_, Core>,
    id: String,
) -> Result<AppState, String> {
    Ok(notify(&window, core.delete_profile(id).await?))
}

#[tauri::command]
pub async fn prepare_directories(
    core: State<'_, Core>,
    paths: GamePaths,
) -> Result<GamePaths, String> {
    core.prepare_directories(paths).await
}

pub(crate) async fn chosen_path(
    receiver: oneshot::Receiver<Option<FilePath>>,
) -> Result<Option<PathBuf>, String> {
    let choice = receiver
        .await
        .map_err(|_| "Не удалось получить выбор из системного диалога.")?;
    choice
        .map(|value| {
            let path = value.into_path().map_err(|error| error.to_string())?;
            validate_absolute_path(&path)?;
            Ok(path)
        })
        .transpose()
}

#[tauri::command]
pub async fn pick_directory(
    window: WebviewWindow,
    initial: Option<PathBuf>,
) -> Result<Option<PathBuf>, String> {
    let mut dialog = window
        .dialog()
        .file()
        .set_parent(&window)
        .set_title("Выберите папку");
    if let Some(path) = initial {
        validate_absolute_path(&path)?;
        if tokio::fs::metadata(&path)
            .await
            .is_ok_and(|metadata| metadata.is_dir())
        {
            dialog = dialog.set_directory(path);
        }
    }
    let (sender, receiver) = oneshot::channel();
    dialog.pick_folder(move |path| {
        let _ = sender.send(path);
    });
    chosen_path(receiver).await
}

#[tauri::command]
pub async fn get_hardware() -> Result<HardwareInfo, String> {
    tokio::task::spawn_blocking(performance::inspect)
        .await
        .map_err(|error| format!("Не удалось получить характеристики компьютера: {error}"))
}

#[tauri::command]
pub async fn get_game_inventory(core: State<'_, Core>) -> Result<GameInventory, String> {
    core.game_inventory().await
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct JavaDiscoveryProgress {
    checked: usize,
    total: usize,
    found: usize,
}

#[tauri::command]
pub async fn discover_java(
    core: State<'_, Core>,
    progress: Channel<JavaDiscoveryProgress>,
) -> Result<Vec<JavaInstallation>, String> {
    let settings = core.state().await?.settings;
    let paths = tokio::task::spawn_blocking(move || {
        let mut paths = runtime::discover(&settings.paths.runtime);
        if !settings.java_path.is_empty() {
            paths.insert(0, PathBuf::from(settings.java_path));
        }
        paths
    })
    .await
    .map_err(|error| format!("Не удалось завершить поиск Java: {error}"))?;
    let total = paths.len();
    let mut installations = Vec::new();
    let _ = progress.send(JavaDiscoveryProgress {
        checked: 0,
        total,
        found: 0,
    });
    for (index, path) in paths.into_iter().enumerate() {
        if let Ok(installation) = runtime::verify(&path).await
            && !installations
                .iter()
                .any(|entry: &JavaInstallation| entry.path == installation.path)
        {
            installations.push(installation);
        }
        let _ = progress.send(JavaDiscoveryProgress {
            checked: index + 1,
            total,
            found: installations.len(),
        });
    }
    Ok(installations)
}

#[tauri::command]
pub async fn pick_java(window: WebviewWindow) -> Result<Option<JavaInstallation>, String> {
    let (sender, receiver) = oneshot::channel();
    let dialog = window
        .dialog()
        .file()
        .set_parent(&window)
        .set_title(if cfg!(windows) {
            "Выберите java.exe"
        } else {
            "Выберите исполняемый файл java"
        });
    #[cfg(windows)]
    let dialog = dialog.add_filter("Приложение Java", &["exe"]);
    dialog.pick_file(move |path| {
        let _ = sender.send(path);
    });
    match chosen_path(receiver).await? {
        Some(path) => runtime::verify(&path).await.map(Some),
        None => Ok(None),
    }
}

#[tauri::command]
pub async fn open_game_directory(app: AppHandle, core: State<'_, Core>) -> Result<(), String> {
    let path = core.game_directory().await?;
    tokio::task::spawn_blocking(move || {
        app.opener()
            .open_path(path.to_string_lossy(), None::<&str>)
            .map_err(|error| format!("Не удалось открыть папку игры: {error}"))
    })
    .await
    .map_err(|error| format!("Не удалось открыть папку игры: {error}"))?
}

#[tauri::command]
pub fn app_version(app: AppHandle) -> String {
    app.package_info().version.to_string()
}
