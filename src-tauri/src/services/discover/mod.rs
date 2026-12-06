mod client;
mod db;
mod install;
mod model;
mod pack;

use std::collections::HashMap;
use std::future::Future;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard};

use reqwest::Client;
use rusqlite::Connection;
use tauri::{AppHandle, Emitter, Manager, State, WebviewWindow, ipc, ipc::Channel};
use tauri_plugin_opener::OpenerExt;
use tokio::sync::{Mutex as AsyncMutex, Semaphore, watch};

use crate::models::{AppState, ComponentStage, ComponentStatus, LocalProfile};
use crate::services::{core::Core, storage, worlds};

use install::{CANCELLATION_ERROR, GameContext, Job, Prepared};
use model::*;

pub const STATUS: ComponentStatus = ComponentStatus {
    name: "eekrDiscover",
    stage: ComponentStage::Available,
};
const TRANSFERS_CHANGED: &str = "modrinth-transfers-changed";

pub struct Discover {
    client: Client,
    database: Mutex<Connection>,
    slots: Semaphore,
    plans: Mutex<HashMap<String, Prepared>>,
    jobs: Mutex<HashMap<String, ActiveTransfer>>,
    installation: AsyncMutex<()>,
}

impl Discover {
    pub fn new(path: PathBuf) -> Result<Self, String> {
        std::fs::create_dir_all(&path).map_err(client::io_error)?;
        Ok(Self {
            client: client::http()?,
            database: Mutex::new(db::open(&path.join("modrinth.sqlite3"))?),
            slots: Semaphore::new(4),
            plans: Mutex::default(),
            jobs: Mutex::default(),
            installation: AsyncMutex::default(),
        })
    }

    fn db(&self) -> Result<MutexGuard<'_, Connection>, String> {
        self.database.lock().map_err(|error| error.to_string())
    }

    fn begin_job(
        &self,
        app: AppHandle,
        id: String,
        label: String,
        channel: Channel<TransferProgress>,
    ) -> Result<(Job, JobGuard<'_>), String> {
        uuid::Uuid::parse_str(&id).map_err(|_| "Некорректный идентификатор загрузки.")?;
        let mut jobs = self.jobs.lock().map_err(|error| error.to_string())?;
        if jobs.contains_key(&id) || jobs.len() >= 16 {
            return Err("Есть незавершённая установка Modrinth.".into());
        }
        let record = TransferRecord {
            id: id.clone(),
            label,
            status: TransferStatus::Running,
            progress: None,
            error: None,
        };
        db::put_transfer(&*self.db()?, &record)?;
        let progress = Arc::new(JobProgress {
            app,
            record: Mutex::new(record),
        });
        let (mut job, cancel) = Job::new(channel);
        job.track(progress.clone());
        jobs.insert(
            id.clone(),
            ActiveTransfer {
                cancel,
                progress: progress.clone(),
            },
        );
        drop(jobs);
        progress.notify();
        Ok((
            job,
            JobGuard {
                id,
                discover: self,
                finished: false,
            },
        ))
    }

    fn finish_job(&self, id: &str, status: TransferStatus, error: Option<String>) {
        let Ok(mut jobs) = self.jobs.lock() else {
            return;
        };
        let Some(active) = jobs.remove(id) else {
            return;
        };
        if let Ok(mut record) = active.progress.record.lock() {
            record.status = status;
            record.error = error;
            if let Ok(db) = self.db() {
                let _ = db::put_transfer(&db, &record);
            }
        }
        drop(jobs);
        active.progress.notify();
    }
}

struct ActiveTransfer {
    cancel: watch::Sender<bool>,
    progress: Arc<JobProgress>,
}

struct JobProgress {
    app: AppHandle,
    record: Mutex<TransferRecord>,
}

impl JobProgress {
    fn notify(&self) {
        let _ = self.app.emit(TRANSFERS_CHANGED, ());
    }

    fn update(&self, apply: impl FnOnce(&mut TransferRecord)) {
        if let Ok(mut record) = self.record.lock() {
            apply(&mut record);
        }
        self.notify();
    }

