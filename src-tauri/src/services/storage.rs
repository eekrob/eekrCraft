use crate::models::{ComponentStage, ComponentStatus, GamePaths};
use serde::{Serialize, de::DeserializeOwned};
use std::fs;
use std::io::{self, Write};
use std::path::{Component, Path, PathBuf};
use tempfile::NamedTempFile;
use tokio::io::AsyncReadExt;

pub const STATUS: ComponentStatus = ComponentStatus {
    name: "eekrStorage",
    stage: ComponentStage::Available,
};
const MAX_STATE_BYTES: u64 = 2 * 1024 * 1024;
const MAX_INVENTORY_SCAN: usize = 1024;
const MAX_INVENTORY_RESULTS: usize = 256;

pub async fn read_json<T: DeserializeOwned>(path: &Path) -> Result<Option<T>, String> {
    let file = match tokio::fs::File::open(path).await {
        Ok(file) => file,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(format!("Не удалось прочитать данные клиента: {error}")),
    };
    let mut bytes = Vec::new();
    file.take(MAX_STATE_BYTES + 1)
        .read_to_end(&mut bytes)
        .await
        .map_err(|error| format!("Не удалось прочитать данные клиента: {error}"))?;
    if bytes.len() as u64 > MAX_STATE_BYTES {
        return Err("Файл данных клиента слишком велик.".into());
    }
    serde_json::from_slice(&bytes)
        .map(Some)
        .map_err(|error| format!("Файл данных клиента повреждён: {error}"))
}

pub fn write_json(path: &Path, data: &impl Serialize) -> Result<(), String> {
    let parent = path
        .parent()
        .ok_or_else(|| "Папка локальных данных недоступна.".to_owned())?;
    write_atomic(parent, path, data)
        .map_err(|error| format!("Не удалось сохранить данные клиента: {error}"))
}

fn write_atomic(parent: &Path, path: &Path, data: &impl Serialize) -> io::Result<()> {
    fs::create_dir_all(parent)?;
    let mut staged = NamedTempFile::new_in(parent)?;
    serde_json::to_writer(&mut staged, data).map_err(io::Error::other)?;
    staged.flush()?;
    staged.as_file().sync_all()?;
    staged.persist(path).map_err(|error| error.error)?;
    Ok(())
}

pub fn validate_paths(paths: &GamePaths) -> Result<(), String> {
    let all = paths.all();
    for (index, path) in all.iter().enumerate() {
        validate_absolute_path(path)?;
        if all[..index].iter().any(|other| same_path(path, other)) {
            return Err("Выберите отдельные папки для игры, профилей, модов и Java.".into());
        }
    }
    Ok(())
}

pub fn prepare_paths(paths: GamePaths) -> Result<GamePaths, String> {
    validate_paths(&paths)?;
    // Validate each existing ancestor before any directory is created.
    for path in paths.all() {
        validate_existing_ancestor(path)?;
    }
    let prepared = GamePaths {
        minecraft: prepare_directory(&paths.minecraft)?,
        profiles: prepare_directory(&paths.profiles)?,
        mods: prepare_directory(&paths.mods)?,
        runtime: prepare_directory(&paths.runtime)?,
    };
    validate_paths(&prepared)?;
    Ok(prepared)
}

pub fn prepare_directory(path: &Path) -> Result<PathBuf, String> {
    validate_absolute_path(path)?;
    validate_existing_ancestor(path)?;
    fs::create_dir_all(path)
        .map_err(|error| format!("Не удалось создать папку «{}»: {error}", path.display()))?;
    let canonical = canonical_path(path)
        .map_err(|error| format!("Не удалось открыть папку «{}»: {error}", path.display()))?;
    validate_absolute_path(&canonical)?;
    Ok(canonical)
}

pub fn list_inventory(
    directory: &Path,
    accept: impl Fn(&Path, &fs::Metadata) -> bool,
) -> Result<Vec<String>, String> {
    validate_absolute_path(directory)?;
    let ancestors: Vec<_> = directory.ancestors().collect();
    for ancestor in ancestors
        .into_iter()
        .rev()
        .filter(|path| path.is_absolute())
    {
        match fs::symlink_metadata(ancestor) {
            Ok(metadata) if is_inventory_link(&metadata) => return Ok(Vec::new()),
            Ok(metadata) if metadata.is_dir() => {}
            Ok(_) => return Err(format!("«{}» не является папкой.", ancestor.display())),
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
            Err(error) => return Err(inventory_error(ancestor, error)),
        }
    }

    let entries = match fs::read_dir(directory) {
        Ok(entries) => entries,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err(inventory_error(directory, error)),
    };
    let mut files = Vec::new();
    for entry in entries.take(MAX_INVENTORY_SCAN) {
        let entry = entry.map_err(|error| inventory_error(directory, error))?;
        let path = entry.path();
        let Ok(metadata) = fs::symlink_metadata(&path) else {
            continue;
        };
        if !is_inventory_link(&metadata) && accept(&path, &metadata) {
            files.push(entry.file_name().to_string_lossy().into_owned());
            if files.len() == MAX_INVENTORY_RESULTS {
                break;
            }
        }
    }
    files.sort_unstable();
    Ok(files)
}

