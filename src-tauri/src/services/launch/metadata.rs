use super::transfer::{self, Hash, SignalReceiver, Transfer};
use regex::Regex;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};

pub(super) const VERSION_MANIFEST: &str =
    "https://piston-meta.mojang.com/mc/game/version_manifest_v2.json";
const LIBRARIES: &str = "https://libraries.minecraft.net/";

#[derive(Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MinecraftVersions {
    pub latest: LatestVersions,
    pub versions: Vec<MinecraftVersion>,
}

#[derive(Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LatestVersions {
    pub release: String,
    pub snapshot: String,
}

#[derive(Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MinecraftVersion {
    pub id: String,
    #[serde(rename = "type")]
    pub kind: String,
    pub release_time: String,
    pub(super) url: String,
    pub(super) sha1: String,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub(super) struct Version {
    pub id: String,
    #[serde(rename = "type")]
    pub kind: String,
    pub inherits_from: Option<String>,
    pub main_class: String,
    pub arguments: Option<Arguments>,
    pub minecraft_arguments: Option<String>,
    pub downloads: HashMap<String, Download>,
    pub asset_index: Option<AssetIndexSource>,
    pub libraries: Vec<Library>,
    pub java_version: Option<JavaVersion>,
    pub logging: Option<Logging>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct JavaVersion {
    pub major_version: u16,
}

#[derive(Clone, Debug, Deserialize)]
pub(super) struct Logging {
    pub client: Option<ClientLogging>,
}

#[derive(Clone, Debug, Deserialize)]
pub(super) struct ClientLogging {
    pub argument: String,
    pub file: LogConfigSource,
}

#[derive(Clone, Debug, Deserialize)]
pub(super) struct LogConfigSource {
    pub id: String,
    #[serde(flatten)]
    pub source: Download,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default, rename_all = "kebab-case")]
pub(super) struct Arguments {
    pub jvm: Vec<Argument>,
    pub game: Vec<Argument>,
    pub default_user_jvm: Vec<Argument>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(untagged)]
pub(super) enum Argument {
    Text(String),
    Conditional {
        #[serde(default)]
        rules: Vec<Rule>,
        value: ArgumentValue,
    },
}

#[derive(Clone, Debug, Deserialize)]
#[serde(untagged)]
pub(super) enum ArgumentValue {
    Text(String),
    List(Vec<String>),
}

#[derive(Clone, Debug, Deserialize)]
pub(super) struct Rule {
    action: String,
    os: Option<OsRule>,
    #[serde(default)]
    features: HashMap<String, bool>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct OsRule {
    name: Option<String>,
    arch: Option<String>,
    version: Option<String>,
    version_range: Option<VersionRange>,
}

#[derive(Clone, Debug, Deserialize)]
struct VersionRange {
    min: Option<String>,
    max: Option<String>,
}

#[derive(Clone, Debug)]
pub(super) struct Platform {
    pub name: &'static str,
    pub architecture: &'static str,
    pub bits: &'static str,
    os_version: String,
    pub resolution: bool,
}

impl Platform {
    pub fn current(architecture: Option<&str>, resolution: bool) -> Self {
        let name = match std::env::consts::OS {
            "macos" => "osx",
            name => name,
        };
        let architecture = match architecture.unwrap_or(std::env::consts::ARCH) {
            "x86_64" | "amd64" => "x86_64",
            "aarch64" | "arm64" => "arm64",
            "x86" => "x86",
            _ => std::env::consts::ARCH,
        };
        Self {
            name,
            architecture,
            bits: if architecture == "x86" || cfg!(target_pointer_width = "32") {
                "32"
            } else {
                "64"
            },
            os_version: sysinfo::System::kernel_version().unwrap_or_default(),
            resolution,
        }
    }