    pub fn file(&self, progress: TransferProgress) {
        self.update(|record| record.progress = Some(progress));
    }

    pub fn label(&self, label: String) {
        self.update(|record| record.label = label);
    }
}

struct JobGuard<'a> {
    id: String,
    discover: &'a Discover,
    finished: bool,
}

impl JobGuard<'_> {
    async fn run<T>(mut self, work: impl Future<Output = Result<T, String>>) -> Result<T, String> {
        let result = work.await;
        let (status, error) = match &result {
            Ok(_) => (TransferStatus::Succeeded, None),
            Err(error) if error == CANCELLATION_ERROR => (TransferStatus::Cancelled, None),
            Err(error) => (TransferStatus::Failed, Some(error.clone())),
        };
        self.discover.finish_job(&self.id, status, error);
        self.finished = true;
        result
    }
}

impl Drop for JobGuard<'_> {
    fn drop(&mut self) {
        if !self.finished {
            self.discover.finish_job(
                &self.id,
                TransferStatus::Failed,
                Some("Установка прервана.".into()),
            );
        }
    }
}

fn profile<'a>(state: &'a AppState, id: &str) -> Result<&'a LocalProfile, String> {
    state
        .profiles
        .iter()
        .find(|profile| profile.id == id)
        .ok_or_else(|| "Игровой профиль не найден.".into())
}

#[tauri::command]
pub async fn discover_search(
    discover: State<'_, Discover>,
    request: SearchRequest,
) -> Result<SearchPage, String> {
    discover.search(request).await
}

#[tauri::command]
pub async fn discover_project(
    discover: State<'_, Discover>,
    id: String,
    kind: Kind,
    minecraft: Option<String>,
    loader: Option<String>,
    record_view: bool,
) -> Result<ProjectPage, String> {
    let (project, members, versions) = tokio::join!(
        discover.project(&id),
        discover.members(&id),
        discover.versions(&id, minecraft.as_deref(), loader.as_deref()),
    );
    let project = project?;
    let versions = versions?.into_iter().take(200).collect();
    if record_view {
        db::project(
            &*discover.db()?,
            &RecentProject {
                id: project.id.clone(),
                title: project.title.clone(),
                kind,
            },
            None,
        )?;
    }
    Ok(ProjectPage {
        project,
        members: members.unwrap_or_default(),
        versions,
    })
}

#[tauri::command]
pub async fn discover_plan(
    app: AppHandle,
    profile_id: String,
    id: String,
    kind: Kind,
    version_id: Option<String>,
    world: Option<String>,
    include_optional: bool,
) -> Result<InstallPlan, String> {
    let core = app.state::<Core>();
    let discover = app.state::<Discover>();
    let state = core.state().await?;
    discover
        .prepare_plan(
            GameContext::from(profile(&state, &profile_id)?, &state.settings.paths),
            &id,
            kind,
            version_id.as_deref(),
            world.as_deref(),
            include_optional,
        )
        .await
}

#[tauri::command]
pub async fn discover_install(
    app: AppHandle,
    core: State<'_, Core>,
    discover: State<'_, Discover>,
    profile_id: String,
    plan: String,
    job_id: String,
    progress: Channel<TransferProgress>,
) -> Result<(), String> {
    let state = core.state().await?;
    let current = GameContext::from(profile(&state, &profile_id)?, &state.settings.paths);
    let title = discover
        .plans
        .lock()
        .map_err(|error| error.to_string())?
        .get(&plan)
        .and_then(Prepared::title)
        .map(str::to_owned);
    let label = match title {
        Some(title) => format!("{title} · {}", current.name),
        None => format!("Установка в профиль «{}»", current.name),
    };
    let (job, guard) = discover.begin_job(app, job_id, label, progress)?;
    guard
        .run(discover.install_prepared(&plan, current, &job))
        .await
}

#[tauri::command]
pub fn discover_cancel(discover: State<'_, Discover>, job_id: String) -> Result<(), String> {
    if let Some(active) = discover
        .jobs
        .lock()
        .map_err(|error| error.to_string())?
        .get(&job_id)
    {
        let _ = active.cancel.send(true);
    }
    Ok(())
}

