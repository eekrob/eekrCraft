use std::collections::{HashMap, HashSet};
use std::future::Future;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};
use std::{fs, io};

use sha2::{Digest, Sha512};
use tauri::ipc::Channel;
use tempfile::TempPath;
use tokio::io::AsyncReadExt;
use tokio::sync::watch;
use zip::{ZipWriter, write::SimpleFileOptions};

use crate::models::{GamePaths, Loader, LocalProfile};
use crate::services::storage;

use super::{
    Discover, JobProgress,
    client::{digest_hex, io_error},
    db,
    model::*,
};
pub const CANCELLATION_ERROR: &str = "Установка отменена.";

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct GameContext {
    pub id: String,
    pub name: String,
    pub root: PathBuf,
    pub minecraft: String,
    pub loader: Loader,
}

impl GameContext {
    pub fn from(profile: &LocalProfile, paths: &GamePaths) -> Self {
        Self {
            id: profile.id.clone(),
            name: profile.profile.name.clone(),
            root: profile.game_directory(paths),
            minecraft: profile.profile.minecraft.clone(),
            loader: profile.profile.loader,
        }
    }

    fn loader_name(&self) -> Option<&'static str> {
        match self.loader {
            Loader::Vanilla => None,
            Loader::Fabric => Some("fabric"),
            Loader::Forge => Some("forge"),
            Loader::NeoForge => Some("neoforge"),
            Loader::Quilt => Some("quilt"),
            Loader::OptiFine => None,
        }
    }
}

pub struct Job {
    cancel: watch::Receiver<bool>,
    channel: Channel<TransferProgress>,
    progress: Option<Arc<JobProgress>>,
}

impl Job {
    pub fn new(channel: Channel<TransferProgress>) -> (Self, watch::Sender<bool>) {
        let (sender, cancel) = watch::channel(false);
        (
            Self {
                cancel,
                channel,
                progress: None,
            },
            sender,
        )
    }

    pub(super) fn track(&mut self, progress: Arc<JobProgress>) {
        self.progress = Some(progress);
    }

    pub fn describe(&self, label: String) {
        if let Some(tracked) = &self.progress {
            tracked.label(label);
        }
    }

    pub fn check(&self) -> Result<(), String> {
        if *self.cancel.borrow() {
            return Err(CANCELLATION_ERROR.into());
        }
        Ok(())
    }

    pub async fn wait<T>(
        &self,
        future: impl Future<Output = Result<T, String>>,
    ) -> Result<T, String> {
        self.check()?;
        let mut cancel = self.cancel.clone();
        tokio::select! {
            result = future => result,
            _ = cancel.wait_for(|value| *value) => Err(CANCELLATION_ERROR.into()),
        }
    }

    pub fn send(&self, progress: TransferProgress) {
        if let Some(tracked) = &self.progress {
            tracked.file(progress.clone());
        }
        let _ = self.channel.send(progress);
    }

    pub fn cancellation(&self) -> watch::Receiver<bool> {
        self.cancel.clone()
    }
}

pub struct Prepared {
    created: Instant,
    pub context: GameContext,
    entries: Vec<PlanEntry>,
}

impl Prepared {
    pub fn title(&self) -> Option<&str> {
        self.entries
            .last()
            .map(|entry| entry.project.title.as_str())
    }
}

struct PlanEntry {
    project: InstalledProject,
    previous: Option<InstalledProject>,
    already_installed: bool,
}

#[derive(Default)]
struct Resolution {
    versions: HashMap<String, Version>,
    order: Vec<String>,
    optional: Vec<Dependency>,
    visiting: HashSet<String>,
    projects: HashMap<String, Project>,
}

