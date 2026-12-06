use crate::{
    commands::chosen_path,
    models::{AppState, GameBehavior, JavaInstallation, Loader, LocalProfile, Profile, unix_now},
    services::{
        accounts::MicrosoftAuth,
        core::Core,
        launch::{GameExit, LaunchProgress, LaunchStage, Launcher, VersionCatalog},
        runtime, storage, worlds,
    },
    window,
};
use serde::{Deserialize, Serialize};
use std::{
    fs,
    io::{self, Read, Seek, SeekFrom},
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
};
use tauri::{AppHandle, Emitter, LogicalSize, Manager, State, WebviewWindow, ipc::Channel};
use tauri_plugin_dialog::DialogExt;
use tokio::sync::oneshot;
use uuid::Uuid;
use zip::{ZipArchive, ZipWriter, write::SimpleFileOptions};

#[derive(Default)]
pub struct GameActivity {
    quick: Mutex<Option<String>>,
    playing: Arc<AtomicBool>,
}

pub struct GamePermit(Arc<AtomicBool>);

impl Drop for GamePermit {
    fn drop(&mut self) {
        self.0.store(false, Ordering::Release);
    }
}

impl GameActivity {
    pub fn reserve(&self, message: &str) -> Result<GamePermit, String> {
        if self.playing.swap(true, Ordering::AcqRel) {
            return Err(message.into());
        }
        Ok(GamePermit(Arc::clone(&self.playing)))
    }
}

fn shortcut_id(args: impl IntoIterator<Item = String>) -> Option<String> {
    let args = args.into_iter().skip(1).collect::<Vec<_>>();
    if let [option, id] = args.as_slice()
        && option == "--launch-profile"
        && Uuid::parse_str(id).is_ok()
    {
        return Some(id.to_owned());
    }
    None
}

pub fn prepare_startup(app: &AppHandle) {
    if let Some(id) = shortcut_id(std::env::args()) {
        let activity = app.state::<GameActivity>();
        *activity.quick.lock().expect("quick launch state") = Some(id);
        if let Some(window) = app.get_webview_window("main") {
            let _ = window.set_fullscreen(false);
            let _ = window.unmaximize();
            let _ = window.set_min_size(Some(LogicalSize::new(390., 285.)));
            let _ = window.set_size(LogicalSize::new(520., 360.));
            let _ = window.center();
        }
    }
    window::show_main(app);
}

pub fn forward_quick_launch(app: &AppHandle, args: Vec<String>) -> bool {
    if let Some(id) = shortcut_id(args)
        && let Some(activity) = app.try_state::<GameActivity>()
    {
        *activity.quick.lock().expect("quick launch state") = Some(id.clone());
        let _ = app.emit("launcher-quick-launch", id);
        return true;
    }
    false
}

#[tauri::command]
pub fn take_quick_launch(activity: State<'_, GameActivity>) -> Result<Option<String>, String> {
    Ok(activity
        .quick
        .lock()
        .map_err(|error| error.to_string())?
        .take())
}

#[tauri::command]
pub fn open_launcher(app: AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.set_min_size(Some(LogicalSize::new(740., 480.)));
        if window
            .inner_size()
            .is_ok_and(|size| size.width < 740 || size.height < 480)
        {
            let _ = window.set_size(LogicalSize::new(1220., 790.));
            let _ = window.center();
        }
    }
    window::show_main(&app);
}

#[tauri::command]
pub async fn minecraft_versions(
    core: State<'_, Core>,
    launcher: State<'_, Launcher>,
) -> Result<VersionCatalog, String> {
    launcher
        .versions(&core.state().await?.settings.paths.minecraft)
        .await
}

#[tauri::command]
pub async fn minecraft_loader_versions(
    launcher: State<'_, Launcher>,
    loader: crate::models::Loader,
    minecraft: String,
) -> Result<Vec<String>, String> {
    launcher.loader_versions(loader, &minecraft).await
}

#[tauri::command]
pub async fn install_minecraft(
    core: State<'_, Core>,
    launcher: State<'_, Launcher>,
    id: String,
    progress: Channel<LaunchProgress>,
) -> Result<(), String> {
    let (settings, profile, _) = core.launch_context(&id).await?;
    let receipt_path = installation_path(&settings.paths, &profile);
    let receipt = InstallationReceipt {
        minecraft: profile.profile.minecraft.clone(),
        loader: profile.profile.loader,
        loader_version: profile.profile.loader_version.clone(),
        verified_at: unix_now(),
    };
    launcher
        .install(settings, profile, move |entry| {
            let _ = progress.send(entry);
        })
        .await?;
    tokio::task::spawn_blocking(move || {
        let receipt = InstallationReceipt {
            verified_at: unix_now(),
            ..receipt
        };
        storage::write_json(&receipt_path, &receipt)
    })
    .await
    .map_err(io_error)?
}