#[tauri::command]
pub fn discover_transfers(discover: State<'_, Discover>) -> Result<Vec<TransferRecord>, String> {
    let jobs = discover.jobs.lock().map_err(|error| error.to_string())?;
    let mut records = db::transfers(&*discover.db()?)?;
    for (id, active) in jobs.iter() {
        let Ok(live) = active.progress.record.lock() else {
            continue;
        };
        if let Some(record) = records.iter_mut().find(|record| &record.id == id) {
            *record = live.clone();
        } else {
            records.insert(0, live.clone());
        }
    }
    Ok(records)
}

#[tauri::command]
pub async fn discover_library(
    core: State<'_, Core>,
    discover: State<'_, Discover>,
    profile_id: Option<String>,
) -> Result<Library, String> {
    let state = core.state().await?;
    let context = profile_id
        .as_deref()
        .map(|id| {
            profile(&state, id).map(|record| GameContext::from(record, &state.settings.paths))
        })
        .transpose()?;
    let db = discover.db()?;
    let mut library = Library {
        favorites: db::projects(&db, true)?,
        history: db::projects(&db, false)?,
        ..Library::default()
    };
    if let Some(context) = context {
        library.installed = db::installed(&db, &context.id)?
            .into_iter()
            .filter(|item| storage::is_inventory_file(&context.root.join(&item.path)))
            .collect();
        library.worlds = worlds::local(&context.root)?;
        library.update_exclusions = db::update_exclusions(&db, &context.id)?;
    }
    Ok(library)
}

#[tauri::command]
pub async fn discover_update_candidates(
    core: State<'_, Core>,
    discover: State<'_, Discover>,
    profile_id: String,
    kind: Kind,
) -> Result<Updates, String> {
    let state = core.state().await?;
    let context = GameContext::from(profile(&state, &profile_id)?, &state.settings.paths);
    let entries = db::installed(&*discover.db()?, &context.id)?;
    let entries = entries.into_iter().filter(|item| {
        item.kind == kind && storage::is_inventory_file(&context.root.join(&item.path))
    });
    let mut updates = Updates::default();
    for item in entries {
        let response = tokio::try_join!(
            discover.compatible_version(&context, &item.id, kind, None),
            discover.version(&item.version_id),
        );
        match response {
            Ok((latest, existing)) => {
                if latest.version_type == "release"
                    && latest.date_published > existing.date_published
                {
                    updates.entries.push(UpdateCandidate {
                        path: item.path,
                        version: latest,
                    });
                }
            }
            Err(_) => updates.failures += 1,
        }
    }
    Ok(updates)
}

#[tauri::command]
pub async fn discover_skip_update(
    core: State<'_, Core>,
    discover: State<'_, Discover>,
    profile_id: String,
    id: String,
    excluded: bool,
) -> Result<(), String> {
    let state = core.state().await?;
    profile(&state, &profile_id)?;
    client::validate_id(&id)?;
    db::skip_update(&*discover.db()?, &profile_id, &id, excluded)
}

#[tauri::command]
pub fn discover_favorite(
    discover: State<'_, Discover>,
    item: RecentProject,
    favorite: bool,
) -> Result<(), String> {
    client::validate_id(&item.id)?;
    if item.title.chars().count() > 200 || item.title.chars().any(char::is_control) {
        return Err("Некорректное название проекта.".into());
    }
    db::project(&*discover.db()?, &item, Some(favorite))
}

#[tauri::command]
pub async fn discover_image(
    discover: State<'_, Discover>,
    url: String,
) -> Result<ipc::Response, String> {
    Ok(ipc::Response::new(discover.image(&url).await?))
}

#[tauri::command]
pub fn discover_open_link(app: AppHandle, url: String) -> Result<(), String> {
    let url = client::parse_https(&url)?;
    app.opener()
        .open_url(url.as_str(), None::<&str>)
        .map_err(|error| error.to_string())
}

