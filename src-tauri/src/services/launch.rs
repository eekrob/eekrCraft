mod loader;
mod metadata;
pub(super) mod transfer;

use crate::models::{ComponentStage, ComponentStatus, Loader, LocalProfile, Settings};
pub use metadata::MinecraftVersions;
use metadata::{AssetIndex, Platform, Version, argument_texts};
use serde::Serialize;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::Mutex;
use std::time::Instant;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::sync::watch;
use tokio::task::JoinSet;
use transfer::{CANCELLED, Hash, Signal, SignalReceiver, Transfer};

#[derive(Serialize)]
pub struct VersionCatalog {
    #[serde(flatten)]
    manifest: MinecraftVersions,
    cached: bool,
}

pub const STATUS: ComponentStatus = ComponentStatus {
    name: "eekrLaunch",
    stage: ComponentStage::Available,
};

#[derive(Clone, Copy, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum LaunchStage {
    CheckingAccount,
    CheckingProfile,
    CheckingJava,
    CheckingFiles,
    DownloadingLibraries,
    DownloadingAssets,
    InstallingLoader,
    Preparing,
    Starting,
    Running,
    Ready,
    Exited,
    Canceled,
    Failed,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LaunchProgress {
    pub profile_id: String,
    pub stage: LaunchStage,
    pub completed: u32,
    pub total: u32,
    pub message: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GameExit {
    pub profile_id: String,
    pub code: Option<i32>,
    pub seconds: u64,
    pub stopped: bool,
    pub log_path: PathBuf,
}

pub struct LaunchAccount {
    pub name: String,
    pub uuid: String,
    pub access_token: String,
    pub xuid: Option<String>,
    pub client_id: Option<String>,
}

struct RunningOperation {
    id: String,
    signal: watch::Sender<Signal>,
    has_game: bool,
}

#[derive(Default)]
pub struct Launcher {
    active: Mutex<Option<RunningOperation>>,
}

struct Operation<'a> {
    active: &'a Mutex<Option<RunningOperation>>,
    signal: SignalReceiver,
}

impl Drop for Operation<'_> {
    fn drop(&mut self) {
        if let Ok(mut active) = self.active.lock() {
            *active = None;
        }
    }
}

struct Progress<'a, F> {
    id: &'a str,
    emit: &'a F,
}

impl<F: Fn(LaunchProgress)> Progress<'_, F> {
    fn stage(&self, stage: LaunchStage, message: impl Into<String>) {
        self.update(stage, 0, 0, message);
    }

    fn update(
        &self,
        stage: LaunchStage,
        completed: usize,
        total: usize,
        message: impl Into<String>,
    ) {
        (self.emit)(LaunchProgress {
            profile_id: self.id.to_owned(),
            stage,
            completed: completed as u32,
            total: total as u32,
            message: message.into(),
        });
    }

    fn error<T>(&self, result: &Result<T, String>) {
        if let Err(error) = result {
            let stage = if error == CANCELLED {
                LaunchStage::Canceled
            } else {
                LaunchStage::Failed
            };
            self.stage(stage, error);
        }
    }
}

impl Launcher {
    pub fn new() -> Self {
        Self::default()
    }

    pub async fn versions(&self, directory: &Path) -> Result<VersionCatalog, String> {
        let shared = directory.join("shared");
        let cache = shared.join("version_manifest.json");
        let online = Transfer::new()?.metadata(metadata::VERSION_MANIFEST).await;
        match online {
            Ok(manifest) => {
                if transfer::ensure_directory(&shared).await.is_ok()
                    && let Ok(raw) = serde_json::to_vec(&manifest)
                {
                    let _ = tokio::task::spawn_blocking(move || write_atomic(&cache, &raw)).await;
                }
                Ok(VersionCatalog {
                    manifest,
                    cached: false,
                })
            }
            Err(error) => {
                let manifest = read_json(&cache).await.map_err(|_| error)?;
                Ok(VersionCatalog {
                    manifest,
                    cached: true,
                })
            }
        }
    }

    pub async fn loader_versions(
        &self,
        loader: Loader,
        minecraft: &str,
    ) -> Result<Vec<String>, String> {
        loader::versions(&Transfer::new()?, loader, minecraft).await
    }