impl Discover {
    pub async fn prepare_plan(
        &self,
        context: GameContext,
        id: &str,
        kind: Kind,
        version_id: Option<&str>,
        world: Option<&str>,
        include_optional: bool,
    ) -> Result<InstallPlan, String> {
        if kind == Kind::Modpack {
            return Err("Для установки сборки создайте отдельный профиль.".into());
        }
        let root = self.project(id).await?;
        if root.project_type != kind.api()
            && !(kind == Kind::Datapack && root.project_type == "mod")
        {
            return Err("Тип проекта отличается от выбранной категории.".into());
        }
        let version = self
            .compatible_version(&context, &root.id, kind, version_id)
            .await?;
        let history = db::installed(&*self.db()?, &context.id)?;
        let mut resolution = Resolution::default();
        resolution.projects.insert(root.id.clone(), root.clone());
        self.resolve(
            &mut resolution,
            &context,
            &history,
            version,
            kind,
            include_optional,
        )
        .await?;
        let mut entries = Vec::new();
        for id in resolution.order {
            let version = &resolution.versions[&id];
            let project = &resolution.projects[&id];
            let kind = if id == root.id {
                kind
            } else {
                project_kind(project)?
            };
            let folder = if kind == Kind::Datapack {
                let world = safe_segment(world.unwrap_or_default())?;
                let relative = format!("saves/{world}/datapacks");
                if !storage::is_inventory_file(
                    &context.root.join("saves").join(world).join("level.dat"),
                ) {
                    return Err("Выберите существующий мир для установки датапака.".into());
                }
                relative
            } else {
                kind.installed_dir()
                    .ok_or("Этот тип зависимости нельзя установить в игровой профиль.")?
                    .to_owned()
            };
            let file = choose_file(kind, version)?.clone();
            let filename = safe_segment(&file.filename)?;
            let path = format!("{folder}/{filename}");
            let previous = history
                .iter()
                .find(|old| {
                    old.id == project.id
                        && old
                            .path
                            .rsplit_once('/')
                            .is_some_and(|(directory, _)| directory == folder)
                })
                .cloned();
            let already_installed = verify_existing(&context.root.join(&path), &file).await?;
            if !already_installed
                && context.root.join(&path).exists()
                && !previous.as_ref().is_some_and(|entry| entry.path == path)
            {
                return Err(format!("В профиле уже есть сторонний файл «{filename}»."));
            }
            let previous_version = previous.as_ref().and_then(|entry| {
                if entry.version_id == version.id {
                    entry.previous_version.clone()
                } else {
                    Some(entry.version_id.clone())
                }
            });
            entries.push(PlanEntry {
                project: InstalledProject {
                    id: project.id.clone(),
                    title: project.title.clone(),
                    kind,
                    version_id: version.id.clone(),
                    version_number: version.version_number.clone(),
                    path,
                    file,
                    previous_version,
                    incompatibilities: version
                        .dependencies
                        .iter()
                        .filter(|dependency| dependency.dependency_type == "incompatible")
                        .cloned()
                        .collect(),
                },
                previous,
                already_installed,
            });
        }
        let id = uuid::Uuid::new_v4().to_string();
        let result = InstallPlan {
            id: id.clone(),
            profile: context.name.clone(),
            files: entries
                .iter()
                .map(|entry| PlanFile {
                    filename: entry.project.file.filename.clone(),
                    size: entry.project.file.size,
                    title: entry.project.title.clone(),
                    version: entry.project.version_number.clone(),
                    already_installed: entry.already_installed,
                })
                .collect(),
            optional: resolution.optional,
        };
        let mut plans = self.plans.lock().map_err(|error| error.to_string())?;
        plans.retain(|_, entry| entry.created.elapsed() < Duration::from_secs(600));
        if plans.len() >= 32 {
            return Err("Слишком много открытых планов установки. Повторите позже.".into());
        }
        plans.insert(
            id,
            Prepared {
                created: Instant::now(),
                context,
                entries,
            },
        );
        Ok(result)
    }

    pub async fn compatible_version(
        &self,
        context: &GameContext,
        project: &str,
        kind: Kind,
        explicit: Option<&str>,
    ) -> Result<Version, String> {
        let matched = if let Some(id) = explicit {
            let version = self.version(id).await?;
            (version.project_id == project && is_compatible(&version, kind, context))
                .then_some(version)
        } else {
            let loader = (kind == Kind::Mod).then(|| context.loader_name()).flatten();
            let versions = self
                .versions(project, Some(&context.minecraft), loader)
                .await?;
            let mut matching = versions
                .into_iter()
                .filter(|item| is_compatible(item, kind, context));
            let first = matching.next();
            if first
                .as_ref()
                .is_some_and(|item| item.version_type != "release")
            {
                matching
                    .find(|item| item.version_type == "release")
                    .or(first)
            } else {
                first
            }
        };
        matched.ok_or_else(|| {
            format!("Для Minecraft {} и загрузчика {:?} нет совместимой версии. Выберите другой профиль или версию.", context.minecraft, context.loader)
        })
    }

