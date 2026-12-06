use crate::{
    commands::chosen_path,
    models::{AppState, Loader, Profile, ProfileIcon},
    services::{core::Core, storage},
};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use std::{
    collections::{BTreeMap, HashSet},
    fs::{self, File, Metadata},
    io::{self, Read},
    path::{Path, PathBuf},
};
use tauri::{Emitter, State, WebviewWindow};
use tauri_plugin_dialog::DialogExt;
use tokio::sync::oneshot;

const PROFILE_JSON_LIMIT: u64 = 4 * 1024 * 1024;
const FILE_LIMIT: usize = 100_000;
const SCAN_LIMIT: usize = 128;
const GROUPS: &[(&str, &str)] = &[
    ("mods", "Моды"),
    ("saves", "Миры"),
    ("resourcepacks", "Ресурспаки"),
    ("shaderpacks", "Шейдеры"),
    ("config", "Конфигурации"),
    ("defaultconfigs", "Конфигурации миров"),
    ("options.txt", "Настройки Minecraft"),
];

#[derive(Clone, Debug, Deserialize, Eq, Hash, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MigrationSource {
    path: PathBuf,
    profile_id: Option<String>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MigrationPreview {
    source: MigrationSource,
    origin: &'static str,
    name: String,
    minecraft: String,
    loader: Loader,
    loader_version: String,
    files: usize,
    bytes: u64,
    groups: Vec<MigrationGroup>,
}

#[derive(Serialize)]
pub struct MigrationGroup {
    id: &'static str,
    label: &'static str,
    files: usize,
    bytes: u64,
}

struct Installation {
    source: MigrationSource,
    origin: &'static str,
    game: PathBuf,
    profile: Profile,
}

struct GameFile {
    relative: PathBuf,
    bytes: u64,
}

#[derive(Deserialize)]
struct MmcPack {
    components: Vec<MmcComponent>,
}