#[tauri::command]
pub async fn discover_import_pack(
    window: WebviewWindow,
    core: State<'_, Core>,
    discover: State<'_, Discover>,
    optional_files: bool,
    job_id: String,
    progress: Channel<TransferProgress>,
) -> Result<Option<String>, String> {
    let Some(path) = pack::pick(&window, false).await? else {
        return Ok(None);
    };
    let label = path.file_name().map_or_else(
        || "Импорт сборки".into(),
        |name| name.to_string_lossy().into_owned(),
    );
    let (job, guard) = discover.begin_job(window.app_handle().clone(), job_id, label, progress)?;
    guard
        .run(install_pack_into_profile(
            &window,
            &core,
            &discover,
            path,
            optional_files,
            &job,
        ))
        .await
        .map(Some)
}

#[tauri::command]
pub async fn discover_install_pack(
    window: WebviewWindow,
    id: String,
    version_id: String,
    optional_files: bool,
    job_id: String,
    progress: Channel<TransferProgress>,
) -> Result<String, String> {
    let core = window.state::<Core>();
    let discover = window.state::<Discover>();
    let (job, guard) = discover.begin_job(
        window.app_handle().clone(),
        job_id,
        "Сборка Modrinth".into(),
        progress,
    )?;
    guard
        .run(async {
            let project = job.wait(discover.project(&id)).await?;
            if project.project_type != Kind::Modpack.api() {
                return Err("Выбранный проект не является сборкой.".into());
            }
            job.describe(format!("Сборка «{}»", project.title));
            let version = job.wait(discover.version(&version_id)).await?;
            if version.project_id != project.id {
                return Err("Выбранная версия принадлежит другой сборке.".into());
            }
            let file = install::choose_file(Kind::Modpack, &version)?;
            let temporary = tempfile::tempdir().map_err(client::io_error)?;
            let progress = TransferProgress {
                file: file.filename.clone(),
                completed: 0,
                total: 1,
                bytes: 0,
                file_size: file.size,
            };
            job.send(progress.clone());
            let source = discover
                .transfer(
                    &file.url,
                    &file.hashes,
                    file.size,
                    temporary.path(),
                    &job,
                    progress,
                )
                .await?;
            install_pack_into_profile(
                &window,
                &core,
                &discover,
                source.to_path_buf(),
                optional_files,
                &job,
            )
            .await
        })
        .await
}

async fn install_pack_into_profile(
    window: &WebviewWindow,
    core: &Core,
    discover: &Discover,
    path: PathBuf,
    optional_files: bool,
    job: &Job,
) -> Result<String, String> {
    let _operation = job
        .wait(async { Ok(discover.installation.lock().await) })
        .await?;
    let previous = core.state().await?;
    let staging_base = storage::prepare_directory(&previous.settings.paths.profiles)?;
    let (staged, config) = discover
        .stage_pack(&path, &staging_base, optional_files, job)
        .await?;
    job.check()?;
    let current = core.state().await?;
    if previous.settings.paths.profiles != current.settings.paths.profiles {
        return Err("Папка профилей изменилась во время установки сборки.".into());
    }
    let title = config.name.clone();
    let (id, _) = core.create_profile(config, false).await?;
    // Both directories share the same local volume.
    if let Err(error) = std::fs::rename(staged.path(), staging_base.join(&id)) {
        let _ = core.delete_profile(id).await;
        return Err(client::io_error(error));
    }
    let selected = core.select_profile(id).await?;
    let _ = window.emit("launcher-state-changed", selected);
    Ok(title)
}