    fn feature(&self, name: &str) -> bool {
        name == "has_custom_resolution" && self.resolution
    }
}

pub(super) fn allowed(rules: &[Rule], platform: &Platform) -> bool {
    let mut allowed = rules.is_empty();
    for rule in rules.iter().filter(|rule| matches_rule(rule, platform)) {
        allowed = rule.action == "allow";
    }
    allowed
}

fn matches_rule(rule: &Rule, platform: &Platform) -> bool {
    if let Some(os) = &rule.os
        && (os.name.as_deref().is_some_and(|name| name != platform.name)
            || os.arch.as_deref().is_some_and(|arch| {
                let normalized = match arch {
                    "amd64" | "x64" => "x86_64",
                    "aarch64" => "arm64",
                    "i386" | "i686" => "x86",
                    name => name,
                };
                normalized != platform.architecture
            })
            || os.version.as_deref().is_some_and(|pattern| {
                Regex::new(pattern).map_or(true, |pattern| !pattern.is_match(&platform.os_version))
            })
            || os.version_range.as_ref().is_some_and(|range| {
                let current = normalized_version(&platform.os_version);
                range
                    .min
                    .as_deref()
                    .is_some_and(|min| current < normalized_version(min))
                    || range
                        .max
                        .as_deref()
                        .is_some_and(|max| current > normalized_version(max))
            }))
    {
        return false;
    }
    rule.features
        .iter()
        .all(|(feature, enabled)| platform.feature(feature) == *enabled)
}

fn normalized_version(value: &str) -> [u32; 4] {
    let mut numbers = [0; 4];
    for (number, part) in numbers.iter_mut().zip(value.split('.')) {
        *number = part.trim().parse().unwrap_or(0);
    }
    numbers
}

pub(super) fn argument_texts(arguments: &[Argument], platform: &Platform) -> Vec<String> {
    let mut result = Vec::new();
    for argument in arguments {
        match argument {
            Argument::Text(text) => result.push(text.clone()),
            Argument::Conditional { rules, value } if allowed(rules, platform) => match value {
                ArgumentValue::Text(text) => result.push(text.clone()),
                ArgumentValue::List(texts) => result.extend(texts.iter().cloned()),
            },
            _ => {}
        }
    }
    result
}

#[derive(Clone, Debug, Deserialize)]
pub(super) struct AssetIndexSource {
    pub id: String,
    #[serde(flatten)]
    pub source: Download,
}

#[derive(Default, Deserialize)]
#[serde(default)]
pub(super) struct AssetIndex {
    pub objects: BTreeMap<String, Asset>,
    pub r#virtual: bool,
    pub map_to_resources: bool,
}

#[derive(Deserialize)]
pub(super) struct Asset {
    pub hash: String,
    pub size: u64,
}

#[derive(Clone, Debug, Deserialize)]
pub(super) struct Download {
    pub url: String,
    pub sha1: Option<String>,
    pub size: Option<u64>,
    pub path: Option<String>,
}

impl Download {
    pub async fn install(
        &self,
        transfer: &Transfer,
        path: &Path,
        signal: &SignalReceiver,
    ) -> Result<(), String> {
        match &self.sha1 {
            Some(hash) => {
                transfer
                    .file(&self.url, path, Hash::sha1(hash)?, self.size, signal)
                    .await
            }
            None => {
                transfer
                    .maven_file(&self.url, path, self.size, signal)
                    .await
            }
        }
    }

    pub async fn verify_generated(
        &self,
        path: &Path,
        signal: &SignalReceiver,
    ) -> Result<bool, String> {
        match &self.sha1 {
            Some(hash) => {
                transfer::verify_existing(path, &Hash::sha1(hash)?, self.size, signal).await
            }
            None => match tokio::fs::symlink_metadata(path).await {
                Ok(metadata) => {
                    Ok(metadata.is_file() && !metadata.is_symlink() && metadata.len() > 0)
                }
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(false),
                Err(error) => Err(transfer::file_error(error)),
            },
        }
    }
}

#[derive(Clone, Debug, Deserialize)]
pub(super) struct Library {
    pub name: String,
    pub url: Option<String>,
    pub sha1: Option<String>,
    pub size: Option<u64>,
    pub downloads: Option<LibraryDownloads>,
    pub extract: Option<Extraction>,
    #[serde(default)]
    pub rules: Vec<Rule>,
    #[serde(default)]
    pub natives: HashMap<String, String>,
}

#[derive(Clone, Debug, Deserialize)]
pub(super) struct LibraryDownloads {
    pub artifact: Option<Download>,
    #[serde(default)]
    pub classifiers: HashMap<String, Download>,
}

#[derive(Clone, Debug, Deserialize)]
pub(super) struct Extraction {
    #[serde(default)]
    pub exclude: Vec<String>,
}

impl Library {
    pub fn identity(&self) -> String {
        let components: Vec<_> = self.name.split(':').collect();
        let class = components.get(3).copied().unwrap_or_default();
        match (components.first(), components.get(1)) {
            (Some(group), Some(artifact)) => format!("{group}:{artifact}:{class}"),
            _ => self.name.clone(),
        }
    }

    pub fn artifact(&self) -> Result<Option<Download>, String> {
        match &self.downloads {
            Some(downloads) => Ok(downloads.artifact.clone()),
            None => {
                let mut file = maven_download(&self.name, self.url.as_deref())?;
                file.sha1.clone_from(&self.sha1);
                file.size = self.size;
                Ok(Some(file))
            }
        }
    }