    async fn resolve(
        &self,
        result: &mut Resolution,
        context: &GameContext,
        history: &[InstalledProject],
        version: Version,
        kind: Kind,
        include_optional: bool,
    ) -> Result<(), String> {
        if result.visiting.contains(&version.project_id) {
            return Err(format!(
                "Обнаружен цикл зависимостей у проекта «{}».",
                version.name
            ));
        }
        if let Some(other) = result.versions.get(&version.project_id) {
            if other.id == version.id {
                return Ok(());
            }
            return Err(format!(
                "Зависимости требуют разные версии проекта «{}».",
                version.name
            ));
        }
        if result.versions.len() >= 64 {
            return Err("Слишком много зависимостей в одном плане.".into());
        }
        for incompatible in version
            .dependencies
            .iter()
            .filter(|entry| entry.dependency_type == "incompatible")
        {
            if let Some(project) = history.iter().find(|entry| {
                dependency_matches(incompatible, &entry.id, &entry.version_id)
                    && context.root.join(&entry.path).is_file()
            }) {
                return Err(format!(
                    "Проект «{}» несовместим с установленным «{}».",
                    version.name, project.title
                ));
            }
            if let Some(project) = result
                .versions
                .values()
                .find(|entry| dependency_matches(incompatible, &entry.project_id, &entry.id))
            {
                return Err(format!(
                    "Проекты «{}» и «{}» несовместимы.",
                    version.name, project.name
                ));
            }
        }
        for existing in result.versions.values() {
            if existing.dependencies.iter().any(|entry| {
                entry.dependency_type == "incompatible"
                    && dependency_matches(entry, &version.project_id, &version.id)
            }) {
                return Err(format!(
                    "Проекты «{}» и «{}» несовместимы.",
                    existing.name, version.name
                ));
            }
        }
        if let Some(existing) = history.iter().find(|entry| {
            entry.id != version.project_id
                && context.root.join(&entry.path).is_file()
                && entry
                    .incompatibilities
                    .iter()
                    .any(|rule| dependency_matches(rule, &version.project_id, &version.id))
        }) {
            return Err(format!(
                "Установленный проект «{}» несовместим с «{}».",
                existing.title, version.name
            ));
        }
        if !is_compatible(&version, kind, context) {
            return Err(format!(
                "Зависимость «{}» несовместима с текущим профилем.",
                version.name
            ));
        }
        let id = version.project_id.clone();
        result.visiting.insert(id.clone());
        result.versions.insert(id.clone(), version.clone());
        for dependency in &version.dependencies {
            let pinned = dependency.version_id.as_deref();
            match dependency.dependency_type.as_str() {
                "optional" => {
                    result.optional.push(dependency.clone());
                    if !include_optional {
                        continue;
                    }
                }
                "required" => {}
                _ => continue,
            }
            let by_version = if let Some(pinned) = pinned {
                Some(self.version(pinned).await?)
            } else {
                None
            };
            let dep_id = dependency
                .project_id
                .as_deref()
                .or_else(|| by_version.as_ref().map(|entry| entry.project_id.as_str()))
                .ok_or_else(|| {
                    format!(
                        "Для зависимости «{}» не указан проект Modrinth.",
                        dependency.file_name.as_deref().unwrap_or("неизвестная")
                    )
                })?;
            let dependency_project = self.project(dep_id).await?;
            let dep_kind = project_kind(&dependency_project)?;
            let mut dep_version = by_version;
            if dep_version.is_none() {
                dep_version = result.versions.get(&dependency_project.id).cloned();
                if dep_version.is_none()
                    && let Some(previous) = history.iter().find(|entry| {
                        entry.id == dependency_project.id
                            && context.root.join(&entry.path).is_file()
                    })
                    && let Ok(installed) = self.version(&previous.version_id).await
                    && installed.project_id == dependency_project.id
                    && is_compatible(&installed, dep_kind, context)
                {
                    dep_version = Some(installed);
                }
            }
            let chosen = match dep_version {
                Some(item) if item.project_id == dependency_project.id => item,
                Some(_) => return Err("Версия зависимости принадлежит другому проекту.".into()),
                None => {
                    self.compatible_version(context, &dependency_project.id, dep_kind, None)
                        .await?
                }
            };
            result
                .projects
                .insert(dependency_project.id.clone(), dependency_project);
            Box::pin(self.resolve(result, context, history, chosen, dep_kind, include_optional))
                .await?;
        }
        result.visiting.remove(&id);
        result.order.push(id);
        Ok(())
    }