    pub async fn maintain<T>(
        &self,
        action: impl Future<Output = Result<T, String>>,
    ) -> Result<T, String> {
        let _active = self.begin("launcher-maintenance")?;
        action.await
    }

    pub async fn install(
        &self,
        settings: Settings,
        profile: LocalProfile,
        notify: impl Fn(LaunchProgress) + Send + Sync,
    ) -> Result<(), String> {
        let operation = self.begin(&profile.id)?;
        let progress = Progress {
            id: &profile.id,
            emit: &notify,
        };
        let result = prepare(&settings, &profile, &progress, &operation.signal, &|_| {})
            .await
            .map(|_| ());
        progress.error(&result);
        if result.is_ok() {
            progress.stage(LaunchStage::Ready, "Файлы профиля установлены и проверены.");
        }
        result
    }

    pub async fn run(
        &self,
        settings: Settings,
        profile: LocalProfile,
        session: LaunchAccount,
        notify: impl Fn(LaunchProgress) + Send + Sync,
        log: impl Fn(String) + Send + Sync,
    ) -> Result<GameExit, String> {
        let operation = self.begin(&profile.id)?;
        let progress = Progress {
            id: &profile.id,
            emit: &notify,
        };
        let result = async {
            progress.stage(LaunchStage::CheckingAccount, "Проверка игровой сессии.");
            if session.access_token.is_empty()
                || session.name.is_empty()
                || uuid::Uuid::parse_str(&session.uuid).is_err()
            {
                return Err(
                    "Для запуска Minecraft требуется подтверждённый аккаунт Microsoft.".into(),
                );
            }
            let preparation =
                prepare(&settings, &profile, &progress, &operation.signal, &log).await?;
            run_process(
                &settings,
                &profile,
                &session,
                preparation,
                &operation,
                &progress,
                &log,
            )
            .await
        }
        .await;
        progress.error(&result);
        if let Ok(exit) = &result {
            progress.stage(
                LaunchStage::Exited,
                match exit.code {
                    _ if exit.stopped => "Minecraft остановлен.".to_owned(),
                    Some(0) => "Minecraft завершил работу.".to_owned(),
                    Some(code) => format!("Minecraft завершился с кодом {code}."),
                    None => "Minecraft завершился без кода выхода.".to_owned(),
                },
            );
        }
        result
    }

    pub fn cancel(&self, id: &str) -> Result<(), String> {
        self.send(id, Signal::Cancel)
    }

    pub fn stop(&self, id: &str) -> Result<(), String> {
        self.send(id, Signal::Stop)
    }

    fn send(&self, id: &str, action: Signal) -> Result<(), String> {
        let active = self.active.lock().map_err(|error| error.to_string())?;
        let active = active
            .as_ref()
            .filter(|current| current.id == id)
            .ok_or_else(|| "У этого профиля нет активного запуска.".to_owned())?;
        if active.has_game != (action == Signal::Stop) {
            return Err(if active.has_game {
                "Minecraft уже запущен. Для выхода остановите игровой процесс."
            } else {
                "Minecraft пока не запущен. Подготовку можно отменить."
            }
            .into());
        }
        active
            .signal
            .send(action)
            .map_err(|_| "Операция уже завершилась.".to_owned())
    }

    fn begin(&self, id: &str) -> Result<Operation<'_>, String> {
        let mut active = self.active.lock().map_err(|error| error.to_string())?;
        if active.is_some() {
            return Err("Дождитесь завершения текущего запуска или установки Minecraft.".into());
        }
        let (sender, signal) = watch::channel(Signal::Continue);
        *active = Some(RunningOperation {
            id: id.into(),
            signal: sender,
            has_game: false,
        });
        Ok(Operation {
            active: &self.active,
            signal,
        })
    }
}

struct PreparedGame {
    java: String,
    directory: PathBuf,
    shared: PathBuf,
    assets: PathBuf,
    legacy_assets: Option<PathBuf>,
    asset_index: String,
    classpath: Vec<PathBuf>,
    natives: tempfile::TempDir,
    game: Version,
    loader: Option<Version>,
    platform: Platform,
    log_config: Option<String>,
}

