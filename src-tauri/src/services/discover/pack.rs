use std::collections::{BTreeMap, HashSet};
use std::fs::{File, OpenOptions};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use tauri::WebviewWindow;
use tauri_plugin_dialog::{DialogExt, FilePath};
use tempfile::{NamedTempFile, TempDir};
use tokio::sync::oneshot;
use zip::{ZipArchive, ZipWriter, write::SimpleFileOptions};

use crate::models::{GamePaths, Loader, LocalProfile, Profile, ProfileIcon};
use crate::services::storage;

use super::{
    Discover,
    client::io_error,
    db,
    install::{CANCELLATION_ERROR, Job, safe_dest, safe_segment, verify_existing},
    model::{Hashes, TransferProgress, VersionFile},
};

const INDEX: &str = "modrinth.index.json";
const LOCAL_INDEX: &str = ".eekrcraft-modrinth-index.json";
const MAX_INDEX: u64 = 8 * 1024 * 1024;
const MAX_FILES: usize = 12_000;
const MAX_OVERRIDES: u64 = 2 * 1024 * 1024 * 1024;
const MAX_DOWNLOADS: u64 = 8 * 1024 * 1024 * 1024;

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
struct Manifest {
    format_version: u32,
    game: String,
    version_id: String,
    name: String,
    summary: Option<String>,
    files: Vec<PackFile>,
    dependencies: BTreeMap<String, String>,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
struct PackFile {
    path: String,
    hashes: Hashes,
    env: Option<Environment>,
    downloads: Vec<String>,
    file_size: u64,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "lowercase")]
enum Availability {
    Required,
    Optional,
    Unsupported,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
struct Environment {
    client: Availability,
    server: Availability,
}

impl Discover {
    pub async fn stage_pack(
        &self,
        path: &Path,
        parent: &Path,
        optional: bool,
        job: &Job,
    ) -> Result<(TempDir, Profile), String> {
        let input = path.to_path_buf();
        let mut manifest = tokio::task::spawn_blocking(move || read_manifest(&input))
            .await
            .map_err(|error| error.to_string())??;
        let profile = manifest.profile()?;
        manifest.files.retain(|file| {
            file.env.as_ref().is_none_or(|env| {
                env.client == Availability::Required
                    || optional && env.client == Availability::Optional
            })
        });
        let stage = tempfile::tempdir_in(parent).map_err(io_error)?;
        let folder = stage.path();
        let mut seen = HashSet::new();
        let mut advertised_size = 0u64;
        for file in &manifest.files {
            allowed_pack_path(&file.path)?;
            advertised_size = advertised_size.saturating_add(file.file_size);
            if !seen.insert(file.path.to_lowercase()) || advertised_size > MAX_DOWNLOADS {
                return Err(
                    "Манифест содержит повторяющиеся файлы или внезапно большой объём загрузки."
                        .into(),
                );
            }
        }
        for (index, file) in manifest.files.iter().enumerate() {
            let target = safe_dest(folder, &file.path)?;
            let progress = TransferProgress {
                file: file.path.clone(),
                completed: index,
                total: manifest.files.len(),
                bytes: 0,
                file_size: file.file_size,
            };
            job.send(progress.clone());
            let mut last_error = "В манифесте нет источника для файла.".to_owned();
            let mut result = None;
            for url in &file.downloads {
                match self
                    .transfer(
                        url,
                        &file.hashes,
                        file.file_size,
                        folder,
                        job,
                        progress.clone(),
                    )
                    .await
                {
                    Ok(path) => {
                        result = Some(path);
                        break;
                    }
                    Err(error) => {
                        job.check()?;
                        last_error = error;
                    }
                }
            }
            result
                .ok_or_else(|| format!("«{}»: {last_error}", file.path))?
                .persist_noclobber(target)
                .map_err(|error| io_error(error.error))?;
        }
        job.check()?;
        job.send(TransferProgress {
            file: "Конфигурация сборки".into(),
            completed: manifest.files.len(),
            total: manifest.files.len(),
            bytes: 0,
            file_size: 0,
        });
        let input = path.to_path_buf();
        let target = folder.to_path_buf();
        let cancellation = job.cancellation();
        tokio::task::spawn_blocking(move || {
            extract_overrides(&input, &target, &cancellation)?;
            storage::write_json(&target.join(LOCAL_INDEX), &manifest)
        })
        .await
        .map_err(|error| error.to_string())??;
        Ok((stage, profile))
    }