    pub async fn install_prepared(
        &self,
        plan: &str,
        current: GameContext,
        job: &Job,
    ) -> Result<(), String> {
        let _install = job
            .wait(async { Ok(self.installation.lock().await) })
            .await?;
        let prepared = self
            .plans
            .lock()
            .map_err(|error| error.to_string())?
            .remove(plan)
            .filter(|entry| entry.created.elapsed() < Duration::from_secs(600))
            .ok_or("План установки устарел. Подготовьте его заново.")?;
        if prepared.context != current {
            return Err("Игровой профиль изменился. Подготовьте новый план установки.".into());
        }
        let known = db::installed(&*self.db()?, &current.id)?;
        for entry in &prepared.entries {
            if let Some(previous) = &entry.previous
                && !known.iter().any(|item| {
                    item.id == previous.id
                        && item.path == previous.path
                        && item.version_id == previous.version_id
                })
            {
                return Err("Установленное содержимое изменилось. Подготовьте новый план.".into());
            }
        }
        let root = safe_root(&current.root)?;
        let stage = tempfile::tempdir_in(&root).map_err(io_error)?;
        let mut staged = Vec::with_capacity(prepared.entries.len());
        let total = prepared
            .entries
            .iter()
            .filter(|entry| !entry.already_installed)
            .count();
        let mut completed = 0;
        for entry in &prepared.entries {
            let target = safe_dest(&root, &entry.project.path)?;
            let file = &entry.project.file;
            if entry.already_installed && verify_existing(&target, file).await? {
                staged.push(None);
                continue;
            }
            if entry.already_installed {
                return Err("Содержимое профиля изменилось. Подготовьте новый план.".into());
            }
            let progress = TransferProgress {
                file: file.filename.clone(),
                completed,
                total,
                bytes: 0,
                file_size: file.size,
            };
            job.send(progress.clone());
            staged.push(Some(
                self.transfer(
                    &file.url,
                    &file.hashes,
                    file.size,
                    stage.path(),
                    job,
                    progress,
                )
                .await?,
            ));
            completed += 1;
        }
        job.check()?;
        if prepared.entries.iter().any(|entry| {
            entry
                .previous
                .as_ref()
                .is_some_and(|previous| previous.version_id != entry.project.version_id)
        }) {
            let root = root.clone();
            tokio::task::spawn_blocking(move || backup_configs(&root))
                .await
                .map_err(|error| error.to_string())??;
        }
        job.check()?;
        let mut db = self.db()?;
        let transaction = db.transaction().map_err(|error| error.to_string())?;
        let mut moved = MoveGuard::new();
        for (index, (entry, source)) in prepared.entries.iter().zip(staged).enumerate() {
            let target = safe_dest(&root, &entry.project.path)?;
            if let Some(previous) = &entry.previous {
                let old = safe_dest(&root, &previous.path)?;
                if old != target || source.is_some() {
                    moved.retire(old, stage.path().join(format!("old-{index}")))?;
                }
            }
            if let Some(source) = source {
                moved.install(source, target)?;
            }
            db::put_installed(
                &transaction,
                &current.id,
                &entry.project,
                entry.previous.as_ref(),
            )?;
        }
        transaction.commit().map_err(|error| error.to_string())?;
        moved.committed = true;
        Ok(())
    }
}

pub fn dependency_matches(dependency: &Dependency, project: &str, version: &str) -> bool {
    if let Some(pin) = dependency.version_id.as_ref() {
        pin == version
    } else {
        dependency.project_id.as_deref() == Some(project)
    }
}

pub fn project_kind(project: &Project) -> Result<Kind, String> {
    match project.project_type.as_str() {
        "mod" => Ok(Kind::Mod),
        "resourcepack" => Ok(Kind::Resourcepack),
        "shader" => Ok(Kind::Shader),
        "datapack" => Ok(Kind::Datapack),
        _ => Err("Неподдерживаемый тип зависимости Modrinth.".into()),
    }
}

