use super::metadata::{self, Version};
use super::transfer::{self, SignalReceiver, Transfer};
use crate::models::{Loader, Profile};
use serde::Deserialize;
use std::collections::BTreeMap;
use std::io::Read;
use std::path::Path;
use std::process::Stdio;
use std::time::Duration;

#[derive(Deserialize)]
struct LoaderEntry {
    loader: LoaderVersion,
}

#[derive(Deserialize)]
struct LoaderVersion {
    version: String,
    #[serde(default)]
    stable: bool,
}

#[derive(Deserialize)]
struct ForgePromotions {
    promos: BTreeMap<String, String>,
}

#[derive(Deserialize)]
struct NeoForgeReleases {
    versions: Vec<String>,
}

pub(super) async fn versions(
    transfer: &Transfer,
    loader: Loader,
    minecraft: &str,
) -> Result<Vec<String>, String> {
    if !metadata::safe_id(minecraft) {
        return Err("Некорректная версия Minecraft.".into());
    }
    let mut versions: Vec<String> =
        match loader {
            Loader::Fabric | Loader::Quilt => {
                let api = if loader == Loader::Fabric {
                    "https://meta.fabricmc.net/v2/versions/loader"
                } else {
                    "https://meta.quiltmc.org/v3/versions/loader"
                };
                let entries: Vec<LoaderEntry> = transfer
                    .metadata_or_empty(&format!("{api}/{minecraft}"))
                    .await?;
                return Ok(entries
                    .into_iter()
                    .map(|entry| entry.loader.version)
                    .collect());
            }
            Loader::Forge => {
                let (_sender, signal) = tokio::sync::watch::channel(transfer::Signal::Continue);
                let metadata = transfer.bytes(
                "https://maven.minecraftforge.net/net/minecraftforge/forge/maven-metadata.xml",
                &signal,
            ).await?;
                let prefix = format!("{minecraft}-");
                let xml = String::from_utf8_lossy(&metadata);
                xml.split("<version>")
                    .skip(1)
                    .filter_map(|item| item.split_once("</version>"))
                    .filter_map(|(version, _)| version.strip_prefix(&prefix))
                    .filter(|version| metadata::safe_id(version))
                    .map(str::to_owned)
                    .collect()
            }
            Loader::NeoForge => {
                let releases: NeoForgeReleases = transfer.metadata(
                "https://maven.neoforged.net/api/maven/versions/releases/net/neoforged/neoforge",
            ).await?;
                let prefix = format!("{}.", neoforge_game_prefix(minecraft));
                releases
                    .versions
                    .into_iter()
                    .filter(|version| version.starts_with(&prefix))
                    .collect()
            }
            Loader::Vanilla | Loader::OptiFine => return Ok(Vec::new()),
        };
    versions.reverse();
    Ok(versions)
}

pub(super) fn automatic(value: &str) -> bool {
    value.is_empty()
        || value.eq_ignore_ascii_case("recommended")
        || value.eq_ignore_ascii_case("latest")
}

fn neoforge_game_prefix(minecraft: &str) -> String {
    minecraft
        .strip_prefix("1.")
        .map(|version| {
            if version.contains('.') {
                version.to_owned()
            } else {
                format!("{version}.0")
            }
        })
        .unwrap_or_else(|| minecraft.to_owned())
}

pub(super) async fn light_profile(
    transfer: &Transfer,
    profile: &Profile,
    shared: &Path,
    signal: &SignalReceiver,
) -> Result<Version, String> {
    let api = match profile.loader {
        Loader::Fabric => "https://meta.fabricmc.net/v2/versions/loader",
        Loader::Quilt => "https://meta.quiltmc.org/v3/versions/loader",
        _ => return Err("Неизвестный загрузчик.".into()),
    };
    let version = &profile.minecraft;
    let requested = &profile.loader_version;
    let loader_version = if automatic(requested) {
        let url = format!("{api}/{version}");
        let versions: Vec<LoaderEntry> = transfer.json(&url, signal).await?;
        let best = versions
            .iter()
            .find(|item| item.loader.stable)
            .or_else(|| {
                versions
                    .iter()
                    .find(|item| !item.loader.version.contains('-'))
            })
            .or_else(|| versions.first())
            .ok_or_else(|| format!("Для Minecraft {version} нет совместимого загрузчика."))?;
        best.loader.version.clone()
    } else {
        requested.clone()
    };
    if !metadata::safe_id(&loader_version) {
        return Err("Выбрана неверная версия загрузчика.".into());
    }
    let url = format!("{api}/{version}/{loader_version}/profile/json");
    let cache = shared.join("loader-profiles").join(format!(
        "{:?}-{version}-{loader_version}.json",
        profile.loader
    ));
    let bytes = match transfer.bytes(&url, signal).await {
        Ok(bytes) => {
            let loaded = parse_profile(&bytes, version)?;
            write_cache(&cache, &bytes).await?;
            return Ok(loaded);
        }
        Err(error) if error == transfer::CANCELLED => return Err(error),
        Err(error) => tokio::fs::read(&cache).await.map_err(|_| error)?,
    };
    parse_profile(&bytes, version)
}