#[derive(Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct InstallationReceipt {
    minecraft: String,
    loader: Loader,
    loader_version: String,
    verified_at: u64,
}

fn installation_path(paths: &crate::models::GamePaths, profile: &LocalProfile) -> PathBuf {
    profile
        .game_directory(paths)
        .join(".eekrcraft-installation.json")
}

#[tauri::command]
pub async fn minecraft_installation(
    core: State<'_, Core>,
    id: String,
) -> Result<Option<InstallationReceipt>, String> {
    let (settings, profile, _) = core.launch_context(&id).await?;
    let path = installation_path(&settings.paths, &profile);
    if !storage::is_inventory_file(&path) {
        return Ok(None);
    }
    let receipt = storage::read_json::<InstallationReceipt>(&path).await?;
    Ok(receipt.filter(|receipt| {
        receipt.minecraft == profile.profile.minecraft
            && receipt.loader == profile.profile.loader
            && receipt.loader_version == profile.profile.loader_version
    }))
}

#[tauri::command]
pub async fn create_download_profile(
    app: AppHandle,
    core: State<'_, Core>,
    minecraft: String,
    loader: Loader,
    loader_version: String,
) -> Result<LocalProfile, String> {
    let name = match loader {
        Loader::Vanilla => format!("Minecraft {minecraft}"),
        _ => format!("{minecraft} · {loader:?}"),
    }
    .chars()
    .take(36)
    .collect();
    let profile = Profile {
        name,
        minecraft,
        loader,
        loader_version,
        source: Some("Каталог Minecraft".into()),
        ..Profile::default()
    };
    let (id, state) = core.create_profile(profile, true).await?;
    let created = state
        .profiles
        .iter()
        .find(|item| item.id == id)
        .cloned()
        .ok_or_else(|| "Созданный профиль не найден.".to_owned())?;
    let _ = app.emit("launcher-state-changed", state);
    Ok(created)
}

#[tauri::command]
pub async fn play_minecraft(
    app: AppHandle,
    core: State<'_, Core>,
    auth: State<'_, MicrosoftAuth>,
    launcher: State<'_, Launcher>,
    id: String,
    progress: Channel<LaunchProgress>,
    log: Channel<String>,
) -> Result<GameExit, String> {
    let activity = app.state::<GameActivity>();
    let _active = activity.reserve("Дождитесь завершения текущей операции с игровыми файлами.")?;
    let (settings, profile, account) = core.launch_context(&id).await?;
    let account =
        account.ok_or_else(|| "Выберите аккаунт Microsoft для этого профиля.".to_owned())?;
    let behavior = settings.game_behavior;
    let restore = settings.restore_after_play;
    let session = auth.session(&account).await?;
    let visibility = app.clone();
    let result = launcher
        .run(
            settings,
            profile,
            session,
            move |entry| {
                if matches!(entry.stage, LaunchStage::Running) {
                    let _ = visibility.emit("minecraft-running", true);
                    if let Some(window) = visibility.get_webview_window("main") {
                        match behavior {
                            GameBehavior::Keep => {}
                            GameBehavior::Minimize => {
                                let _ = window.minimize();
                            }
                            GameBehavior::Tray | GameBehavior::Hide => {
                                let _ = window.hide();
                            }
                        }
                    }
                }
                let _ = progress.send(entry);
            },
            move |line| {
                let _ = log.send(line);
            },
        )
        .await;
    let _ = app.emit("minecraft-running", false);
    if restore && behavior != GameBehavior::Keep {
        window::show_main(&app);
    }
    if let Ok(exit) = &result {
        let state = core.record_play(&id, exit.seconds).await?;
        let _ = app.emit("launcher-state-changed", state);
    }
    result
}

#[tauri::command]
pub fn cancel_minecraft(launcher: State<'_, Launcher>, id: String) -> Result<(), String> {
    launcher.cancel(&id)
}

#[tauri::command]
pub fn stop_minecraft(launcher: State<'_, Launcher>, id: String) -> Result<(), String> {
    launcher.stop(&id)
}

