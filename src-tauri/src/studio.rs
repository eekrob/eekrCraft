use std::fs::{self, File, Metadata};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use serde::Serialize;
use sha2::{Digest, Sha256};
use tauri::State;
use tempfile::NamedTempFile;

use crate::services::{core::Core, storage};

const MAX_FILE: u64 = 512 * 1024;
static EDIT: Mutex<()> = Mutex::new(());

#[derive(Serialize)]
pub struct Document {
    path: String,
    source: String,
    revision: String,
    backup: Option<String>,
}

#[tauri::command]
pub async fn studio_list(core: State<'_, Core>, profile_id: String) -> Result<Vec<String>, String> {
    let root = profile_root(&core, &profile_id).await?;
    on_disk(move || list(&root)).await
}

#[tauri::command]
pub async fn studio_read(
    core: State<'_, Core>,
    profile_id: String,
    path: String,
) -> Result<Document, String> {
    let root = profile_root(&core, &profile_id).await?;
    on_disk(move || read(&root, &path)).await
}

#[tauri::command]
pub async fn studio_apply(
    core: State<'_, Core>,
    profile_id: String,
    path: String,
    source: String,
    expected: String,
) -> Result<Document, String> {
    let root = profile_root(&core, &profile_id).await?;
    on_disk(move || edit(&root, &path, &expected, Some(source))).await
}

#[tauri::command]
pub async fn studio_restore(
    core: State<'_, Core>,
    profile_id: String,
    path: String,
    expected: String,
) -> Result<Document, String> {
    let root = profile_root(&core, &profile_id).await?;
    on_disk(move || edit(&root, &path, &expected, None)).await
}

async fn profile_root(core: &Core, id: &str) -> Result<PathBuf, String> {
    let state = core.state().await?;
    let profile = state
        .profiles
        .iter()
        .find(|profile| profile.id == id)
        .ok_or("Игровой профиль не найден.")?;
    Ok(profile.game_directory(&state.settings.paths))
}

async fn on_disk<T: Send + 'static>(
    work: impl FnOnce() -> Result<T, String> + Send + 'static,
) -> Result<T, String> {
    tokio::task::spawn_blocking(work)
        .await
        .map_err(|error| error.to_string())?
}

fn list(root: &Path) -> Result<Vec<String>, String> {
    let config = match directory(root).and_then(|_| directory(&root.join("config"))) {
        Ok(_) => root.join("config"),
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err(file_error(error)),
    };
    let mut pending = vec![config.clone()];
    let mut files = Vec::new();
    let mut visited = 0;
    while let Some(folder) = pending.pop() {
        for entry in fs::read_dir(folder).map_err(file_error)? {
            visited += 1;
            if visited > 4096 || files.len() == 512 {
                files.sort_unstable();
                return Ok(files);
            }
            let entry = entry.map_err(file_error)?;
            let path = entry.path();
            let Ok(metadata) = fs::symlink_metadata(&path) else {
                continue;
            };
            if link(&metadata) {
                continue;
            }
            if metadata.is_dir() {
                pending.push(path);
            } else if metadata.is_file() && metadata.len() <= MAX_FILE && supported(&path) {
                let relative = path
                    .strip_prefix(&config)
                    .map_err(|error| error.to_string())?;
                let relative = relative.to_string_lossy().replace('\\', "/");
                if valid_path(&relative) {
                    files.push(relative);
                }
            }
        }
    }
    files.sort_unstable();
    Ok(files)
}

fn read(root: &Path, path: &str) -> Result<Document, String> {
    let target = config_file(root, path)?;
    let source = read_text(&target)?;
    let backup = backup_file(root, path, false)?
        .map(|backup| read_text(&backup))
        .transpose()?;
    Ok(Document {
        path: path.into(),
        revision: hash(source.as_bytes()),
        source,
        backup,
    })
}