#[tauri::command]
pub async fn discover_export_pack(
    window: WebviewWindow,
    core: State<'_, Core>,
    discover: State<'_, Discover>,
    profile_id: String,
) -> Result<Option<String>, String> {
    let state = core.state().await?;
    let current = profile(&state, &profile_id)?.clone();
    let Some(path) = pack::pick(&window, true).await? else {
        return Ok(None);
    };
    discover
        .export_pack(&current, &state.settings.paths, &path)
        .await?;
    Ok(Some(path.to_string_lossy().into_owned()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::Loader;

    #[tokio::test]
    #[ignore = "requires access to Modrinth"]
    async fn live_search_and_install_required_dependency_in_isolated_profile() {
        let directory = tempfile::tempdir().unwrap();
        let discover = Discover::new(directory.path().join("state")).unwrap();
        let request = SearchRequest {
            kind: Kind::Mod,
            query: "Iris Shaders".into(),
            minecraft: Some("1.21.1".into()),
            loader: Some("fabric".into()),
            category: None,
            environment: None,
            license: None,
            sort: "relevance".into(),
            offset: 0,
        };
        let hit = discover
            .search(request)
            .await
            .unwrap()
            .hits
            .into_iter()
            .find(|hit| hit.project_id == "YL57xq9U")
            .unwrap();
        let context = GameContext {
            id: uuid::Uuid::new_v4().to_string(),
            name: "Modrinth integration test".into(),
            root: directory.path().join("game").join("profiles").join("test"),
            minecraft: "1.21.1".into(),
            loader: Loader::Fabric,
        };
        let plan = discover
            .prepare_plan(
                context.clone(),
                &hit.project_id,
                Kind::Mod,
                None,
                None,
                false,
            )
            .await
            .unwrap();
        assert!(plan.files.iter().any(|file| file.title == "Iris Shaders"));
        assert!(plan.files.iter().any(|file| file.title == "Sodium"));
        let (job, _sender) = Job::new(Channel::new(|_| Ok(())));
        discover
            .install_prepared(&plan.id, context.clone(), &job)
            .await
            .unwrap();
        let records = db::installed(&discover.db().unwrap(), &context.id).unwrap();
        assert_eq!(records.len(), plan.files.len());
        assert!(
            records
                .iter()
                .all(|record| context.root.join(&record.path).is_file())
        );
        let repeated = discover
            .prepare_plan(
                context.clone(),
                &hit.project_id,
                Kind::Mod,
                None,
                None,
                false,
            )
            .await
            .unwrap();
        assert!(repeated.files.iter().all(|file| file.already_installed));
        if let Some(icon) = hit.icon_url {
            assert!(!discover.image(&icon).await.unwrap().is_empty());
        }
    }

    #[tokio::test]
    #[ignore = "requires access to Modrinth"]
    async fn live_modpack_installs_and_exports_verified_files() {
        let directory = tempfile::tempdir().unwrap();
        let discover = Discover::new(directory.path().join("state")).unwrap();
        let version = discover.version("12lXTVh0").await.unwrap();
        let file = install::choose_file(Kind::Modpack, &version).unwrap();
        let (job, _sender) = Job::new(Channel::new(|_| Ok(())));
        let progress = TransferProgress {
            file: file.filename.clone(),
            completed: 0,
            total: 1,
            bytes: 0,
            file_size: file.size,
        };
        let source = discover
            .transfer(
                &file.url,
                &file.hashes,
                file.size,
                directory.path(),
                &job,
                progress,
            )
            .await
            .unwrap();
        let paths = crate::models::GamePaths::under(directory.path().join("game"));
        let base = storage::prepare_directory(&paths.profiles).unwrap();
        let (staged, profile) = discover
            .stage_pack(&source, &base, false, &job)
            .await
            .unwrap();
        let record = LocalProfile {
            id: uuid::Uuid::new_v4().to_string(),
            profile,
            created_at: 0,
            last_played_at: None,
            play_seconds: 0,
            archived: false,
        };
        let root = record.game_directory(&paths);
        std::fs::rename(staged.path(), &root).unwrap();
        assert_eq!(record.profile.loader, Loader::Fabric);
        assert_eq!(record.profile.minecraft, "1.21.1");
        assert!(root.join("config/sodium-options.json").is_file());
        assert_eq!(root.join("mods").read_dir().unwrap().count(), 18);
        let exported = directory.path().join("exported.mrpack");
        discover
            .export_pack(&record, &paths, &exported)
            .await
            .unwrap();
        let mut archive = zip::ZipArchive::new(std::fs::File::open(exported).unwrap()).unwrap();
        assert_eq!(archive.len(), 1);
        let manifest: serde_json::Value =
            serde_json::from_reader(archive.by_name("modrinth.index.json").unwrap()).unwrap();
        assert_eq!(manifest["files"].as_array().unwrap().len(), 18);
        assert_eq!(manifest["dependencies"]["minecraft"], "1.21.1");
    }
}