fn parse_profile(bytes: &[u8], base: &str) -> Result<Version, String> {
    let version: Version = serde_json::from_slice(bytes)
        .map_err(|error| format!("Некорректный профиль загрузчика: {error}"))?;
    if version.inherits_from.as_deref() != Some(base)
        || !metadata::safe_id(&version.id)
        || version.main_class.is_empty()
    {
        return Err("Загрузчик вернул профиль другой версии Minecraft.".into());
    }
    Ok(version)
}

async fn write_cache(path: &Path, bytes: &[u8]) -> Result<(), String> {
    let path = path.to_owned();
    let bytes = bytes.to_owned();
    let parent = path
        .parent()
        .ok_or_else(|| "Папка загрузчиков недоступна.".to_owned())?;
    transfer::ensure_directory(parent).await?;
    tokio::task::spawn_blocking(move || {
        use std::io::Write;
        let mut file = tempfile::NamedTempFile::new_in(path.parent().unwrap())
            .map_err(transfer::file_error)?;
        file.write_all(&bytes).map_err(transfer::file_error)?;
        file.persist(path)
            .map_err(|error| transfer::file_error(error.error))?;
        Ok(())
    })
    .await
    .map_err(|error| error.to_string())?
}

#[derive(Deserialize)]
struct InstallerProfile {
    minecraft: String,
    version: String,
    json: String,
}

pub(super) async fn heavy_profile(
    transfer: &Transfer,
    profile: &Profile,
    shared: &Path,
    java: &str,
    signal: &SignalReceiver,
    emit_log: &(impl Fn(String) + Sync),
) -> Result<Version, String> {
    let (version, coordinate, repository) = installer_spec(transfer, profile, signal).await?;
    let cache = shared.join("loader-installers");
    transfer::ensure_directory(&cache).await?;
    let cached = cache.join(format!("{:?}-{version}.json", profile.loader));
    if let Ok(bytes) = tokio::fs::read(&cached).await
        && let Ok(parsed) = parse_profile(&bytes, &profile.minecraft)
        && shared
            .join("versions")
            .join(&parsed.id)
            .join(format!("{}.json", parsed.id))
            .is_file()
        && generated_libraries_valid(&parsed, &shared.join("libraries"), signal).await?
    {
        return Ok(parsed);
    }
    let installer = metadata::maven_download(&coordinate, Some(repository))?;
    let file = metadata::destination(&cache, &installer)?;
    installer.install(transfer, &file, signal).await?;
    let finder = file.clone();
    let base = profile.minecraft.clone();
    let profile_bytes = tokio::task::spawn_blocking(move || read_installer(&finder, &base))
        .await
        .map_err(|error| error.to_string())??;
    let expected = parse_profile(&profile_bytes, &profile.minecraft)?;
    let launcher_profiles = shared.join("launcher_profiles.json");
    if !launcher_profiles.exists() {
        write_cache(
            &launcher_profiles,
            br#"{"profiles":{},"settings":{},"version":3}"#,
        )
        .await?;
    }
    let mut command = installer_command(java, &file, shared);
    command.arg("--help");
    let help = tokio::time::timeout(Duration::from_secs(10), command.output())
        .await
        .map_err(|_| "Установщик загрузчика не ответил на проверку.".to_owned())?
        .map_err(transfer::file_error)?;
    let help = String::from_utf8_lossy(&help.stdout);
    let flag = if help.contains("--installClient") {
        "--installClient"
    } else if help.contains("--install-client") {
        "--install-client"
    } else {
        return Err(
            "Эта версия официального установщика не поддерживает установку клиента из команды."
                .into(),
        );
    };
    let mut installer = installer_command(java, &file, shared);
    installer.arg(flag).arg(shared);
    let mut cancel = signal.clone();
    let output = tokio::select! {
        _ = transfer::interrupted(&mut cancel) => return Err(transfer::CANCELLED.into()),
        output = tokio::time::timeout(Duration::from_secs(15 * 60), installer.output()) => output
            .map_err(|_| "Истекло время установки загрузчика.".to_owned())?
            .map_err(transfer::file_error)?,
    };
    for line in String::from_utf8_lossy(&output.stdout)
        .lines()
        .chain(String::from_utf8_lossy(&output.stderr).lines())
        .take(200)
    {
        emit_log(line.to_owned());
    }
    if !output.status.success() {
        return Err(format!(
            "Официальный установщик загрузчика завершился с кодом {}.",
            output.status
        ));
    }
    let installed = shared
        .join("versions")
        .join(&expected.id)
        .join(format!("{}.json", expected.id));
    let actual_bytes = tokio::fs::read(&installed)
        .await
        .map_err(|_| "Официальный установщик не создал профиль загрузчика.".to_owned())?;
    let actual = parse_profile(&actual_bytes, &profile.minecraft)?;
    if actual.id != expected.id || actual.main_class != expected.main_class {
        return Err("Результат установки не соответствует метаданным загрузчика.".into());
    }
    write_cache(&cached, &actual_bytes).await?;
    Ok(actual)
}