pub fn is_inventory_file(path: &Path) -> bool {
    fs::symlink_metadata(path)
        .is_ok_and(|metadata| metadata.is_file() && !is_inventory_link(&metadata))
}

fn is_inventory_link(metadata: &fs::Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        use windows::Win32::Storage::FileSystem::FILE_ATTRIBUTE_REPARSE_POINT;
        metadata.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT.0 != 0
    }
    #[cfg(not(windows))]
    {
        metadata.file_type().is_symlink()
    }
}

fn inventory_error(path: &Path, error: io::Error) -> String {
    format!("Не удалось прочитать папку «{}»: {error}", path.display())
}

fn validate_existing_ancestor(path: &Path) -> Result<(), String> {
    for ancestor in path.ancestors() {
        if ancestor.as_os_str().is_empty() {
            break;
        }
        match fs::metadata(ancestor) {
            Ok(metadata) if metadata.is_dir() => {
                let canonical = canonical_path(ancestor).map_err(|error| {
                    format!(
                        "Не удалось проверить папку «{}»: {error}",
                        ancestor.display()
                    )
                })?;
                return validate_absolute_path(&canonical);
            }
            Ok(_) => return Err(format!("«{}» не является папкой.", ancestor.display())),
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(error) => {
                return Err(format!(
                    "Не удалось проверить папку «{}»: {error}",
                    ancestor.display()
                ));
            }
        }
    }
    Err(format!("Накопитель для «{}» недоступен.", path.display()))
}

pub fn validate_absolute_path(path: &Path) -> Result<(), String> {
    let value = path.as_os_str().to_string_lossy();
    if !path.is_absolute()
        || value.len() > 4096
        || value.chars().any(char::is_control)
        || path
            .components()
            .any(|component| component == Component::ParentDir)
    {
        return Err("Укажите допустимый абсолютный путь на локальном накопителе.".into());
    }
    #[cfg(windows)]
    {
        use std::path::Prefix;
        if !matches!(
            path.components().next(),
            Some(Component::Prefix(prefix)) if matches!(prefix.kind(), Prefix::Disk(_))
        ) || path.components().any(|component| {
            matches!(component, Component::Normal(name) if illegal_windows_name(&name.to_string_lossy()))
        }) {
            return Err("Укажите допустимый путь на локальном диске Windows.".into());
        }
    }
    Ok(())
}

#[cfg(windows)]
fn illegal_windows_name(name: &str) -> bool {
    if name.ends_with(['.', ' ']) || name.contains(['<', '>', ':', '"', '|', '?', '*']) {
        return true;
    }
    let stem = name.split('.').next().unwrap_or_default().trim_end();
    let upper = stem.to_ascii_uppercase();
    matches!(
        upper.as_str(),
        "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$"
    ) || ["COM", "LPT"].iter().any(|prefix| {
        upper.strip_prefix(prefix).is_some_and(|number| {
            matches!(
                number,
                "0" | "1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9" | "¹" | "²" | "³"
            )
        })
    })
}

pub fn canonical_path(path: &Path) -> io::Result<PathBuf> {
    let canonical = fs::canonicalize(path)?;
    #[cfg(windows)]
    if let Some(Component::Prefix(prefix)) = canonical.components().next() {
        use std::path::Prefix;
        if let Prefix::VerbatimDisk(letter) = prefix.kind() {
            let mut plain = PathBuf::from(format!("{}:\\", char::from(letter)));
            plain.extend(canonical.components().skip(2));
            return Ok(plain);
        }
    }
    Ok(canonical)
}

fn same_path(left: &Path, right: &Path) -> bool {
    if cfg!(windows) {
        left.to_string_lossy()
            .eq_ignore_ascii_case(&right.to_string_lossy())
    } else {
        left == right
    }
}