pub fn is_compatible(version: &Version, kind: Kind, context: &GameContext) -> bool {
    version.game_versions.contains(&context.minecraft)
        && !matches!(
            version.environment.as_deref(),
            Some("server_only" | "dedicated_server_only")
        )
        && match kind {
            Kind::Mod => context
                .loader_name()
                .is_some_and(|loader| version.loaders.iter().any(|item| item == loader)),
            Kind::Datapack => version.loaders.iter().any(|item| item == "datapack"),
            Kind::Shader => version
                .loaders
                .iter()
                .any(|item| matches!(item.as_str(), "iris" | "optifine" | "vanilla")),
            Kind::Resourcepack => version.loaders.iter().any(|item| {
                matches!(
                    item.as_str(),
                    "minecraft" | "vanilla" | "optifine" | "canvas"
                )
            }),
            Kind::Modpack => false,
        }
}

pub fn choose_file(kind: Kind, version: &Version) -> Result<&VersionFile, String> {
    let extensions: &[&str] = match kind {
        Kind::Mod => &["jar", "litemod"],
        Kind::Modpack => &["mrpack"],
        Kind::Resourcepack | Kind::Shader | Kind::Datapack => &["zip"],
    };
    version
        .files
        .iter()
        .filter(|file| {
            Path::new(&file.filename)
                .extension()
                .and_then(|value| value.to_str())
                .is_some_and(|value| {
                    extensions
                        .iter()
                        .any(|extension| value.eq_ignore_ascii_case(extension))
                })
        })
        .max_by_key(|file| file.primary)
        .ok_or_else(|| format!("В версии «{}» нет поддерживаемого файла.", version.name))
}

pub fn safe_segment(segment: &str) -> Result<&str, String> {
    let stem = segment
        .split('.')
        .next()
        .unwrap_or_default()
        .trim_end()
        .to_ascii_uppercase();
    if segment.is_empty()
        || segment.len() > 255
        || segment.ends_with(['.', ' '])
        || segment.contains(['/', '\\', ':', '<', '>', '"', '|', '?', '*'])
        || segment.chars().any(char::is_control)
        || matches!(
            stem.as_str(),
            "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$"
        )
        || ["COM", "LPT"].iter().any(|prefix| {
            stem.strip_prefix(prefix).is_some_and(|value| {
                matches!(
                    value,
                    "0" | "1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9" | "¹" | "²" | "³"
                )
            })
        })
    {
        return Err(format!("Недопустимое имя файла «{segment}»."));
    }
    Ok(segment)
}

fn is_link(meta: &fs::Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        meta.file_attributes() & 0x400 != 0
    }
    #[cfg(not(windows))]
    meta.file_type().is_symlink()
}

pub fn safe_root(path: &Path) -> Result<PathBuf, String> {
    let parent = path.parent().ok_or("Нет папки игровых профилей.")?;
    let base = storage::prepare_directory(parent)?;
    let name = path
        .file_name()
        .and_then(|value| value.to_str())
        .ok_or("Некорректная папка профиля.")?;
    let root = base.join(safe_segment(name)?);
    create_directory(&root)?;
    Ok(root)
}

pub fn safe_dest(root: &Path, relative: &str) -> Result<PathBuf, String> {
    let mut path = root.to_path_buf();
    let mut segments = relative.split('/').peekable();
    while let Some(segment) = segments.next() {
        path.push(safe_segment(segment)?);
        if segments.peek().is_some() {
            create_directory(&path)?;
        }
    }
    if let Ok(meta) = fs::symlink_metadata(&path)
        && (is_link(&meta) || !meta.is_file())
    {
        return Err(format!(
            "Назначение «{relative}» не является обычным файлом."
        ));
    }
    Ok(path)
}

fn create_directory(path: &Path) -> Result<(), String> {
    match fs::symlink_metadata(path) {
        Ok(meta) if !meta.is_dir() || is_link(&meta) => {
            return Err(format!("«{}» не является обычной папкой.", path.display()));
        }
        Ok(_) => {}
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            fs::create_dir(path).map_err(io_error)?
        }
        Err(error) => return Err(io_error(error)),
    }
    Ok(())
}