async fn prepare<F: Fn(LaunchProgress) + Sync>(
    settings: &Settings,
    profile: &LocalProfile,
    progress: &Progress<'_, F>,
    signal: &SignalReceiver,
    log: &(impl Fn(String) + Sync),
) -> Result<PreparedGame, String> {
    use metadata::VERSION_MANIFEST;

    progress.stage(LaunchStage::CheckingProfile, "Проверка игрового профиля.");
    uuid::Uuid::parse_str(&profile.id)
        .map_err(|_| "Некорректный ID игрового профиля.".to_owned())?;
    let requested = &profile.profile.minecraft;
    if !metadata::safe_id(requested) {
        return Err("Выбрана неверная версия Minecraft.".into());
    }
    if profile.profile.loader == Loader::OptiFine {
        return Err("Для OptiFine пока нет поддерживаемой автоматической установки.".into());
    }
    let shared = settings.paths.minecraft.join("shared");
    let directory = profile.game_directory(&settings.paths);
    transfer::ensure_directory(&shared).await?;
    transfer::ensure_directory(&directory).await?;
    for subdir in [
        "mods",
        "config",
        "saves",
        "shaderpacks",
        "resourcepacks",
        "logs",
        "crash-reports",
    ] {
        transfer::ensure_directory(&directory.join(subdir)).await?;
    }
    let transfer = Transfer::new()?;
    let manifest_cache = shared.join("version_manifest.json");
    let cached = read_json::<MinecraftVersions>(&manifest_cache).await.ok();
    let versions: MinecraftVersions = match cached {
        Some(versions) if versions.versions.iter().any(|entry| entry.id == *requested) => versions,
        _ => {
            let versions = transfer.json(VERSION_MANIFEST, signal).await?;
            let cache = manifest_cache.clone();
            let raw = serde_json::to_vec(&versions).map_err(|error| error.to_string())?;
            tokio::task::spawn_blocking(move || write_atomic(&cache, &raw))
                .await
                .map_err(|error| error.to_string())??;
            versions
        }
    };
    let manifest_entry = versions
        .versions
        .iter()
        .find(|version| version.id == *requested)
        .ok_or_else(|| format!("В официальном списке отсутствует Minecraft {requested}."))?;
    if !reqwest::Url::parse(&manifest_entry.url).is_ok_and(|url| {
        url.scheme() == "https" && url.host_str() == Some("piston-meta.mojang.com")
    }) {
        return Err(
            "Адрес игровых метаданных не относится к официальному источнику Mojang.".into(),
        );
    }
    let versions_root = shared.join("versions");
    let vanilla = versions_root.join(requested);
    let metadata_path = vanilla.join(format!("{requested}.json"));
    transfer
        .file(
            &manifest_entry.url,
            &metadata_path,
            Hash::sha1(&manifest_entry.sha1)?,
            None,
            signal,
        )
        .await?;
    let game: Version = read_json(&metadata_path).await?;
    if game.id != *requested || game.main_class.is_empty() {
        return Err("Метаданные Minecraft не соответствуют выбранной версии.".into());
    }
    let major = game
        .java_version
        .as_ref()
        .map_or(8, |version| version.major_version);
    progress.stage(LaunchStage::CheckingJava, format!("Проверка Java {major}."));
    let mut java_signal = signal.clone();
    let java = tokio::select! {
        _ = transfer::interrupted(&mut java_signal) => return Err(CANCELLED.into()),
        java = super::runtime::choose_for_game(settings, profile.profile.java_path.as_deref(), major) => java?,
    };
    progress.stage(LaunchStage::CheckingFiles, "Проверка игрового клиента.");
    let client = vanilla.join(format!("{requested}.jar"));
    game.downloads
        .get("client")
        .ok_or_else(|| "Для этой версии не опубликован клиент Minecraft.".to_owned())?
        .install(&transfer, &client, signal)
        .await?;

    let platform = Platform::current(
        java.architecture.as_deref(),
        profile.profile.width.is_some() || profile.profile.height.is_some(),
    );
    let natives = tempfile::Builder::new()
        .prefix("native-")
        .tempdir_in(&directory)
        .map_err(transfer::file_error)?;
    let libraries = shared.join("libraries");
    let loader_version = match profile.profile.loader {
        Loader::Vanilla => None,
        Loader::Fabric | Loader::Quilt => {
            progress.stage(
                LaunchStage::InstallingLoader,
                "Получение профиля загрузчика.",
            );
            Some(loader::light_profile(&transfer, &profile.profile, &shared, signal).await?)
        }
        Loader::Forge | Loader::NeoForge => {
            progress.stage(
                LaunchStage::InstallingLoader,
                "Запуск официального установщика загрузчика.",
            );
            Some(
                loader::heavy_profile(
                    &transfer,
                    &profile.profile,
                    &shared,
                    &java.path,
                    signal,
                    log,
                )
                .await?,
            )
        }
        Loader::OptiFine => unreachable!(),
    };
    let mut identities = HashSet::new();
    let selected_libraries: Vec<_> = loader_version
        .iter()
        .flat_map(|loader| &loader.libraries)
        .chain(&game.libraries)
        .filter(|library| metadata::allowed(&library.rules, &platform))
        .filter(|library| identities.insert(library.identity()))
        .collect();
    let mut classpath = Vec::new();
    let total = selected_libraries.len();
    progress.update(
        LaunchStage::DownloadingLibraries,
        0,
        total,
        "Проверка и загрузка библиотек.",
    );
    for (index, library) in selected_libraries.into_iter().enumerate() {
        transfer::check(signal)?;
        if let Some(artifact) = library.artifact()? {
            let destination = metadata::destination(&libraries, &artifact)?;
            if artifact.url.is_empty() {
                if !artifact.verify_generated(&destination, signal).await? {
                    return Err(format!(
                        "Установщик загрузчика не смог подготовить {}.",
                        library.name
                    ));
                }
            } else {
                artifact.install(&transfer, &destination, signal).await?;
            }
            classpath.push(destination);
        }
        if let Some(native) = library.native(&platform)? {
            let destination = metadata::destination(&libraries, &native)?;
            native.install(&transfer, &destination, signal).await?;
            let exclusion = library
                .extract
                .as_ref()
                .map_or_else(Vec::new, |rule| rule.exclude.clone());
            let output = natives.path().to_owned();
            tokio::task::spawn_blocking(move || unpack_natives(&destination, &output, &exclusion))
                .await
                .map_err(|error| error.to_string())??;
        }
        progress.update(
            LaunchStage::DownloadingLibraries,
            index + 1,
            total,
            "Проверка и загрузка библиотек.",
        );
    }
    classpath.push(client);
    let assets = shared.join("assets");
    let index = game
        .asset_index
        .as_ref()
        .ok_or_else(|| "Версия не содержит индекса ресурсов.".to_owned())?;
    if !metadata::safe_id(&index.id) {
        return Err("Метаданные содержат неверный ID ресурсов.".into());
    }
    let index_path = assets.join("indexes").join(format!("{}.json", index.id));
    index.source.install(&transfer, &index_path, signal).await?;
    let asset_index: AssetIndex = read_json(&index_path).await?;
    let legacy_assets = asset_index
        .r#virtual
        .then(|| assets.join("virtual").join(&index.id));
    let resources = asset_index
        .map_to_resources
        .then(|| directory.join("resources"));
    download_assets(
        &transfer,
        &assets,
        asset_index,
        &legacy_assets,
        &resources,
        progress,
        signal,
    )
    .await?;

    let log_config = if let Some(log) = game
        .logging
        .as_ref()
        .and_then(|logging| logging.client.as_ref())
    {
        if !metadata::safe_id(&log.file.id) {
            return Err("Недопустимый ID настройки игрового журнала.".into());
        }
        let file = assets.join("log_configs").join(&log.file.id);
        log.file.source.install(&transfer, &file, signal).await?;
        Some(log.argument.replace("${path}", &file.to_string_lossy()))
    } else {
        None
    };
    transfer::check(signal)?;
    progress.stage(LaunchStage::Preparing, "Игровое окружение подготовлено.");
    Ok(PreparedGame {
        java: java.path,
        directory,
        shared,
        assets,
        legacy_assets,
        asset_index: index.id.clone(),
        classpath,
        natives,
        game,
        loader: loader_version,
        platform,
        log_config,
    })
}

