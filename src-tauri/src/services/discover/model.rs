use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Mod,
    Modpack,
    Shader,
    Resourcepack,
    Datapack,
}

impl Kind {
    pub fn api(self) -> &'static str {
        match self {
            Self::Mod => "mod",
            Self::Modpack => "modpack",
            Self::Shader => "shader",
            Self::Resourcepack => "resourcepack",
            Self::Datapack => "datapack",
        }
    }

    pub fn installed_dir(self) -> Option<&'static str> {
        match self {
            Self::Mod => Some("mods"),
            Self::Resourcepack => Some("resourcepacks"),
            Self::Shader => Some("shaderpacks"),
            Self::Datapack | Self::Modpack => None,
        }
    }
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SearchRequest {
    pub kind: Kind,
    pub query: String,
    pub minecraft: Option<String>,
    pub loader: Option<String>,
    pub category: Option<String>,
    pub environment: Option<String>,
    pub license: Option<String>,
    pub sort: String,
    pub offset: u32,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct SearchPage {
    pub hits: Vec<Hit>,
    pub offset: u32,
    pub limit: u32,
    pub total_hits: u64,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct Hit {
    pub project_id: String,
    pub title: String,
    pub description: String,
    pub author: String,
    pub downloads: u64,
    pub icon_url: Option<String>,
    pub versions: Vec<String>,
    pub categories: Vec<String>,
    pub license: Option<String>,
    pub latest_version: Option<String>,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct Project {
    pub id: String,
    pub slug: String,
    pub title: String,
    pub description: String,
    pub body: String,
    pub project_type: String,
    pub icon_url: Option<String>,
    pub game_versions: Vec<String>,
    pub loaders: Vec<String>,
    pub license: License,
    pub gallery: Vec<Gallery>,
    pub source_url: Option<String>,
    pub wiki_url: Option<String>,
    pub donation_urls: Option<Vec<Donation>>,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct License {
    pub id: String,
    pub name: String,
    pub url: Option<String>,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct Gallery {
    pub url: String,
    pub title: Option<String>,
    pub description: Option<String>,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct Donation {
    pub platform: String,
    pub url: String,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct Member {
    pub user: MemberUser,
    pub role: String,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct MemberUser {
    pub username: String,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct Version {
    pub id: String,
    pub project_id: String,
    pub name: String,
    pub version_number: String,
    pub date_published: String,
    pub version_type: String,
    pub game_versions: Vec<String>,
    pub loaders: Vec<String>,
    pub changelog: Option<String>,
    pub environment: Option<String>,
    pub files: Vec<VersionFile>,
    pub dependencies: Vec<Dependency>,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct VersionFile {
    pub filename: String,
    pub url: String,
    pub hashes: Hashes,
    pub size: u64,
    pub primary: bool,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct Hashes {
    pub sha1: Option<String>,
    pub sha512: String,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct Dependency {
    pub version_id: Option<String>,
    pub project_id: Option<String>,
    pub file_name: Option<String>,
    pub dependency_type: String,
}

#[derive(Debug, Serialize)]
pub struct ProjectPage {
    pub project: Project,
    pub members: Vec<Member>,
    pub versions: Vec<Version>,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct RecentProject {
    pub id: String,
    pub title: String,
    pub kind: Kind,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct InstalledProject {
    pub id: String,
    pub title: String,
    pub kind: Kind,
    pub version_id: String,
    pub version_number: String,
    pub path: String,
    pub file: VersionFile,
    pub previous_version: Option<String>,
    #[serde(default)]
    pub incompatibilities: Vec<Dependency>,
}

#[derive(Debug, Default, Serialize)]
pub struct Library {
    pub favorites: Vec<RecentProject>,
    pub history: Vec<RecentProject>,
    pub installed: Vec<InstalledProject>,
    pub worlds: Vec<String>,
    pub update_exclusions: Vec<String>,
}

#[derive(Debug, Serialize)]
pub struct UpdateCandidate {
    pub path: String,
    pub version: Version,
}

#[derive(Debug, Default, Serialize)]
pub struct Updates {
    pub entries: Vec<UpdateCandidate>,
    pub failures: usize,
}

#[derive(Clone, Debug, Serialize)]
pub struct PlanFile {
    pub filename: String,
    pub size: u64,
    pub title: String,
    pub version: String,
    pub already_installed: bool,
}

#[derive(Clone, Debug, Serialize)]
pub struct InstallPlan {
    pub id: String,
    pub profile: String,
    pub files: Vec<PlanFile>,
    pub optional: Vec<Dependency>,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct TransferProgress {
    pub file: String,
    pub completed: usize,
    pub total: usize,
    pub bytes: u64,
    pub file_size: u64,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum TransferStatus {
    Running,
    Succeeded,
    Failed,
    Cancelled,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct TransferRecord {
    pub id: String,
    pub label: String,
    pub status: TransferStatus,
    pub progress: Option<TransferProgress>,
    pub error: Option<String>,
}