fn backup_configs(root: &Path) -> Result<(), String> {
    let directories = ["config", "defaultconfigs"];
    let mut pending = directories
        .iter()
        .map(|directory| root.join(directory))
        .collect::<Vec<_>>();
    if !pending.iter().any(|path| path.is_dir()) {
        return Ok(());
    }
    let snapshots = root.join(".eekrcraft-backups");
    create_directory(&snapshots)?;
    let mut target = tempfile::NamedTempFile::new_in(&snapshots).map_err(io_error)?;
    let mut zip = ZipWriter::new(target.as_file_mut());
    let options = SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
    let mut size = 0u64;
    let mut visited = 0;
    while let Some(path) = pending.pop() {
        visited += 1;
        if visited > 16_000 {
            return Err("Слишком много файлов конфигурации для резервной копии.".into());
        }
        let metadata = match fs::symlink_metadata(&path) {
            Ok(metadata) => metadata,
            Err(error) if error.kind() == io::ErrorKind::NotFound => continue,
            Err(error) => return Err(io_error(error)),
        };
        if is_link(&metadata) {
            continue;
        }
        if metadata.is_dir() {
            for entry in fs::read_dir(&path).map_err(io_error)? {
                pending.push(entry.map_err(io_error)?.path());
            }
        } else if metadata.is_file() {
            size = size.saturating_add(metadata.len());
            if size > 256 * 1024 * 1024 {
                return Err("Папка конфигурации превышает предел резервной копии 256 МБ.".into());
            }
            let relative = path.strip_prefix(root).map_err(|error| error.to_string())?;
            let relative = relative.to_string_lossy().replace('\\', "/");
            zip.start_file(relative, options)
                .map_err(|error| error.to_string())?;
            let file = fs::File::open(&path).map_err(io_error)?;
            use std::io::Read;
            if io::copy(&mut file.take(metadata.len().saturating_add(1)), &mut zip)
                .map_err(io_error)?
                != metadata.len()
            {
                return Err("Конфигурация изменилась во время резервного копирования.".into());
            }
        }
    }
    zip.finish().map_err(|error| error.to_string())?;
    target.as_file().sync_all().map_err(io_error)?;
    target
        .persist_noclobber(snapshots.join(format!("modrinth-config-{}.zip", uuid::Uuid::new_v4())))
        .map_err(|error| io_error(error.error))?;
    Ok(())
}

pub async fn verify_existing(path: &Path, file: &VersionFile) -> Result<bool, String> {
    if !storage::is_inventory_file(path) {
        return Ok(false);
    }
    let mut input = tokio::fs::File::open(path).await.map_err(io_error)?;
    if input.metadata().await.map_err(io_error)?.len() != file.size {
        return Ok(false);
    }
    let mut sha = Sha512::new();
    let mut buffer = vec![0; 64 * 1024];
    loop {
        let read = input.read(&mut buffer).await.map_err(io_error)?;
        if read == 0 {
            break;
        }
        sha.update(&buffer[..read]);
    }
    Ok(digest_hex(&sha.finalize()).eq_ignore_ascii_case(&file.hashes.sha512))
}

struct MoveGuard {
    committed: bool,
    created: Vec<PathBuf>,
    moved: Vec<(PathBuf, PathBuf)>,
}

impl MoveGuard {
    fn new() -> Self {
        Self {
            committed: false,
            created: Vec::new(),
            moved: Vec::new(),
        }
    }

    fn retire(&mut self, from: PathBuf, into: PathBuf) -> Result<(), String> {
        if storage::is_inventory_file(&from) {
            fs::rename(&from, &into).map_err(io_error)?;
            self.moved.push((from, into));
        }
        Ok(())
    }

    fn install(&mut self, from: TempPath, into: PathBuf) -> Result<(), String> {
        from.persist_noclobber(&into)
            .map_err(|error| io_error(error.error))?;
        self.created.push(into);
        Ok(())
    }
}

impl Drop for MoveGuard {
    fn drop(&mut self) {
        if !self.committed {
            for created in self.created.iter().rev() {
                let _ = fs::remove_file(created);
            }
            for (original, backup) in self.moved.iter().rev() {
                let _ = fs::rename(backup, original);
            }
        }
    }
}