    pub fn native(&self, platform: &Platform) -> Result<Option<Download>, String> {
        let Some(classifier) = self.natives.get(platform.name) else {
            return Ok(None);
        };
        let classifier = classifier.replace("${arch}", platform.bits);
        if let Some(downloads) = &self.downloads {
            return downloads
                .classifiers
                .get(&classifier)
                .cloned()
                .map(Some)
                .ok_or_else(|| {
                    format!(
                        "У библиотеки {} отсутствует платформенный файл {classifier}.",
                        self.name
                    )
                });
        }
        maven_download(&format!("{}:{classifier}", self.name), self.url.as_deref()).map(Some)
    }
}

pub(super) fn maven_path(coordinate: &str) -> Result<String, String> {
    let (coordinate, extension) = coordinate.split_once('@').unwrap_or((coordinate, "jar"));
    let parts: Vec<_> = coordinate.split(':').collect();
    if !(3..=4).contains(&parts.len())
        || parts
            .iter()
            .chain(std::iter::once(&extension))
            .any(|part| !safe_id(part))
        || parts[0].split('.').any(str::is_empty)
    {
        return Err(format!("Недопустимый Maven-идентификатор «{coordinate}»."));
    }
    let group = parts[0].replace('.', "/");
    let artifact = parts[1];
    let version = parts[2];
    let classifier = parts
        .get(3)
        .map_or_else(String::new, |value| format!("-{value}"));
    Ok(format!(
        "{group}/{artifact}/{version}/{artifact}-{version}{classifier}.{extension}"
    ))
}

pub(super) fn maven_download(
    coordinate: &str,
    repository: Option<&str>,
) -> Result<Download, String> {
    let path = maven_path(coordinate)?;
    let repository = repository
        .filter(|url| !url.is_empty())
        .unwrap_or(LIBRARIES);
    let repository = if repository.starts_with("http://") {
        repository.replacen("http://", "https://", 1)
    } else {
        repository.to_owned()
    };
    let base = reqwest::Url::parse(&format!("{}/", repository.trim_end_matches('/')))
        .map_err(|error| error.to_string())?;
    let url = base
        .join(&path)
        .map_err(|error| error.to_string())?
        .to_string();
    Ok(Download {
        url,
        sha1: None,
        size: None,
        path: Some(path),
    })
}

pub(super) fn destination(root: &Path, file: &Download) -> Result<PathBuf, String> {
    let path = file
        .path
        .as_ref()
        .ok_or_else(|| "У библиотеки отсутствует путь установки.".to_owned())?;
    Ok(root.join(transfer::relative_path(path)?))
}

pub(super) fn safe_id(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 160
        && !value.starts_with('.')
        && !value.ends_with('.')
        && value
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b'+'))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn platform_rules_use_last_match_and_game_features() {
        let rules: Vec<Rule> = serde_json::from_str(
            r#"[
            {"action":"allow"},
            {"action":"disallow","os":{"name":"windows","versionRange":{"max":"10.0.17134"}}},
            {"action":"allow","features":{"has_custom_resolution":true}}
        ]"#,
        )
        .unwrap();
        let mut platform = Platform {
            name: "windows",
            architecture: "x86_64",
            bits: "64",
            os_version: "10.0.16299".into(),
            resolution: false,
        };
        assert!(!allowed(&rules, &platform));
        platform.resolution = true;
        assert!(allowed(&rules, &platform));
        platform.resolution = false;
        platform.os_version = "10.0.22631".into();
        assert!(allowed(&rules, &platform));
    }

    #[test]
    fn maven_artifacts_preserve_classifiers_and_reject_traversal() {
        assert_eq!(
            maven_path("org.lwjgl:lwjgl:3.3.3:natives-windows-arm64").unwrap(),
            "org/lwjgl/lwjgl/3.3.3/lwjgl-3.3.3-natives-windows-arm64.jar",
        );
        assert!(maven_path("org.lwjgl:../escape:3.3.3").is_err());
        assert!(maven_path("org.lwjgl:lwjgl:3.3.3@../zip").is_err());
    }

    #[test]
    fn loader_profiles_can_inherit_the_game_log_config() {
        let version: Version = serde_json::from_str(
            r#"{
            "id": "1.20.1-forge-47.3.0",
            "inheritsFrom": "1.20.1",
            "mainClass": "cpw.mods.bootstraplauncher.BootstrapLauncher",
            "logging": {}
        }"#,
        )
        .unwrap();
        assert!(version.logging.unwrap().client.is_none());
    }
}