#[tauri::command]
pub async fn install_java_runtime(
    core: State<'_, Core>,
    launcher: State<'_, Launcher>,
    major: u16,
) -> Result<JavaInstallation, String> {
    let directory = core.state().await?.settings.paths.runtime;
    launcher
        .maintain(runtime::install_managed(&directory, major))
        .await
}

#[tauri::command]
pub async fn list_managed_java(
    core: State<'_, Core>,
) -> Result<Vec<runtime::ManagedRuntime>, String> {
    runtime::list_managed(&core.state().await?.settings.paths.runtime).await
}

#[tauri::command]
pub async fn remove_managed_java(
    core: State<'_, Core>,
    launcher: State<'_, Launcher>,
    id: String,
) -> Result<(), String> {
    let state = core.state().await?;
    let protected_paths = state
        .profiles
        .into_iter()
        .filter_map(|record| record.profile.java_path)
        .chain(std::iter::once(state.settings.java_path))
        .collect();
    launcher
        .maintain(runtime::remove_managed(
            &state.settings.paths.runtime,
            &id,
            protected_paths,
        ))
        .await
}

#[tauri::command]
pub async fn archive_profile(
    app: AppHandle,
    core: State<'_, Core>,
    id: String,
    archived: bool,
) -> Result<AppState, String> {
    let state = core.archive_profile(id, archived).await?;
    let _ = app.emit("launcher-state-changed", &state);
    Ok(state)
}

#[tauri::command]
pub async fn duplicate_profile(
    app: AppHandle,
    core: State<'_, Core>,
    id: String,
    name: String,
) -> Result<AppState, String> {
    let (_, mut record, _) = core.launch_context(&id).await?;
    record.profile.name = name;
    let (_, state) = core.create_profile(record.profile, false).await?;
    let _ = app.emit("launcher-state-changed", &state);
    Ok(state)
}

#[tauri::command]
pub async fn export_profile(
    window: WebviewWindow,
    core: State<'_, Core>,
    id: String,
) -> Result<bool, String> {
    let (_, record, _) = core.launch_context(&id).await?;
    let mut profile = record.profile;
    profile.account_id = None;
    profile.java_path = None;
    let (sender, receiver) = oneshot::channel();
    window
        .dialog()
        .file()
        .set_parent(&window)
        .set_file_name("eekrCraft-profile.json")
        .set_title("Экспорт настроек профиля")
        .add_filter("Профиль eekrCraft", &["json"])
        .save_file(move |path| {
            let _ = sender.send(path);
        });
    let Some(path) = chosen_path(receiver).await? else {
        return Ok(false);
    };
    tokio::task::spawn_blocking(move || storage::write_json(&path, &profile))
        .await
        .map_err(io_error)??;
    Ok(true)
}

#[tauri::command]
pub async fn import_profile(
    window: WebviewWindow,
    core: State<'_, Core>,
) -> Result<Option<AppState>, String> {
    let (sender, receiver) = oneshot::channel();
    window
        .dialog()
        .file()
        .set_parent(&window)
        .set_title("Импорт настроек профиля")
        .add_filter("Профиль eekrCraft", &["json"])
        .pick_file(move |path| {
            let _ = sender.send(path);
        });
    let Some(path) = chosen_path(receiver).await? else {
        return Ok(None);
    };
    let mut profile = storage::read_json::<Profile>(&path)
        .await?
        .ok_or_else(|| "Файл профиля не найден.".to_owned())?;
    profile.account_id = None;
    profile.java_path = None;
    profile.jvm = None;
    let (_, state) = core.create_profile(profile, true).await?;
    let _ = window.emit("launcher-state-changed", &state);
    Ok(Some(state))
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DoctorReport {
    game_directory: PathBuf,
    java: Option<JavaInstallation>,
    java_error: Option<String>,
    crash_reports: Vec<String>,
    worlds: Vec<String>,
    free_bytes: Option<u64>,
    findings: Vec<&'static str>,
}

fn diagnose_log(text: &str) -> Vec<&'static str> {
    let log = text.to_ascii_lowercase();
    [
        (["unsupportedclassversionerror", "compiled by a more recent version of the java runtime", "java class file version"],
         "Версия Java слишком старая для Minecraft или одного из модов. Укажите подходящую Java в настройках профиля."),
        (["outofmemoryerror", "java heap space", "could not reserve enough space"],
         "Java не хватило памяти. Проверьте выделенную память и объём свободной оперативной памяти."),
        (["glfw error 65542", "wgl: the driver does not appear to support", "pixel format not accelerated"],
         "Minecraft сообщил об ошибке графического драйвера OpenGL. Проверьте драйвер видеокарты."),
        (["incompatible mods found", "missing mandatory dependencies", "mod resolution encountered an incompatible mod set"],
         "Загрузчик сообщил о несовместимых модах или отсутствующих зависимостях. Проверьте список модов профиля."),
        (["zipexception", "invalid or corrupt jarfile", "zip end header not found"],
         "В журнале есть ошибка чтения архива. Проверьте игровые файлы и целостность установленных модов."),
    ].into_iter().filter_map(|(patterns, message)| patterns.iter().any(|pattern| log.contains(pattern)).then_some(message)).collect()
}