async fn download_assets<F: Fn(LaunchProgress) + Sync>(
    transfer: &Transfer,
    path: &Path,
    index: AssetIndex,
    legacy: &Option<PathBuf>,
    resources: &Option<PathBuf>,
    progress: &Progress<'_, F>,
    signal: &SignalReceiver,
) -> Result<(), String> {
    let total = index.objects.len();
    progress.update(
        LaunchStage::DownloadingAssets,
        0,
        total,
        "Проверка и загрузка ресурсов.",
    );
    transfer::ensure_directory(&path.join("objects")).await?;
    let mut paths = Vec::with_capacity(total);
    let mut tasks = JoinSet::new();
    let mut completed = 0;
    let mut hashes = HashSet::new();
    for (name, asset) in index.objects {
        transfer::check(signal)?;
        let hash = Hash::sha1(&asset.hash)?;
        let prefix = &asset.hash[..2];
        let target = path.join("objects").join(prefix).join(&asset.hash);
        if legacy.is_some() || resources.is_some() {
            paths.push((
                transfer::relative_path(&name)?,
                target.clone(),
                asset.hash.clone(),
                asset.size,
            ));
        }
        if !hashes.insert(asset.hash.clone()) {
            completed += 1;
            continue;
        }
        let transfer = transfer.clone();
        let signal = signal.clone();
        tasks.spawn(async move {
            let prefix = &asset.hash[..2];
            let url = format!(
                "https://resources.download.minecraft.net/{prefix}/{}",
                asset.hash
            );
            transfer
                .file(&url, &target, hash, Some(asset.size), &signal)
                .await
        });
        if tasks.len() >= 12 {
            asset_completed(&mut tasks, &mut completed, total, progress).await?;
        }
    }
    while !tasks.is_empty() {
        asset_completed(&mut tasks, &mut completed, total, progress).await?;
    }
    for root in [legacy, resources].into_iter().flatten() {
        for (relative, source, hash, size) in &paths {
            transfer::check(signal)?;
            let destination = root.join(relative);
            transfer::materialize_asset(source, &destination, &Hash::sha1(hash)?, *size, signal)
                .await?;
        }
    }
    Ok(())
}