    pub async fn export_pack(
        &self,
        current: &LocalProfile,
        paths: &GamePaths,
        output: &Path,
    ) -> Result<(), String> {
        let _operation = self.installation.lock().await;
        let root = current.game_directory(paths);
        let mut manifest = Manifest::from_profile(&current.profile)?;
        if let Some(imported) = storage::read_json::<Manifest>(&root.join(LOCAL_INDEX)).await? {
            for entry in imported.files {
                allowed_pack_path(&entry.path)?;
                let file = VersionFile {
                    filename: entry.path.clone(),
                    url: String::new(),
                    hashes: entry.hashes.clone(),
                    size: entry.file_size,
                    primary: true,
                };
                if verify_existing(&root.join(&entry.path), &file).await? {
                    manifest.files.push(entry);
                }
            }
        }
        let managed = db::installed(&*self.db()?, &current.id)?;
        for entry in managed {
            if !entry.path.starts_with("saves/")
                && verify_existing(&root.join(&entry.path), &entry.file).await?
            {
                allowed_pack_path(&entry.path)?;
                manifest
                    .files
                    .retain(|value| !value.path.eq_ignore_ascii_case(&entry.path));
                manifest.files.push(PackFile {
                    path: entry.path,
                    hashes: entry.file.hashes,
                    env: None,
                    downloads: vec![entry.file.url],
                    file_size: entry.file.size,
                });
            }
        }
        let output = output.to_owned();
        tokio::task::spawn_blocking(move || write_manifest(&output, &manifest))
            .await
            .map_err(|error| error.to_string())?
    }
}

impl Manifest {
    fn profile(&self) -> Result<Profile, String> {
        let minecraft = self
            .dependencies
            .get("minecraft")
            .cloned()
            .ok_or("В сборке не указана версия Minecraft.")?;
        let mut loader = Loader::Vanilla;
        let mut loader_version = String::new();
        for (name, version) in &self.dependencies {
            let selected = match name.as_str() {
                "minecraft" => continue,
                "forge" => Loader::Forge,
                "neoforge" => Loader::NeoForge,
                "fabric-loader" => Loader::Fabric,
                "quilt-loader" => Loader::Quilt,
                _ => return Err(format!("Загрузчик «{name}» не поддерживается.")),
            };
            if loader != Loader::Vanilla {
                return Err("В сборке одновременно указаны разные загрузчики.".into());
            }
            loader = selected;
            loader_version = version.clone();
        }
        let title: String = self
            .name
            .chars()
            .filter(|character| !character.is_control())
            .take(36)
            .collect();
        let name = if title.trim().chars().count() >= 2 {
            title.trim().to_owned()
        } else {
            "Сборка Modrinth".into()
        };
        Ok(Profile {
            loader,
            loader_version,
            minecraft,
            name,
            icon: ProfileIcon::Box,
            source: Some("Modrinth".into()),
            ..Profile::default()
        })
    }