fn recent_game_log(path: &Path) -> Vec<&'static str> {
    let Ok(files) = storage::list_inventory(path, |path, entry| {
        entry.is_file()
            && path
                .file_name()
                .and_then(|name| name.to_str())
                .is_some_and(|name| name.starts_with("eekrcraft-") && name.ends_with(".log"))
    }) else {
        return Vec::new();
    };
    let Some(name) = files.last() else {
        return Vec::new();
    };
    let Ok(mut file) = fs::File::open(path.join(name)) else {
        return Vec::new();
    };
    let Ok(metadata) = file.metadata() else {
        return Vec::new();
    };
    if file
        .seek(SeekFrom::Start(metadata.len().saturating_sub(96 * 1024)))
        .is_err()
    {
        return Vec::new();
    }
    let mut buffer = Vec::new();
    if file.take(96 * 1024).read_to_end(&mut buffer).is_err() {
        return Vec::new();
    }
    diagnose_log(&String::from_utf8_lossy(&buffer))
}

#[tauri::command]
pub async fn doctor_report(core: State<'_, Core>, id: String) -> Result<DoctorReport, String> {
    let (settings, profile, _) = core.launch_context(&id).await?;
    let game_directory = profile.game_directory(&settings.paths);
    let candidate = profile
        .profile
        .java_path
        .or_else(|| (!settings.java_path.is_empty()).then_some(settings.java_path));
    let mut java = None;
    let mut java_error = None;
    if let Some(candidate) = candidate {
        match runtime::working_java(Path::new(&candidate)).await {
            Ok(found) => java = Some(found),
            Err(error) => java_error = Some(error),
        }
    } else {
        java = runtime::list_managed(&settings.paths.runtime)
            .await?
            .into_iter()
            .next()
            .map(|runtime| runtime.installation);
    }
    tokio::task::spawn_blocking(move || {
        let disks = sysinfo::Disks::new_with_refreshed_list();
        let free_bytes = disks
            .iter()
            .filter(|disk| game_directory.starts_with(disk.mount_point()))
            .max_by_key(|disk| disk.mount_point().components().count())
            .map(sysinfo::Disk::available_space);
        Ok(DoctorReport {
            crash_reports: storage::list_inventory(
                &game_directory.join("crash-reports"),
                |path, entry| {
                    entry.is_file()
                        && path
                            .extension()
                            .is_some_and(|ext| ext.eq_ignore_ascii_case("txt"))
                },
            )?,
            worlds: worlds::local(&game_directory)?,
            findings: recent_game_log(&game_directory.join("logs")),
            game_directory,
            java,
            java_error,
            free_bytes,
        })
    })
    .await
    .map_err(io_error)?
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WorldBackup {
    file_name: String,
    bytes: u64,
    world: Option<String>,
}

fn backup_folder(app: &AppHandle, id: &str) -> Result<PathBuf, String> {
    let id = Uuid::parse_str(id).map_err(io_error)?;
    Ok(app
        .path()
        .app_local_data_dir()
        .map_err(io_error)?
        .join("vault")
        .join(id.to_string()))
}

fn local_entry(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok_and(|entry| {
        if entry.file_type().is_symlink() {
            return false;
        }
        #[cfg(windows)]
        {
            use std::os::windows::fs::MetadataExt;
            if entry.file_attributes() & 0x400 != 0 {
                return false;
            }
        }
        entry.is_dir() || entry.is_file()
    })
}

fn write_backup(
    zip: &mut ZipWriter<&mut fs::File>,
    root: &Path,
    path: &Path,
) -> Result<(), String> {
    for entry in fs::read_dir(path).map_err(io_error)? {
        let path = entry.map_err(io_error)?.path();
        if !local_entry(&path) {
            continue;
        }
        if path.is_dir() {
            write_backup(zip, root, &path)?;
        } else {
            let name = path
                .strip_prefix(root)
                .map_err(io_error)?
                .to_str()
                .ok_or_else(|| "Имя файла мира не кодируется в UTF-8.".to_owned())?
                .replace('\\', "/");
            zip.start_file(name, SimpleFileOptions::default().large_file(true))
                .map_err(io_error)?;
            io::copy(&mut fs::File::open(&path).map_err(io_error)?, zip).map_err(io_error)?;
        }
    }
    Ok(())
}

#[tauri::command]
pub async fn create_world_backup(
    app: AppHandle,
    core: State<'_, Core>,
    activity: State<'_, GameActivity>,
    id: String,
    world: String,
) -> Result<WorldBackup, String> {
    let permit = activity.reserve("Закройте Minecraft перед резервным копированием мира.")?;
    let folder = backup_folder(&app, &id)?;
    let (settings, profile, _) = core.launch_context(&id).await?;
    let base = profile.game_directory(&settings.paths);
    tokio::task::spawn_blocking(move || {
        let _permit = permit;
        if !worlds::local(&base)?.contains(&world) {
            return Err("Мир не найден в выбранном профиле.".into());
        }
        let source = base.join("saves").join(&world);
        if !local_entry(&source) {
            return Err("Выберите локальный мир.".into());
        }
        fs::create_dir_all(&folder).map_err(io_error)?;
        let file_name = format!("{}-{}.zip", unix_now(), Uuid::new_v4().simple());
        let mut file = tempfile::NamedTempFile::new_in(&folder).map_err(io_error)?;
        {
            let mut archive = ZipWriter::new(file.as_file_mut());
            archive.set_comment(world.clone());
            write_backup(&mut archive, &source, &source)?;
            archive.finish().map_err(io_error)?;
        }
        let bytes = file.as_file().metadata().map_err(io_error)?.len();
        file.as_file().sync_all().map_err(io_error)?;
        file.persist_noclobber(folder.join(&file_name))
            .map_err(io_error)?;
        Ok(WorldBackup {
            file_name,
            bytes,
            world: Some(world),
        })
    })
    .await
    .map_err(io_error)?
}

#[tauri::command]
pub async fn list_world_backups(app: AppHandle, id: String) -> Result<Vec<WorldBackup>, String> {
    let folder = backup_folder(&app, &id)?;
    tokio::task::spawn_blocking(move || {
        let mut files =
            storage::list_inventory(&folder, |path, entry| entry.is_file() && valid_backup(path))?;
        files.reverse();
        Ok(files
            .into_iter()
            .filter_map(|file_name| {
                let path = folder.join(&file_name);
                let bytes = fs::metadata(&path).ok()?.len();
                let world = fs::File::open(&path)
                    .ok()
                    .and_then(|file| ZipArchive::new(file).ok())
                    .and_then(|zip| {
                        let comment = std::str::from_utf8(zip.comment()).ok()?;
                        (!comment.is_empty()
                            && comment.len() <= 255
                            && !comment.chars().any(char::is_control))
                        .then(|| comment.to_owned())
                    });
                Some(WorldBackup {
                    file_name,
                    bytes,
                    world,
                })
            })
            .collect())
    })
    .await
    .map_err(io_error)?
}

fn valid_backup(path: &Path) -> bool {
    if path.extension().and_then(|value| value.to_str()) != Some("zip") {
        return false;
    }
    path.file_stem()
        .and_then(|name| name.to_str())
        .and_then(|name| name.split_once('-'))
        .is_some_and(|(stamp, id)| stamp.parse::<u64>().is_ok() && Uuid::parse_str(id).is_ok())
}

#[tauri::command]
pub async fn restore_world_backup(
    app: AppHandle,
    core: State<'_, Core>,
    activity: State<'_, GameActivity>,
    id: String,
    file_name: String,
) -> Result<String, String> {
    let permit = activity.reserve("Закройте Minecraft перед восстановлением мира.")?;
    let archive_name = Path::new(&file_name);
    if archive_name.components().count() != 1 || !valid_backup(archive_name) {
        return Err("Некорректное имя резервной копии.".into());
    }
    let (settings, profile, _) = core.launch_context(&id).await?;
    let source = backup_folder(&app, &id)?.join(file_name);
    let target = profile.game_directory(&settings.paths).join("saves");
    tokio::task::spawn_blocking(move || {
        let _permit = permit;
        if !storage::is_inventory_file(&source) { return Err("Резервная копия не найдена.".into()); }
        let target = storage::prepare_directory(&target)?;
        let staged = tempfile::tempdir_in(&target).map_err(io_error)?;
        let mut archive = ZipArchive::new(fs::File::open(source).map_err(io_error)?).map_err(io_error)?;
        for index in 0..archive.len() {
            let mut file = archive.by_index(index).map_err(io_error)?;
            let relative = file.enclosed_name().filter(|path| path.components().all(|part|
                matches!(part, std::path::Component::Normal(name) if !name.to_string_lossy().contains(':'))))
                .ok_or_else(|| "Резервная копия содержит небезопасный путь.".to_owned())?;
            if file.is_symlink() { return Err("Резервная копия содержит ссылку.".into()); }
            let destination = staged.path().join(relative);
            if file.is_dir() {
                fs::create_dir_all(destination).map_err(io_error)?;
            } else {
                if let Some(parent) = destination.parent() { fs::create_dir_all(parent).map_err(io_error)?; }
                let mut output = fs::OpenOptions::new().write(true).create_new(true).open(destination).map_err(io_error)?;
                io::copy(&mut file, &mut output).map_err(io_error)?;
            }
        }
        if !storage::is_inventory_file(&staged.path().join("level.dat")) {
            return Err("В архиве отсутствует level.dat.".into());
        }
        let name = format!("eekrCraft-{}-{}", unix_now(), &Uuid::new_v4().simple().to_string()[..8]);
        fs::rename(staged.path(), target.join(&name)).map_err(io_error)?;
        Ok(name)
    }).await.map_err(io_error)?
}

#[tauri::command]
pub async fn create_profile_shortcut(
    app: AppHandle,
    core: State<'_, Core>,
    id: String,
) -> Result<PathBuf, String> {
    let (_, record, _) = core.launch_context(&id).await?;
    let desktop = app.path().desktop_dir().map_err(io_error)?;
    let executable = std::env::current_exe().map_err(io_error)?;
    tokio::task::spawn_blocking(move || {
        shortcut(desktop, executable, &record.id, &record.profile.name)
    })
    .await
    .map_err(io_error)?
}

#[cfg(windows)]
fn shortcut(
    desktop: PathBuf,
    executable: PathBuf,
    id: &str,
    name: &str,
) -> Result<PathBuf, String> {
    use std::os::windows::process::CommandExt;
    let name = name
        .chars()
        .map(|ch| {
            if "<>:\"/\\|?*".contains(ch) || ch.is_control() {
                '_'
            } else {
                ch
            }
        })
        .collect::<String>();
    let destination = desktop.join(format!(
        "eekrCraft - {} - {}.lnk",
        name.trim_end_matches(['.', ' ']),
        &id[..8]
    ));
    let mut command = std::process::Command::new("powershell.exe");
    let status = command
        .creation_flags(0x0800_0000)
        .args([
            "-NoProfile",
            "-NonInteractive",
            "-Command",
            r#"
          $ErrorActionPreference='Stop'
          $shell=New-Object -ComObject WScript.Shell
          $link=$shell.CreateShortcut($env:EEKR_LINK_DESTINATION)
          $link.TargetPath=$env:EEKR_LINK_EXECUTABLE
          $link.Arguments='--launch-profile ' + $env:EEKR_LINK_PROFILE
          $link.WorkingDirectory=Split-Path -LiteralPath $env:EEKR_LINK_EXECUTABLE
          $link.IconLocation=$env:EEKR_LINK_EXECUTABLE + ',0'
          $link.Description='Запустить профиль Minecraft'
          $link.Save()
        "#,
        ])
        .env("EEKR_LINK_DESTINATION", &destination)
        .env("EEKR_LINK_EXECUTABLE", executable)
        .env("EEKR_LINK_PROFILE", id)
        .status()
        .map_err(io_error)?;
    if !status.success() {
        return Err("Windows не смогла создать ярлык профиля.".into());
    }
    Ok(destination)
}

#[cfg(not(windows))]
fn shortcut(
    _desktop: PathBuf,
    _executable: PathBuf,
    _id: &str,
    _name: &str,
) -> Result<PathBuf, String> {
    Err("Ярлыки прямого запуска сейчас доступны в Windows.".into())
}

fn io_error(error: impl std::fmt::Display) -> String {
    error.to_string()
}