async fn asset_completed<F: Fn(LaunchProgress)>(
    tasks: &mut JoinSet<Result<(), String>>,
    completed: &mut usize,
    total: usize,
    progress: &Progress<'_, F>,
) -> Result<(), String> {
    if let Some(result) = tasks.join_next().await {
        result.map_err(|error| error.to_string())??;
        *completed += 1;
        if (*completed).is_multiple_of(10) || *completed == total {
            progress.update(
                LaunchStage::DownloadingAssets,
                *completed,
                total,
                "Проверка и загрузка ресурсов.",
            );
        }
    }
    Ok(())
}

fn unpack_natives(archive: &Path, destination: &Path, exclude: &[String]) -> Result<(), String> {
    let file = std::fs::File::open(archive).map_err(transfer::file_error)?;
    let mut archive = zip::ZipArchive::new(file).map_err(|error| error.to_string())?;
    for index in 0..archive.len() {
        let mut entry = archive.by_index(index).map_err(|error| error.to_string())?;
        if entry.is_dir()
            || entry.name().starts_with("META-INF/")
            || exclude
                .iter()
                .any(|prefix| entry.name().starts_with(prefix))
        {
            continue;
        }
        let relative = transfer::relative_path(entry.name())?;
        let file = destination.join(relative);
        std::fs::create_dir_all(file.parent().unwrap()).map_err(transfer::file_error)?;
        let mut output = std::fs::File::create(file).map_err(transfer::file_error)?;
        std::io::copy(&mut entry, &mut output).map_err(transfer::file_error)?;
    }
    Ok(())
}

async fn read_json<T: serde::de::DeserializeOwned>(path: &Path) -> Result<T, String> {
    let bytes = tokio::fs::read(path).await.map_err(transfer::file_error)?;
    serde_json::from_slice(&bytes)
        .map_err(|error| format!("Повреждены метаданные Minecraft: {error}"))
}

fn write_atomic(path: &Path, bytes: &[u8]) -> Result<(), String> {
    use std::io::Write;
    let parent = path
        .parent()
        .ok_or_else(|| "Папка метаданных недоступна.".to_owned())?;
    let mut cache = tempfile::NamedTempFile::new_in(parent).map_err(transfer::file_error)?;
    cache.write_all(bytes).map_err(transfer::file_error)?;
    cache
        .persist(path)
        .map_err(|error| transfer::file_error(error.error))?;
    Ok(())
}