#[derive(Deserialize)]
struct MmcComponent {
    uid: String,
    #[serde(default)]
    version: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct OfficialLauncher {
    profiles: BTreeMap<String, OfficialProfile>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct OfficialProfile {
    #[serde(default)]
    name: String,
    #[serde(default)]
    last_version_id: String,
    game_dir: Option<PathBuf>,
    icon: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct LocalVersion {
    inherits_from: Option<String>,
    #[serde(rename = "type", default)]
    kind: String,
    #[serde(default)]
    release_time: String,
    #[serde(default)]
    libraries: Vec<SimpleLibrary>,
}

#[derive(Deserialize)]
struct SimpleLibrary {
    name: String,
}

#[tauri::command]
pub async fn migration_pick(
    window: WebviewWindow,
) -> Result<Option<Vec<MigrationPreview>>, String> {
    let (sender, receiver) = oneshot::channel();
    window
        .dialog()
        .file()
        .set_parent(&window)
        .set_title("Выберите папку другого лаунчера или сборки")
        .pick_folder(move |path| {
            let _ = sender.send(path);
        });
    let Some(path) = chosen_path(receiver).await? else {
        return Ok(None);
    };
    tokio::task::spawn_blocking(move || {
        let items = inspect_directory(&path)?;
        if items.is_empty() {
            return Err("В этой папке не найдены поддерживаемые профили Minecraft.".into());
        }
        items
            .iter()
            .map(Installation::preview)
            .collect::<Result<Vec<_>, _>>()
            .map(Some)
    })
    .await
    .map_err(io_error)?
}

#[tauri::command]
pub async fn migration_discover() -> Result<Vec<MigrationPreview>, String> {
    tokio::task::spawn_blocking(move || {
        let mut sources = HashSet::new();
        let mut result = Vec::new();
        for root in known_directories() {
            if let Ok(installations) = inspect_directory(&root) {
                for installation in installations {
                    if sources.insert(installation.source.clone())
                        && let Ok(item) = installation.preview()
                    {
                        result.push(item);
                    }
                }
            }
        }
        result.sort_by_cached_key(|entry| entry.name.to_lowercase());
        Ok(result)
    })
    .await
    .map_err(io_error)?
}

#[tauri::command]
pub async fn migration_import(
    window: WebviewWindow,
    core: State<'_, Core>,
    source: MigrationSource,
) -> Result<AppState, String> {
    let profiles = core.state().await?.settings.paths.profiles;
    let (profile, staged) = tokio::task::spawn_blocking(move || {
        let installation = inspect_directory(&source.path)?
            .into_iter()
            .find(|installation| installation.source == source)
            .ok_or_else(|| {
                "Выбранный профиль исчез или изменился. Откройте папку заново.".to_owned()
            })?;
        stage_installation(installation, &profiles)
    })
    .await
    .map_err(io_error)??;
    let state = core.import_local_installation(profile, staged).await?;
    let _ = window.emit("launcher-state-changed", &state);
    Ok(state)
}

fn stage_installation(
    installation: Installation,
    profiles: &Path,
) -> Result<(Profile, tempfile::TempDir), String> {
    let profiles = storage::prepare_directory(profiles)?;
    let staged = tempfile::Builder::new()
        .prefix("migration-")
        .tempdir_in(profiles)
        .map_err(io_error)?;
    let (files, _) = inventory(&installation.game)?;
    for item in files {
        copy_file(&installation.game, staged.path(), &item)?;
    }
    Ok((installation.profile, staged))
}

impl Installation {
    fn preview(&self) -> Result<MigrationPreview, String> {
        let (files, groups) = inventory(&self.game)?;
        Ok(MigrationPreview {
            source: self.source.clone(),
            origin: self.origin,
            name: self.profile.name.clone(),
            minecraft: self.profile.minecraft.clone(),
            loader: self.profile.loader,
            loader_version: self.profile.loader_version.clone(),
            files: files.len(),
            bytes: groups
                .iter()
                .fold(0u64, |total, group| total.saturating_add(group.bytes)),
            groups,
        })
    }
}

fn inspect_directory(path: &Path) -> Result<Vec<Installation>, String> {
    let root = checked_directory(path)?;
    if let Some(installation) = mmc_installation(&root)? {
        return Ok(vec![installation]);
    }
    let official = official_installations(&root)?;
    if !official.is_empty() {
        return Ok(official);
    }
    let instances = root.join("instances");
    let collection = checked_directory(&instances).unwrap_or(root);
    let mut result = Vec::new();
    for item in fs::read_dir(&collection)
        .map_err(io_error)?
        .take(SCAN_LIMIT)
        .flatten()
    {
        if let Ok(folder) = checked_directory(&item.path())
            && let Ok(Some(installation)) = mmc_installation(&folder)
        {
            result.push(installation);
        }
    }
    Ok(result)
}

fn mmc_installation(root: &Path) -> Result<Option<Installation>, String> {
    let Some(pack) = read_json::<MmcPack>(&root.join("mmc-pack.json"))? else {
        return Ok(None);
    };
    let game = [root.join(".minecraft"), root.join("minecraft")]
        .into_iter()
        .find_map(|path| checked_directory(&path).ok())
        .filter(|path| path.starts_with(root))
        .ok_or_else(|| "В сборке Prism/MultiMC отсутствует локальная папка игры.".to_owned())?;
    let minecraft = pack
        .components
        .iter()
        .find(|component| component.uid == "net.minecraft")
        .map(|component| component.version.clone())
        .filter(|version| valid_id(version))
        .ok_or_else(|| "В сборке Prism/MultiMC не указана версия Minecraft.".to_owned())?;
    let (loader, loader_version) = pack
        .components
        .iter()
        .find_map(|component| {
            let loader = match component.uid.as_str() {
                "net.fabricmc.fabric-loader" => Loader::Fabric,
                "org.quiltmc.quilt-loader" => Loader::Quilt,
                "net.minecraftforge" => Loader::Forge,
                "net.neoforged" | "net.neoforged.neoforge" => Loader::NeoForge,
                "optifine.OptiFine" | "net.optifine" => Loader::OptiFine,
                _ => return None,
            };
            Some((loader, normalized_loader_version(&component.version)))
        })
        .unwrap_or_else(|| (Loader::Vanilla, String::new()));
    let config = read_text(&root.join("instance.cfg"))?.unwrap_or_default();
    let origin = if root
        .to_string_lossy()
        .to_lowercase()
        .contains("prismlauncher")
    {
        "Prism Launcher"
    } else if root.to_string_lossy().to_lowercase().contains("multimc") {
        "MultiMC"
    } else {
        "Prism Launcher / MultiMC"
    };
    let profile = Profile {
        minecraft,
        loader,
        loader_version,
        icon: preset_icon(config_value(&config, "iconKey")),
        name: name_or_folder(config_value(&config, "name").unwrap_or_default(), root),
        source: Some(origin.into()),
        ..Profile::default()
    };
    Ok(Some(Installation {
        source: source(root, None),
        game,
        profile,
        origin,
    }))
}

fn official_installations(root: &Path) -> Result<Vec<Installation>, String> {
    let mut result = Vec::new();
    let mut ids = HashSet::new();
    const ORIGIN: &str = "Minecraft Launcher";
    for index in [
        "launcher_profiles.json",
        "launcher_profiles_microsoft_store.json",
    ] {
        let Some(launcher) = read_json::<OfficialLauncher>(&root.join(index))? else {
            continue;
        };
        for (id, entry) in launcher.profiles.into_iter().take(SCAN_LIMIT) {
            if !valid_id(&id) || !ids.insert(id.clone()) {
                continue;
            }
            let game = if let Some(folder) = entry.game_dir {
                let path = if folder.is_absolute() {
                    folder
                } else {
                    root.join(folder)
                };
                if !path.starts_with(root) {
                    continue;
                }
                let Ok(game) = checked_directory(&path) else {
                    continue;
                };
                if !game.starts_with(root) {
                    continue;
                }
                game
            } else {
                root.to_owned()
            };
            let last = match entry.last_version_id.as_str() {
                "latest-release" => newest_version(root, "release"),
                "latest-snapshot" => newest_version(root, "snapshot"),
                version if valid_id(version) => Some(version.to_owned()),
                _ => None,
            };
            let Some(version) = last else { continue };
            let Some((minecraft, loader, loader_version)) = official_version(root, &version)?
            else {
                continue;
            };
            let profile = Profile {
                minecraft,
                loader,
                loader_version,
                icon: preset_icon(entry.icon.as_deref()),
                name: name_or_folder(&entry.name, &game),
                source: Some(ORIGIN.into()),
                ..Profile::default()
            };
            result.push(Installation {
                source: source(root, Some(id)),
                game,
                profile,
                origin: ORIGIN,
            });
        }
    }
    Ok(result)
}

fn newest_version(root: &Path, kind: &str) -> Option<String> {
    let versions = checked_directory(&root.join("versions")).ok()?;
    fs::read_dir(versions)
        .ok()?
        .take(SCAN_LIMIT)
        .flatten()
        .filter_map(|folder| {
            let id = folder.file_name().to_str()?.to_owned();
            if !valid_id(&id) {
                return None;
            }
            let info = read_json::<LocalVersion>(&local_version_path(root, &id)).ok()??;
            (info.kind == kind && info.inherits_from.is_none()).then_some((info.release_time, id))
        })
        .max()
        .map(|(_, version)| version)
}

fn official_version(root: &Path, id: &str) -> Result<Option<(String, Loader, String)>, String> {
    let metadata = read_json::<LocalVersion>(&local_version_path(root, id))?;
    if let Some(metadata) = metadata
        && let Some(base) = metadata.inherits_from.filter(|version| valid_id(version))
    {
        return Ok(metadata.libraries.iter().find_map(|library| {
            let (loader, artifact) = [
                (Loader::Fabric, "net.fabricmc:fabric-loader:"),
                (Loader::Forge, "net.minecraftforge:forge:"),
                (Loader::NeoForge, "net.neoforged:neoforge:"),
                (Loader::Quilt, "org.quiltmc:quilt-loader:"),
                (Loader::OptiFine, "optifine:OptiFine:"),
            ]
            .into_iter()
            .find(|(_, prefix)| library.name.starts_with(prefix))?;
            let raw = library.name.strip_prefix(artifact)?.split(':').next()?;
            let version = if loader == Loader::Forge {
                raw.strip_prefix(&format!("{base}-")).unwrap_or(raw)
            } else {
                raw
            };
            Some((base.clone(), loader, normalized_loader_version(version)))
        }));
    }
    Ok(Some((id.to_owned(), Loader::Vanilla, String::new())))
}

fn local_version_path(root: &Path, id: &str) -> PathBuf {
    root.join("versions").join(id).join(format!("{id}.json"))
}

fn source(root: &Path, profile_id: Option<String>) -> MigrationSource {
    MigrationSource {
        path: root.to_owned(),
        profile_id,
    }
}

fn config_value<'a>(text: &'a str, key: &str) -> Option<&'a str> {
    text.lines()
        .filter_map(|line| line.split_once('='))
        .find_map(|(name, value)| (name.trim() == key).then_some(value.trim()))
}

fn preset_icon(icon: Option<&str>) -> ProfileIcon {
    match icon.unwrap_or_default().to_ascii_lowercase().as_str() {
        "grass" | "oak" | "sapling" => ProfileIcon::Trees,
        "fire" | "flame" | "lava" => ProfileIcon::Flame,
        "compass" => ProfileIcon::Compass,
        "diamond" | "emerald" => ProfileIcon::Sparkles,
        "mountain" | "stone" => ProfileIcon::Mountain,
        _ => ProfileIcon::Box,
    }
}

fn name_or_folder(name: &str, root: &Path) -> String {
    let cleaned: String = name
        .trim()
        .chars()
        .filter(|ch| !ch.is_control())
        .take(36)
        .collect();
    if cleaned.chars().count() >= 2 {
        return cleaned;
    }
    root.file_name()
        .and_then(|part| part.to_str())
        .filter(|part| part.chars().count() >= 2)
        .map(|part| {
            part.chars()
                .filter(|ch| !ch.is_control())
                .take(36)
                .collect()
        })
        .unwrap_or_else(|| "Импортированный профиль".into())
}

fn normalized_loader_version(version: &str) -> String {
    if valid_id(version) {
        version.into()
    } else {
        "recommended".into()
    }
}

fn valid_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 48
        && !id.starts_with('.')
        && !id.ends_with('.')
        && id
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b'+'))
}

