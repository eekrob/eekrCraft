use serde::{Deserialize, Serialize};
use std::path::PathBuf;

mod home;

macro_rules! options {
    ($name:ident, $($variant:ident => $value:literal),+ $(,)?) => {
        #[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
        pub enum $name {
            $(#[serde(rename = $value)] $variant),+
        }
    };
}

options!(Theme, Graphite => "graphite", Dark => "dark", Light => "light", Amoled => "amoled",
    Forest => "forest", Ocean => "ocean", Violet => "violet", Sunset => "sunset", System => "system");
options!(RuntimeMode, Managed => "managed", System => "system", Manual => "manual");
options!(JavaVersion, Eight => "8", Seventeen => "17", TwentyOne => "21");
options!(PerformanceMode, Auto => "auto", Eco => "eco", Balanced => "balanced", Max => "max", Manual => "manual");
options!(SettingsCategory, Runtime => "runtime", Design => "design", Performance => "performance",
    Storage => "storage", Integrations => "integrations");
options!(Loader, Vanilla => "Vanilla", Fabric => "Fabric", Forge => "Forge", NeoForge => "NeoForge",
    Quilt => "Quilt", OptiFine => "OptiFine");
options!(ProfileIcon, Box => "box", Compass => "compass", Mountain => "mountain", Sparkles => "sparkles",
    Trees => "trees", Flame => "flame");
options!(AccountKind, Guest => "guest", Microsoft => "microsoft");
options!(GameBehavior, Keep => "keep", Minimize => "minimize", Tray => "tray", Hide => "hide");
options!(UpdateChannel, Stable => "stable", Beta => "beta", Nightly => "nightly");

fn enabled() -> bool {
    true
}
fn stable() -> UpdateChannel {
    UpdateChannel::Stable
}
fn update_interval() -> u16 {
    60
}
fn keep() -> GameBehavior {
    GameBehavior::Keep
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GamePaths {
    pub minecraft: PathBuf,
    pub profiles: PathBuf,
    pub mods: PathBuf,
    pub runtime: PathBuf,
}

impl GamePaths {
    pub fn under(minecraft: PathBuf) -> Self {
        Self {
            profiles: minecraft.join("profiles"),
            mods: minecraft.join("mods"),
            runtime: minecraft.join("runtime"),
            minecraft,
        }
    }

    pub fn all(&self) -> [&PathBuf; 4] {
        [&self.minecraft, &self.profiles, &self.mods, &self.runtime]
    }
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Integrations {
    pub discord: bool,
    pub updates: bool,
    pub autostart: bool,
    pub tray: bool,
    pub download_alerts: bool,
    pub update_alerts: bool,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct SavedServer {
    pub name: String,
    pub address: String,
}

impl Default for Integrations {
    fn default() -> Self {
        Self {
            discord: true,
            updates: installation_update_default(),
            autostart: false,
            tray: false,
            download_alerts: true,
            update_alerts: true,
        }
    }
}

#[cfg(windows)]
fn installation_update_default() -> bool {
    winreg::RegKey::predef(winreg::enums::HKEY_CURRENT_USER)
        .open_subkey("Software\\eekr\\eekrCraft")
        .and_then(|key| key.get_value::<u32, _>("AutomaticUpdates"))
        .map_or(true, |value| value != 0)
}

#[cfg(not(windows))]
fn installation_update_default() -> bool {
    true
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Settings {
    pub theme: Theme,
    pub accent: String,
    pub animation: u8,
    pub particles: bool,
    pub reduced: bool,
    pub runtime: RuntimeMode,
    pub java_version: JavaVersion,
    pub java_path: String,
    pub performance: PerformanceMode,
    pub memory: u16,
    pub jvm: String,
    pub paths: GamePaths,
    pub integrations: Integrations,
    #[serde(default)]
    pub wallpaper: crate::live::WallpaperSettings,
    #[serde(default)]
    pub command_history: Vec<String>,
    #[serde(default)]
    pub home: home::HomeSettings,
    pub reviewed: Vec<SettingsCategory>,
    #[serde(default = "keep")]
    pub game_behavior: GameBehavior,
    #[serde(default = "enabled")]
    pub restore_after_play: bool,
    #[serde(default = "stable")]
    pub update_channel: UpdateChannel,
    #[serde(default = "update_interval")]
    pub update_interval_minutes: u16,
    #[serde(default)]
    pub servers: Vec<SavedServer>,
}

impl Settings {
    pub fn recommended(paths: GamePaths) -> Self {
        Self {
            theme: Theme::Graphite,
            accent: "theme".into(),
            animation: 70,
            particles: true,
            reduced: false,
            runtime: RuntimeMode::Managed,
            java_version: JavaVersion::TwentyOne,
            java_path: String::new(),
            performance: PerformanceMode::Auto,
            memory: 6,
            jvm: String::new(),
            paths,
            integrations: Integrations::default(),
            wallpaper: crate::live::WallpaperSettings::default(),
            command_history: Vec::new(),
            home: home::HomeSettings::default(),
            reviewed: Vec::new(),
            game_behavior: GameBehavior::Keep,
            restore_after_play: true,
            update_channel: UpdateChannel::Stable,
            update_interval_minutes: update_interval(),
            servers: Vec::new(),
        }
    }
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Profile {
    pub loader: Loader,
    pub minecraft: String,
    pub loader_version: String,
    pub name: String,
    pub icon: ProfileIcon,
    pub auto_java: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source: Option<String>,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub account_id: Option<String>,
    #[serde(default)]
    pub java_path: Option<String>,
    #[serde(default)]
    pub memory: Option<u16>,
    #[serde(default)]
    pub jvm: Option<String>,
    #[serde(default)]
    pub width: Option<u32>,
    #[serde(default)]
    pub height: Option<u32>,
    #[serde(default)]
    pub fullscreen: bool,
    #[serde(default)]
    pub favorite: bool,
    #[serde(default)]
    pub category: String,
}

impl Default for Profile {
    fn default() -> Self {
        Self {
            loader: Loader::Vanilla,
            minecraft: "1.21.1".into(),
            loader_version: String::new(),
            name: "Новый профиль".into(),
            icon: ProfileIcon::Box,
            auto_java: true,
            source: None,
            description: String::new(),
            account_id: None,
            java_path: None,
            memory: None,
            jvm: None,
            width: None,
            height: None,
            fullscreen: false,
            favorite: false,
            category: String::new(),
        }
    }
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LocalProfile {
    pub id: String,
    #[serde(flatten)]
    pub profile: Profile,
    #[serde(default)]
    pub created_at: u64,
    #[serde(default)]
    pub last_played_at: Option<u64>,
    #[serde(default)]
    pub play_seconds: u64,
    #[serde(default)]
    pub archived: bool,
}

impl LocalProfile {
    pub fn game_directory(&self, paths: &GamePaths) -> PathBuf {
        paths.profiles.join(&self.id)
    }
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Account {
    pub kind: AccountKind,
    pub name: String,
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub skin_url: Option<String>,
}

#[derive(Clone, Debug, Serialize)]
pub struct Completion {
    pub account: Account,
    pub profile: Option<Profile>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AppState {
    pub settings: Settings,
    pub default_paths: GamePaths,
    pub completion: Option<Completion>,
    pub profiles: Vec<LocalProfile>,
    pub accounts: Vec<Account>,
    pub microsoft_login_available: bool,
    pub active_profile_id: Option<String>,
    pub components: &'static [ComponentStatus],
}

#[derive(Clone, Copy, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum ComponentStage {
    Available,
    Deferred,
}

#[derive(Clone, Copy, Debug, Serialize)]
pub struct ComponentStatus {
    pub name: &'static str,
    pub stage: ComponentStage,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HardwareInfo {
    pub cpu: Option<String>,
    pub logical_cores: usize,
    pub physical_cores: Option<usize>,
    pub memory_bytes: u64,
    pub available_memory_bytes: u64,
    #[serde(rename = "recommendedMemoryGiB")]
    pub recommended_memory_gib: u64,
    #[serde(rename = "maximumMemoryGiB")]
    pub maximum_memory_gib: u64,
    pub gpus: Vec<GraphicsAdapter>,
    pub disks: Vec<DiskInfo>,
    pub gpu_error: Option<String>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GraphicsAdapter {
    pub name: String,
    pub dedicated_memory_bytes: u64,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DiskInfo {
    pub name: String,
    pub mount_point: String,
    pub total_bytes: u64,
    pub available_bytes: u64,
}

#[derive(Clone, Debug, Serialize)]
pub struct JavaInstallation {
    pub path: String,
    pub version: String,
    pub major: u16,
    pub architecture: Option<String>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GameInventory {
    pub mod_files: Vec<String>,
    pub worlds: Vec<String>,
}

pub fn unix_now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}