async fn run_process<F: Fn(LaunchProgress)>(
    settings: &Settings,
    profile: &LocalProfile,
    session: &LaunchAccount,
    game: PreparedGame,
    operation: &Operation<'_>,
    progress: &Progress<'_, F>,
    log: &impl Fn(String),
) -> Result<GameExit, String> {
    use std::time::SystemTime;
    let arguments = build_arguments(settings, profile, session, &game)?;
    let name = game
        .loader
        .as_ref()
        .unwrap_or(&game.game)
        .main_class
        .as_str();
    let timestamp = SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();
    let log_path = game.directory.join("logs").join(format!(
        "eekrcraft-{timestamp}-{}.log",
        uuid::Uuid::new_v4().simple()
    ));
    let mut file = tokio::fs::File::create_new(&log_path)
        .await
        .map_err(transfer::file_error)?;
    let mut command = tokio::process::Command::new(&game.java);
    command
        .args(arguments.jvm)
        .arg(name)
        .args(arguments.game)
        .current_dir(&game.directory)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);
    for key in ["JAVA_TOOL_OPTIONS", "JDK_JAVA_OPTIONS", "_JAVA_OPTIONS"] {
        command.env_remove(key);
    }
    #[cfg(windows)]
    command.creation_flags(0x0800_0000);
    progress.stage(LaunchStage::Starting, "Запуск Minecraft.");
    let mut child = {
        let mut active = operation.active.lock().map_err(|error| error.to_string())?;
        transfer::check(&operation.signal)?;
        let child = command
            .spawn()
            .map_err(|error| format!("Не удалось запустить Minecraft: {error}"))?;
        if let Some(active) = active.as_mut() {
            active.has_game = true;
        }
        child
    };
    progress.stage(LaunchStage::Running, "Minecraft запущен.");
    let start = Instant::now();
    let mut stdout = BufReader::new(child.stdout.take().unwrap()).lines();
    let mut stderr = BufReader::new(child.stderr.take().unwrap()).lines();
    let mut exit = None;
    let mut out_open = true;
    let mut err_open = true;
    let mut stopped = false;
    let mut signal = operation.signal.clone();
    while exit.is_none() || out_open || err_open {
        tokio::select! {
            _ = transfer::interrupted(&mut signal), if !stopped && exit.is_none() => {
                stopped = true;
                let _ = child.start_kill();
            }
            status = child.wait(), if exit.is_none() => {
                exit = Some(status.map_err(|error| format!("Не удалось дождаться Minecraft: {error}"))?);
            }
            line = stdout.next_line(), if out_open => {
                out_open = write_log_line(line, session, &mut file, log).await?;
            }
            line = stderr.next_line(), if err_open => {
                err_open = write_log_line(line, session, &mut file, log).await?;
            }
        }
    }
    file.flush().await.map_err(transfer::file_error)?;
    Ok(GameExit {
        profile_id: profile.id.clone(),
        code: exit.and_then(|status| status.code()),
        seconds: start.elapsed().as_secs(),
        stopped,
        log_path,
    })
}

async fn write_log_line(
    line: Result<Option<String>, std::io::Error>,
    session: &LaunchAccount,
    file: &mut tokio::fs::File,
    log: &impl Fn(String),
) -> Result<bool, String> {
    let line = match line {
        Ok(Some(line)) => line,
        Ok(None) => return Ok(false),
        Err(error) if error.kind() == std::io::ErrorKind::InvalidData => return Ok(true),
        Err(error) => return Err(transfer::file_error(error)),
    };
    let sanitized = line.replace(&session.access_token, "[скрыто]");
    file.write_all(sanitized.as_bytes())
        .await
        .map_err(transfer::file_error)?;
    file.write_all(b"\n").await.map_err(transfer::file_error)?;
    log(sanitized);
    Ok(true)
}

struct GameArguments {
    jvm: Vec<String>,
    game: Vec<String>,
}