fn read_json<T: DeserializeOwned>(path: &Path) -> Result<Option<T>, String> {
    read_text(path)?
        .map(|text| {
            serde_json::from_str(&text).map_err(|error| {
                format!(
                    "Неверный формат «{}»: {error}",
                    path.file_name().unwrap_or_default().to_string_lossy()
                )
            })
        })
        .transpose()
}

fn read_text(path: &Path) -> Result<Option<String>, String> {
    let metadata = match fs::symlink_metadata(path) {
        Ok(metadata) => metadata,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(io_error(error)),
    };
    if !metadata.is_file() || is_link(&metadata) || metadata.len() > PROFILE_JSON_LIMIT {
        return Err("Файл профиля недоступен или превышает допустимый размер.".into());
    }
    checked_directory(
        path.parent()
            .ok_or_else(|| "Папка профиля недоступна.".to_owned())?,
    )?;
    let mut text = String::new();
    File::open(path)
        .map_err(io_error)?
        .take(PROFILE_JSON_LIMIT + 1)
        .read_to_string(&mut text)
        .map_err(io_error)?;
    if text.len() as u64 > PROFILE_JSON_LIMIT {
        return Err("Файл профиля слишком велик.".into());
    }
    Ok(Some(text.trim_start_matches('\u{feff}').to_owned()))
}