fn edit(
    root: &Path,
    path: &str,
    expected: &str,
    source: Option<String>,
) -> Result<Document, String> {
    let _operation = EDIT.lock().map_err(|error| error.to_string())?;
    let target = config_file(root, path)?;
    let current = read_text(&target)?;
    if hash(current.as_bytes()) != expected {
        return Err("Конфигурация изменилась. Откройте свежую версию файла.".into());
    }
    let source = match source {
        Some(source) => source,
        None => {
            let backup = backup_file(root, path, false)?.ok_or("Нет предыдущего снимка.")?;
            read_text(&backup)?
        }
    };
    validate(&target, &source)?;
    if source == current {
        return read(root, path);
    }
    let parent = target.parent().ok_or("Папка конфигурации недоступна.")?;
    let mut staged = NamedTempFile::new_in(parent).map_err(file_error)?;
    write(&mut staged, source.as_bytes())?;
    let backup = backup_file(root, path, true)?.ok_or("Папка снимков недоступна.")?;
    let mut previous = NamedTempFile::new_in(backup.parent().ok_or("Папка снимков недоступна.")?)
        .map_err(file_error)?;
    write(&mut previous, current.as_bytes())?;
    if read_text(&config_file(root, path)?)? != current {
        return Err("Конфигурация изменилась. Откройте свежую версию файла.".into());
    }
    previous
        .persist(&backup)
        .map_err(|error| file_error(error.error))?;
    staged
        .persist(&target)
        .map_err(|error| file_error(error.error))?;
    Ok(Document {
        path: path.into(),
        revision: hash(source.as_bytes()),
        source,
        backup: Some(current),
    })
}

fn config_file(root: &Path, path: &str) -> Result<PathBuf, String> {
    if !valid_path(path) || !supported(Path::new(path)) {
        return Err("Выберите файл JSON или properties в config игрового профиля.".into());
    }
    directory(root).map_err(file_error)?;
    let mut target = root.join("config");
    directory(&target).map_err(file_error)?;
    let mut segments = path.split('/').peekable();
    while let Some(segment) = segments.next() {
        target.push(segment);
        if segments.peek().is_some() {
            directory(&target).map_err(file_error)?;
        }
    }
    Ok(target)
}

fn backup_file(root: &Path, path: &str, create: bool) -> Result<Option<PathBuf>, String> {
    let folder = root.join(".eekrcraft-studio");
    match directory(&folder) {
        Ok(()) => {}
        Err(error) if error.kind() == io::ErrorKind::NotFound && create => {
            fs::create_dir(&folder).map_err(file_error)?;
            directory(&folder).map_err(file_error)?;
        }
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(file_error(error)),
    }
    let path = folder.join(format!("{}.snapshot", hash(path.as_bytes())));
    match fs::symlink_metadata(&path) {
        Ok(metadata) if link(&metadata) || !metadata.is_file() => {
            Err("Снимок конфигурации должен быть обычным файлом.".into())
        }
        Ok(_) => Ok(Some(path)),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(create.then_some(path)),
        Err(error) => Err(file_error(error)),
    }
}

fn read_text(path: &Path) -> Result<String, String> {
    let metadata = fs::symlink_metadata(path).map_err(file_error)?;
    if !storage::is_inventory_file(path) || metadata.len() > MAX_FILE {
        return Err("Доступны обычные файлы конфигурации размером до 512 КБ.".into());
    }
    let mut data = String::new();
    File::open(path)
        .map_err(file_error)?
        .take(MAX_FILE + 1)
        .read_to_string(&mut data)
        .map_err(file_error)?;
    if data.len() as u64 > MAX_FILE {
        return Err("Размер конфигурации превышает 512 КБ.".into());
    }
    Ok(data)
}

fn write(file: &mut NamedTempFile, data: &[u8]) -> Result<(), String> {
    file.write_all(data).map_err(file_error)?;
    file.as_file().sync_all().map_err(file_error)
}

fn valid_path(path: &str) -> bool {
    path.len() <= 1024
        && path.split('/').all(|segment| {
            let stem = segment
                .split('.')
                .next()
                .unwrap_or_default()
                .trim_end()
                .to_ascii_uppercase();
            !segment.is_empty()
                && segment.len() <= 255
                && !segment.ends_with(['.', ' '])
                && !segment.contains(['\\', ':', '<', '>', '"', '|', '?', '*'])
                && !segment.chars().any(char::is_control)
                && !matches!(
                    stem.as_str(),
                    "CON" | "NUL" | "AUX" | "PRN" | "CONIN$" | "CONOUT$"
                )
                && !["COM", "LPT"].iter().any(|prefix| {
                    stem.strip_prefix(prefix).is_some_and(|digit| {
                        matches!(
                            digit,
                            "0" | "1"
                                | "2"
                                | "3"
                                | "4"
                                | "5"
                                | "6"
                                | "7"
                                | "8"
                                | "9"
                                | "¹"
                                | "²"
                                | "³"
                        )
                    })
                })
        })
}