fn build_arguments(
    settings: &Settings,
    profile: &LocalProfile,
    session: &LaunchAccount,
    game: &PreparedGame,
) -> Result<GameArguments, String> {
    let launcher = game.loader.as_ref().unwrap_or(&game.game);
    let classpath = std::env::join_paths(&game.classpath)
        .map_err(|error| error.to_string())?
        .to_string_lossy()
        .into_owned();
    let classpath_separator = if cfg!(windows) { ";" } else { ":" };
    let width = profile.profile.width.unwrap_or(854).to_string();
    let height = profile.profile.height.unwrap_or(480).to_string();
    let uuid = uuid::Uuid::parse_str(&session.uuid)
        .map_err(|error| error.to_string())?
        .simple()
        .to_string();
    let legacy_session = format!("token:{}:{uuid}", session.access_token);
    let directory = game.directory.to_string_lossy();
    let assets = game.assets.to_string_lossy();
    let legacy_assets = game
        .legacy_assets
        .as_deref()
        .unwrap_or(&game.assets)
        .to_string_lossy();
    let natives = game.natives.path().to_string_lossy();
    let libraries = game.shared.join("libraries");
    let libraries = libraries.to_string_lossy();
    let replacements = HashMap::from([
        ("auth_player_name", session.name.as_str()),
        ("version_name", launcher.id.as_str()),
        ("game_directory", directory.as_ref()),
        ("assets_root", assets.as_ref()),
        ("game_assets", legacy_assets.as_ref()),
        ("assets_index_name", game.asset_index.as_str()),
        ("auth_uuid", uuid.as_str()),
        ("auth_access_token", session.access_token.as_str()),
        ("auth_session", legacy_session.as_str()),
        ("auth_client_token", ""),
        ("clientid", session.client_id.as_deref().unwrap_or_default()),
        ("auth_xuid", session.xuid.as_deref().unwrap_or_default()),
        ("user_type", "msa"),
        ("user_properties", "{}"),
        ("user_property_map", "{}"),
        ("version_type", game.game.kind.as_str()),
        ("natives_directory", natives.as_ref()),
        ("launcher_name", "eekrCraft"),
        ("launcher_version", env!("CARGO_PKG_VERSION")),
        ("classpath", classpath.as_str()),
        ("classpath_separator", classpath_separator),
        ("library_directory", libraries.as_ref()),
        ("resolution_width", width.as_str()),
        ("resolution_height", height.as_str()),
    ]);
    let mut jvm = game.game.arguments.as_ref().map_or_else(
        || {
            let mut jvm = Vec::new();
            if game.platform.name == "osx" {
                jvm.push("-XstartOnFirstThread".into());
            }
            jvm.extend([
                "-Djava.library.path=${natives_directory}".into(),
                "-cp".into(),
                "${classpath}".into(),
            ]);
            jvm
        },
        |args| argument_texts(&args.jvm, &game.platform),
    );
    if let Some(defaults) = game.game.arguments.as_ref() {
        jvm.extend(
            argument_texts(&defaults.default_user_jvm, &game.platform)
                .into_iter()
                .filter(|argument| !argument.starts_with("-Xmx") && !argument.starts_with("-Xms")),
        );
    }
    if let Some(arguments) = game
        .loader
        .as_ref()
        .and_then(|loader| loader.arguments.as_ref())
    {
        jvm.extend(argument_texts(&arguments.jvm, &game.platform));
    }
    if let Some(config) = &game.log_config {
        jvm.push(config.clone());
    }
    let user_jvm = profile.profile.jvm.as_deref().unwrap_or(&settings.jvm);
    let custom = shell_words::split(user_jvm)
        .map_err(|error| format!("Некорректные JVM-аргументы: {error}"))?;
    if !custom.iter().any(|argument| argument.starts_with("-Xmx")) {
        let memory = profile.profile.memory.unwrap_or(settings.memory).max(1);
        jvm.push(format!("-Xmx{memory}G"));
    }
    jvm.extend(custom);
    let mut args = if let Some(legacy) = game
        .loader
        .as_ref()
        .and_then(|loader| loader.minecraft_arguments.as_ref())
    {
        shell_words::split(legacy).map_err(|error| error.to_string())?
    } else if let Some(legacy) = &game.game.minecraft_arguments {
        shell_words::split(legacy).map_err(|error| error.to_string())?
    } else {
        game.game
            .arguments
            .as_ref()
            .map_or_else(Vec::new, |args| argument_texts(&args.game, &game.platform))
    };
    if let Some(arguments) = game
        .loader
        .as_ref()
        .and_then(|loader| loader.arguments.as_ref())
    {
        args.extend(argument_texts(&arguments.game, &game.platform));
    }
    if profile.profile.fullscreen {
        args.push("--fullscreen".into());
    }
    let jvm = jvm
        .into_iter()
        .map(|argument| interpolate(&argument, &replacements))
        .collect::<Result<_, _>>()?;
    let game = args
        .into_iter()
        .map(|argument| interpolate(&argument, &replacements))
        .collect::<Result<_, _>>()?;
    Ok(GameArguments { jvm, game })
}