fn inventory(game: &Path) -> Result<(Vec<GameFile>, Vec<MigrationGroup>), String> {
    let mut entries = Vec::new();
    let mut groups = Vec::new();
    for &(id, label) in GROUPS {
        let start = entries.len();
        scan_game_files(game, Path::new(id), id, 0, &mut entries)?;
        let selected = &entries[start..];
        if !selected.is_empty() {
            groups.push(MigrationGroup {
                id,
                label,
                files: selected.len(),
                bytes: selected
                    .iter()
                    .fold(0u64, |total, item| total.saturating_add(item.bytes)),
            });
        }
    }
    Ok((entries, groups))
}

fn scan_game_files(
    game: &Path,
    relative: &Path,
    group: &str,
    depth: usize,
    entries: &mut Vec<GameFile>,
) -> Result<(), String> {
    if depth > 24 || entries.len() >= FILE_LIMIT {
        return Err(
            "Папка сборки слишком большая для безопасного предварительного просмотра.".into(),
        );
    }
    if !safe_game_name(
        relative
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .as_ref(),
    ) {
        return Ok(());
    }
    let path = game.join(relative);
    let metadata = match fs::symlink_metadata(&path) {
        Ok(metadata) => metadata,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(()),
        Err(error) => return Err(io_error(error)),
    };
    if is_link(&metadata) {
        return Ok(());
    }
    if depth == 0
        && ((group == "options.txt" && !metadata.is_file())
            || (group != "options.txt" && !metadata.is_dir()))
    {
        return Ok(());
    }
    if metadata.is_dir() && group != "options.txt" {
        for child in fs::read_dir(path).map_err(io_error)? {
            let child = child.map_err(io_error)?;
            scan_game_files(
                game,
                &relative.join(child.file_name()),
                group,
                depth + 1,
                entries,
            )?;
        }
    } else if metadata.is_file()
        && (group != "mods"
            || path
                .extension()
                .is_some_and(|extension| extension.eq_ignore_ascii_case("jar")))
    {
        entries.push(GameFile {
            relative: relative.to_owned(),
            bytes: metadata.len(),
        });
    }
    Ok(())
}