    fn from_profile(profile: &Profile) -> Result<Self, String> {
        let mut dependencies = BTreeMap::from([("minecraft".into(), profile.minecraft.clone())]);
        let loader = match profile.loader {
            Loader::Vanilla => None,
            Loader::Fabric => Some("fabric-loader"),
            Loader::Forge => Some("forge"),
            Loader::NeoForge => Some("neoforge"),
            Loader::Quilt => Some("quilt-loader"),
            Loader::OptiFine => return Err("Формат .mrpack не описывает профили OptiFine.".into()),
        };
        if let Some(loader) = loader {
            dependencies.insert(loader.into(), profile.loader_version.clone());
        }
        Ok(Self {
            format_version: 1,
            game: "minecraft".into(),
            version_id: "1.0.0".into(),
            name: profile.name.clone(),
            summary: None,
            files: Vec::new(),
            dependencies,
        })
    }
}

fn read_manifest(path: &Path) -> Result<Manifest, String> {
    let mut archive = archive(path)?;
    let file = archive
        .by_name(INDEX)
        .map_err(|_| "В .mrpack отсутствует modrinth.index.json.")?;
    if file.size() > MAX_INDEX || !file.is_file() || file.is_symlink() {
        return Err("Недопустимый манифест .mrpack.".into());
    }
    let manifest: Manifest = serde_json::from_reader(file.take(MAX_INDEX + 1))
        .map_err(|error| format!("Некорректный манифест .mrpack: {error}"))?;
    if manifest.format_version != 1
        || manifest.game != "minecraft"
        || manifest.files.len() > MAX_FILES
    {
        return Err("Версия или содержимое манифеста .mrpack не поддерживаются.".into());
    }
    Ok(manifest)
}

fn archive(path: &Path) -> Result<ZipArchive<File>, String> {
    let input = File::open(path).map_err(io_error)?;
    let archive =
        ZipArchive::new(input).map_err(|error| format!("Не удалось открыть .mrpack: {error}"))?;
    if archive.len() > MAX_FILES {
        return Err("В .mrpack слишком много элементов.".into());
    }
    Ok(archive)
}

fn allowed_pack_path(path: &str) -> Result<(), String> {
    if path.len() > 1024 {
        return Err("Слишком длинный путь в .mrpack.".into());
    }
    for component in path.split('/') {
        safe_segment(component)?;
    }
    let top = path.split('/').next().unwrap_or_default();
    let lower = path.to_ascii_lowercase();
    if !matches!(
        top,
        "mods"
            | "config"
            | "defaultconfigs"
            | "resourcepacks"
            | "shaderpacks"
            | "datapacks"
            | "kubejs"
            | "scripts"
            | "global_packs"
            | "globalpacks"
            | "patchouli_books"
            | "fancymenu"
            | "options.txt"
            | "optionsof.txt"
            | "servers.dat"
            | "icon.png"
            | "config.txt"
    ) || [
        ".exe", ".dll", ".com", ".lnk", ".cmd", ".bat", ".ps1", ".msi", ".vbs", ".scr",
    ]
    .iter()
    .any(|extension| lower.ends_with(extension))
        || lower.ends_with(".jar") && top != "mods"
    {
        return Err(format!("Неподдерживаемый путь «{path}» в .mrpack."));
    }
    Ok(())
}

fn extract_overrides(
    path: &Path,
    root: &Path,
    cancelled: &tokio::sync::watch::Receiver<bool>,
) -> Result<(), String> {
    let mut archive = archive(path)?;
    let mut bytes = 0u64;
    for prefix in ["overrides/", "client-overrides/"] {
        let mut seen = HashSet::new();
        for index in 0..archive.len() {
            if *cancelled.borrow() {
                return Err(CANCELLATION_ERROR.into());
            }
            let mut entry = archive.by_index(index).map_err(|error| error.to_string())?;
            let Some(name) = entry.name().strip_prefix(prefix) else {
                continue;
            };
            if name.is_empty() || entry.is_dir() {
                continue;
            }
            allowed_pack_path(name)?;
            if entry.is_symlink() || !seen.insert(name.to_lowercase()) {
                return Err(
                    "Переопределения сборки содержат ссылку или повторяющийся файл.".into(),
                );
            }
            let size = entry.size();
            bytes = bytes.saturating_add(size);
            if bytes > MAX_OVERRIDES {
                return Err("Переопределения сборки слишком велики.".into());
            }
            let output = safe_dest(root, name)?;
            let mut target = OpenOptions::new()
                .write(true)
                .create(true)
                .truncate(true)
                .open(output)
                .map_err(io_error)?;
            if io::copy(&mut entry.by_ref().take(size + 1), &mut target).map_err(io_error)? != size
            {
                return Err("Размер файла переопределения сборки не совпадает.".into());
            }
        }
    }
    Ok(())
}

fn write_manifest(output: &Path, manifest: &Manifest) -> Result<(), String> {
    let folder = output.parent().ok_or("Некорректная папка экспорта.")?;
    let mut temporary = NamedTempFile::new_in(folder).map_err(io_error)?;
    let mut zip = ZipWriter::new(temporary.as_file_mut());
    zip.start_file(INDEX, SimpleFileOptions::default())
        .map_err(|error| error.to_string())?;
    let encoded = serde_json::to_vec_pretty(manifest).map_err(|error| error.to_string())?;
    zip.write_all(&encoded).map_err(io_error)?;
    zip.finish().map_err(|error| error.to_string())?;
    temporary.as_file().sync_all().map_err(io_error)?;
    temporary
        .persist(output)
        .map_err(|error| io_error(error.error))?;
    Ok(())
}

pub async fn pick(window: &WebviewWindow, save: bool) -> Result<Option<PathBuf>, String> {
    let (sender, receiver) = oneshot::channel();
    let dialog = window
        .dialog()
        .file()
        .set_parent(window)
        .add_filter("Сборка Modrinth", &["mrpack"]);
    let callback = move |path: Option<FilePath>| {
        let _ = sender.send(path);
    };
    if save {
        dialog
            .set_title("Экспорт сборки Modrinth")
            .set_file_name("eekrCraft.mrpack")
            .save_file(callback);
    } else {
        dialog
            .set_title("Импорт сборки Modrinth")
            .pick_file(callback);
    }
    let result = receiver.await.map_err(|error| error.to_string())?;
    let Some(FilePath::Path(mut path)) = result else {
        return Ok(None);
    };
    if save && path.extension().is_none() {
        path.set_extension("mrpack");
    }
    if !path
        .extension()
        .is_some_and(|value| value.eq_ignore_ascii_case("mrpack"))
    {
        return Err("Выберите файл .mrpack.".into());
    }
    storage::validate_absolute_path(&path)?;
    Ok(Some(path))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_archive_escape_and_dangerous_targets() {
        for name in [
            "../tokens.json",
            "/config/settings",
            "mods/../runtime/chosen.jar",
            "mods\\fake.jar",
            "mods/COM1.jar",
            "config/manifest.json:alternate",
            "options.txt.",
            "config/child.exe",
            "versions/1.21/1.21.jar",
        ] {
            assert!(allowed_pack_path(name).is_err(), "{name}");
        }
        assert!(allowed_pack_path("mods/world-helper.jar").is_ok());
        assert!(allowed_pack_path("config/world-helper/settings.json").is_ok());
    }

    #[test]
    fn parses_client_modpack_export_with_the_expected_runtime() {
        let profile = Profile {
            minecraft: "1.21.1".into(),
            loader: Loader::Fabric,
            loader_version: "0.16.0".into(),
            ..Profile::default()
        };
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("export.mrpack");
        write_manifest(&path, &Manifest::from_profile(&profile).unwrap()).unwrap();
        let imported = read_manifest(&path).unwrap().profile().unwrap();
        assert_eq!(imported.loader, Loader::Fabric);
        assert_eq!(imported.minecraft, "1.21.1");
        assert_eq!(imported.loader_version, "0.16.0");
    }
}