fn interpolate(input: &str, values: &HashMap<&str, &str>) -> Result<String, String> {
    let mut output = String::new();
    let mut remaining = input;
    while let Some((before, template)) = remaining.split_once("${") {
        output.push_str(before);
        let (variable, after) = template
            .split_once('}')
            .ok_or_else(|| "Повреждён шаблон аргумента Minecraft.".to_owned())?;
        output.push_str(
            values
                .get(variable)
                .ok_or_else(|| format!("Неизвестный параметр Minecraft: {variable}."))?,
        );
        remaining = after;
    }
    output.push_str(remaining);
    Ok(output)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::{GamePaths, Profile};

    #[test]
    fn game_arguments_keep_values_with_spaces_as_one_argument() {
        let parameters = HashMap::from([
            ("game_directory", r"C:\eekr Craft\instances"),
            ("version", "1.21.1"),
        ]);
        assert_eq!(
            interpolate(r"-Dclient=${game_directory}/${version}", &parameters).unwrap(),
            r"-Dclient=C:\eekr Craft\instances/1.21.1",
        );
        assert!(interpolate("${missing}", &parameters).is_err());
    }

    #[test]
    fn cancellation_and_stop_are_distinct_phases() {
        let launcher = Launcher::new();
        let active = launcher.begin("local").unwrap();
        assert!(launcher.stop("local").is_err());
        assert!(launcher.cancel("different-profile").is_err());
        assert!(launcher.begin("different-profile").is_err());
        launcher.cancel("local").unwrap();
        assert_eq!(transfer::check(&active.signal), Err(CANCELLED.into()));
        drop(active);
        assert!(launcher.begin("different-profile").is_ok());
    }

    #[tokio::test]
    #[ignore = "загрузка Java и официальных игровых файлов"]
    async fn installs_and_repairs_official_minecraft() {
        let dir = tempfile::tempdir().unwrap();
        let settings = Settings::recommended(GamePaths::under(dir.path().join("game")));
        let minecraft =
            std::env::var("EEKRCRAFT_TEST_MINECRAFT").unwrap_or_else(|_| "b1.7.3".into());
        let loader = match std::env::var("EEKRCRAFT_TEST_LOADER").as_deref() {
            Ok("Fabric") => Loader::Fabric,
            Ok("Quilt") => Loader::Quilt,
            Ok("Forge") => Loader::Forge,
            Ok("NeoForge") => Loader::NeoForge,
            _ => Loader::Vanilla,
        };
        let loader_version =
            std::env::var("EEKRCRAFT_TEST_LOADER_VERSION").unwrap_or_else(|_| "recommended".into());
        let profile = LocalProfile {
            id: uuid::Uuid::new_v4().simple().to_string(),
            profile: Profile {
                minecraft: minecraft.clone(),
                loader,
                loader_version: if loader == Loader::Vanilla {
                    String::new()
                } else {
                    loader_version
                },
                ..Profile::default()
            },
            created_at: 0,
            last_played_at: None,
            play_seconds: 0,
            archived: false,
        };
        let notify = |progress: LaunchProgress| {
            if progress.completed == 0 || progress.completed == progress.total {
                eprintln!("{}", progress.message);
            }
        };
        let launcher = Launcher::new();
        launcher
            .install(settings.clone(), profile.clone(), notify)
            .await
            .unwrap();
        let client = settings
            .paths
            .minecraft
            .join("shared")
            .join("versions")
            .join(&minecraft)
            .join(format!("{minecraft}.jar"));
        let original = tokio::fs::read(&client).await.unwrap();
        assert!(original.starts_with(b"PK"));
        assert!(
            profile
                .game_directory(&settings.paths)
                .join("saves")
                .is_dir()
        );
        tokio::fs::write(&client, b"broken client").await.unwrap();
        launcher.install(settings, profile, notify).await.unwrap();
        assert_eq!(tokio::fs::read(&client).await.unwrap(), original);
    }
}