fn safe_game_name(name: &str) -> bool {
    let name = name.to_ascii_lowercase();
    !(name.starts_with('.')
        || name.contains(':')
        || name.chars().any(char::is_control)
        || ["token", "credential", "secret", "authenticator"]
            .iter()
            .any(|fragment| name.contains(fragment))
        || matches!(
            name.as_str(),
            "accounts.json"
                | "account.json"
                | "launcher_accounts.json"
                | "session.lock"
                | "usercache.json"
        )
        || matches!(
            Path::new(&name).extension().and_then(|ext| ext.to_str()),
            Some("exe" | "bat" | "cmd" | "ps1" | "sh" | "pem" | "key")
        ))
}

fn copy_file(game: &Path, staged: &Path, entry: &GameFile) -> Result<(), String> {
    let source = game.join(&entry.relative);
    checked_directory(
        source
            .parent()
            .ok_or_else(|| "Папка файла недоступна.".to_owned())?,
    )?;
    if !storage::canonical_path(&source)
        .map_err(io_error)?
        .starts_with(game)
    {
        return Err("Файл находится вне исходного игрового профиля.".into());
    }
    let metadata = fs::symlink_metadata(&source).map_err(io_error)?;
    if !metadata.is_file() || is_link(&metadata) || metadata.len() != entry.bytes {
        return Err("Файлы исходного профиля изменились во время импорта.".into());
    }
    let destination = staged.join(&entry.relative);
    storage::validate_absolute_path(&destination)?;
    fs::create_dir_all(destination.parent().unwrap()).map_err(io_error)?;
    let mut input = File::open(&source)
        .map_err(io_error)?
        .take(entry.bytes.saturating_add(1));
    let mut output = File::create_new(destination).map_err(io_error)?;
    let copied = io::copy(&mut input, &mut output).map_err(io_error)?;
    let latest = fs::symlink_metadata(&source).map_err(io_error)?;
    if copied != entry.bytes || latest.modified().ok() != metadata.modified().ok() {
        return Err("Файлы исходного профиля изменились во время импорта.".into());
    }
    Ok(())
}

fn checked_directory(path: &Path) -> Result<PathBuf, String> {
    storage::validate_absolute_path(path)?;
    for directory in path.ancestors().filter(|directory| directory.is_absolute()) {
        let info = fs::symlink_metadata(directory).map_err(io_error)?;
        if !info.is_dir() || is_link(&info) {
            return Err("Папки со ссылками и переадресацией не импортируются.".into());
        }
    }
    storage::canonical_path(path).map_err(io_error)
}

fn is_link(info: &Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        info.file_attributes() & 0x400 != 0
    }
    #[cfg(not(windows))]
    info.is_symlink()
}