fn supported(path: &Path) -> bool {
    path.extension()
        .and_then(|value| value.to_str())
        .is_some_and(|value| {
            ["json", "properties"]
                .iter()
                .any(|kind| value.eq_ignore_ascii_case(kind))
        })
}

fn directory(path: &Path) -> io::Result<()> {
    let metadata = fs::symlink_metadata(path)?;
    if !metadata.is_dir() || link(&metadata) {
        return Err(io::Error::other(
            "Ожидалась обычная папка внутри игрового профиля.",
        ));
    }
    Ok(())
}

fn link(metadata: &Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        metadata.file_attributes() & 0x400 != 0
    }
    #[cfg(not(windows))]
    metadata.file_type().is_symlink()
}

fn hash(value: &[u8]) -> String {
    Sha256::digest(value)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

fn file_error(error: io::Error) -> String {
    format!("Не удалось открыть или изменить конфигурацию: {error}")
}

fn validate(path: &Path, source: &str) -> Result<(), String> {
    if source.len() as u64 > MAX_FILE || source.contains('\0') {
        return Err(
            "Размер конфигурации должен быть до 512 КБ. Нулевые символы не поддерживаются.".into(),
        );
    }
    if path
        .extension()
        .is_some_and(|value| value.eq_ignore_ascii_case("json"))
    {
        serde_json::from_str::<serde_json::Value>(source.trim_start_matches('\u{feff}'))
            .map_err(|error| format!("Ошибка JSON: {error}"))?;
        return Ok(());
    }
    let normalized = source.replace("\r\n", "\n").replace('\r', "\n");
    let mut continuation = false;
    let mut logical = String::new();
    for (number, line) in normalized.lines().enumerate() {
        let line = line.trim_start_matches([' ', '\t', '\x0c']);
        if !continuation && (line.starts_with(['#', '!']) || line.is_empty()) {
            continue;
        }
        continuation = line.bytes().rev().take_while(|byte| *byte == b'\\').count() % 2 == 1;
        if continuation {
            logical.push_str(&line[..line.len() - 1]);
            continue;
        }
        logical.push_str(line);
        let mut bytes = logical.bytes();
        while let Some(byte) = bytes.next() {
            if byte == b'\\'
                && bytes.next() == Some(b'u')
                && !(0..4).all(|_| bytes.next().is_some_and(|hex| hex.is_ascii_hexdigit()))
            {
                return Err(format!(
                    "Строка {}: после \\u нужны четыре шестнадцатеричные цифры.",
                    number + 1
                ));
            }
        }
        logical.clear();
    }
    if continuation {
        return Err("Последняя строка properties содержит незавершённое продолжение.".into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_edits_and_restores_the_previous_snapshot() {
        let root = tempfile::tempdir().unwrap();
        let config = root.path().join("config");
        fs::create_dir(&config).unwrap();
        fs::write(config.join("client.json"), "{}").unwrap();
        let old = read(root.path(), "client.json").unwrap();
        assert!(
            edit(
                root.path(),
                "client.json",
                &old.revision,
                Some("{broken".into())
            )
            .is_err()
        );
        let saved = edit(
            root.path(),
            "client.json",
            &old.revision,
            Some("{\"enabled\":true}".into()),
        )
        .unwrap();
        assert_eq!(saved.backup.as_deref(), Some("{}"));
        assert!(edit(root.path(), "client.json", &old.revision, Some("[]".into())).is_err());
        assert_eq!(
            edit(root.path(), "client.json", &saved.revision, None)
                .unwrap()
                .source,
            "{}"
        );
        assert!(read(root.path(), "../config/client.json").is_err());
        assert!(validate(Path::new("client.properties"), "hello=\\u0102").is_ok());
        assert!(validate(Path::new("client.properties"), "hello=\\uXYZ").is_err());
    }
}