async fn generated_libraries_valid(
    version: &Version,
    library_root: &Path,
    signal: &SignalReceiver,
) -> Result<bool, String> {
    for library in &version.libraries {
        if let Some(artifact) = library.artifact()?
            && artifact.url.is_empty()
            && !artifact
                .verify_generated(&metadata::destination(library_root, &artifact)?, signal)
                .await?
        {
            return Ok(false);
        }
    }
    Ok(true)
}

fn installer_command(java: &str, installer: &Path, directory: &Path) -> tokio::process::Command {
    let mut command = tokio::process::Command::new(java);
    command
        .args(["-Djava.awt.headless=true", "-jar"])
        .arg(installer)
        .current_dir(directory)
        .stdin(Stdio::null())
        .kill_on_drop(true);
    #[cfg(windows)]
    command.creation_flags(0x0800_0000);
    command
}

fn read_installer(path: &Path, minecraft: &str) -> Result<Vec<u8>, String> {
    let file = std::fs::File::open(path).map_err(transfer::file_error)?;
    let mut archive = zip::ZipArchive::new(file).map_err(|error| error.to_string())?;
    let spec: InstallerProfile = {
        let entry = archive
            .by_name("install_profile.json")
            .map_err(|error| error.to_string())?;
        serde_json::from_reader(entry.take(4 * 1024 * 1024)).map_err(|_| {
            "Эта версия загрузчика использует неподдерживаемый установщик.".to_owned()
        })?
    };
    if spec.minecraft != minecraft || !metadata::safe_id(&spec.version) {
        return Err("Этот установщик предназначен для другой версии Minecraft.".into());
    }
    let entry = archive
        .by_name(spec.json.trim_start_matches('/'))
        .map_err(|error| error.to_string())?;
    let mut bytes = Vec::new();
    entry
        .take(4 * 1024 * 1024)
        .read_to_end(&mut bytes)
        .map_err(transfer::file_error)?;
    Ok(bytes)
}

async fn installer_spec(
    transfer: &Transfer,
    profile: &Profile,
    signal: &SignalReceiver,
) -> Result<(String, String, &'static str), String> {
    let minecraft = &profile.minecraft;
    let requested = &profile.loader_version;
    match profile.loader {
        Loader::Forge => {
            let version = if automatic(requested) {
                let promotions: ForgePromotions = transfer
                    .json("https://files.minecraftforge.net/net/minecraftforge/forge/promotions_slim.json", signal)
                    .await?;
                promotions
                    .promos
                    .get(&format!("{minecraft}-recommended"))
                    .or_else(|| promotions.promos.get(&format!("{minecraft}-latest")))
                    .cloned()
                    .ok_or_else(|| {
                        "Для этой версии Minecraft отсутствует установка Forge.".to_owned()
                    })?
            } else {
                requested
                    .strip_prefix(&format!("{minecraft}-"))
                    .unwrap_or(requested)
                    .to_owned()
            };
            if !metadata::safe_id(&version) {
                return Err("Некорректная версия Forge.".into());
            }
            let coordinate = format!("net.minecraftforge:forge:{minecraft}-{version}:installer");
            Ok((
                format!("{minecraft}-{version}"),
                coordinate,
                "https://maven.minecraftforge.net/",
            ))
        }
        Loader::NeoForge => {
            let prefix = neoforge_game_prefix(minecraft);
            let version = if automatic(requested) {
                let releases: NeoForgeReleases = transfer
                    .json("https://maven.neoforged.net/api/maven/versions/releases/net/neoforged/neoforge", signal)
                    .await?;
                let prefix = format!("{prefix}.");
                let mut compatible = releases
                    .versions
                    .iter()
                    .rev()
                    .filter(|version| version.starts_with(&prefix));
                compatible
                    .clone()
                    .find(|version| !version.contains('-'))
                    .or_else(|| compatible.next())
                    .cloned()
                    .ok_or_else(|| {
                        "Для этой версии Minecraft отсутствует установка NeoForge.".to_owned()
                    })?
            } else {
                requested.clone()
            };
            if !metadata::safe_id(&version) {
                return Err("Некорректная версия NeoForge.".into());
            }
            let coordinate = format!("net.neoforged:neoforge:{version}:installer");
            Ok((version, coordinate, "https://maven.neoforged.net/releases/"))
        }
        _ => Err("Неизвестный загрузчик.".into()),
    }
}