fn known_directories() -> Vec<PathBuf> {
    #[cfg(windows)]
    let paths = std::env::var_os("APPDATA")
        .map(PathBuf::from)
        .into_iter()
        .flat_map(|base| {
            [
                base.join("PrismLauncher").join("instances"),
                base.join("MultiMC").join("instances"),
                base.join(".minecraft"),
            ]
        })
        .collect();
    #[cfg(target_os = "macos")]
    let paths = std::env::var_os("HOME")
        .map(PathBuf::from)
        .into_iter()
        .flat_map(|base| {
            let data = base.join("Library").join("Application Support");
            [
                data.join("PrismLauncher").join("instances"),
                data.join("MultiMC").join("instances"),
                data.join("minecraft"),
            ]
        })
        .collect();
    #[cfg(all(not(windows), not(target_os = "macos")))]
    let paths = std::env::var_os("HOME")
        .map(PathBuf::from)
        .into_iter()
        .flat_map(|base| {
            let share = std::env::var_os("XDG_DATA_HOME")
                .map(PathBuf::from)
                .unwrap_or_else(|| base.join(".local/share"));
            [
                share.join("PrismLauncher/instances"),
                share.join("MultiMC/instances"),
                base.join(".minecraft"),
                base.join(".var/app/org.prismlauncher.PrismLauncher/data/PrismLauncher/instances"),
            ]
        })
        .collect();
    paths
}

fn io_error(value: impl std::fmt::Display) -> String {
    format!("Импорт профиля: {value}")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write(path: &Path, contents: impl AsRef<[u8]>) {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, contents).unwrap();
    }

    #[test]
    fn prism_and_multimc_import_only_supported_game_files() {
        let directory = tempfile::tempdir().unwrap();
        let root = directory.path().join("PrismLauncher/instances/Example");
        write(
            &root.join("mmc-pack.json"),
            br#"{
            "components":[{"uid":"net.minecraft","version":"1.21.1"},
            {"uid":"net.fabricmc.fabric-loader","version":"0.16.14"}]
        }"#,
        );
        write(
            &root.join("instance.cfg"),
            b"name=My Example\niconKey=grass\nPreLaunchCommand=ignored",
        );
        let game = root.join(".minecraft");
        write(&game.join("saves/Example/level.dat"), b"map");
        write(&game.join("mods/project.jar"), b"mod");
        write(&game.join("mods/disabled.jar.disabled"), b"ignored");
        write(&game.join("config/mod-config.toml"), b"ok");
        write(&game.join("config/client-secret.txt"), b"ignored");
        write(&game.join("config/accounts.json"), b"ignored");
        write(&game.join("launcher_accounts.json"), b"ignored");
        write(&game.join("logs/latest.log"), b"ignored");
        let found = inspect_directory(&root).unwrap().pop().unwrap();
        assert_eq!(found.profile.name, "My Example");
        assert_eq!(found.profile.loader, Loader::Fabric);
        assert_eq!(found.profile.loader_version, "0.16.14");
        assert_eq!(found.profile.icon, ProfileIcon::Trees);
        assert_eq!(found.preview().unwrap().bytes, 8);
        let (_, staged) = stage_installation(found, &directory.path().join("profiles")).unwrap();
        assert!(staged.path().join("saves/Example/level.dat").is_file());
        assert!(!staged.path().join("config/accounts.json").exists());
        assert!(!staged.path().join("config/client-secret.txt").exists());
        assert!(!staged.path().join("launcher_accounts.json").exists());
        assert!(game.join("saves/Example/level.dat").is_file());
    }

    #[test]
    fn official_import_resolves_loader_and_skips_an_external_folder() {
        let temporary = tempfile::tempdir().unwrap();
        let root = temporary.path().join(".minecraft");
        let external = temporary.path().join("Outside");
        fs::create_dir_all(&external).unwrap();
        write(&root.join("mods/foo.jar"), b"trusted");
        write(
            &root.join("launcher_profiles.json"),
            serde_json::to_vec(&serde_json::json!({
                "profiles": {
                    "local": {"name": "Modded World", "lastVersionId": "1.20.1-forge-47.3.0"},
                    "outside": {"name": "External", "lastVersionId": "1.20.1", "gameDir": external}
                },
                "authenticationDatabase": {"unused": {"accessToken": "ignored"}}
            }))
            .unwrap(),
        );
        write(
            &local_version_path(&root, "1.20.1-forge-47.3.0"),
            br#"{
            "inheritsFrom":"1.20.1",
            "libraries":[{"name":"net.minecraftforge:forge:1.20.1-47.3.0"}]
        }"#,
        );
        let found = inspect_directory(&root).unwrap();
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].profile.loader, Loader::Forge);
        assert_eq!(found[0].profile.minecraft, "1.20.1");
        assert_eq!(found[0].profile.loader_version, "47.3.0");
        assert!(found[0].profile.account_id.is_none());
    }
}
