use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use tauri::{AppHandle, Manager, WebviewWindow, path::BaseDirectory};
use tauri_plugin_dialog::DialogExt;
use tokio::{fs, sync::oneshot};
use uuid::Uuid;

#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum WallpaperSource {
    #[default]
    Theme,
    Default,
    Light,
    Forest,
    Ocean,
    Sunset,
    Custom,
}

impl WallpaperSource {
    fn bundled_file(self) -> Option<&'static str> {
        match self {
            Self::Default => Some("default.mp4"),
            Self::Light => Some("white.mp4"),
            Self::Forest => Some("forest.mp4"),
            Self::Ocean => Some("ocean.mp4"),
            Self::Sunset => Some("sunset.mp4"),
            _ => None,
        }
    }
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct CustomWallpaper {
    file: String,
    name: String,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(default, rename_all = "camelCase")]
pub struct WallpaperSettings {
    enabled: bool,
    source: WallpaperSource,
    custom: Option<CustomWallpaper>,
    blur: u8,
    darken: u8,
    brightness: u8,
    saturation: u8,
    opacity: u8,
    speed: u8,
    scale: u8,
    sound: bool,
    economy: bool,
    transparent_panels: bool,
    panel_opacity: u8,
}

impl Default for WallpaperSettings {
    fn default() -> Self {
        Self {
            enabled: true,
            source: WallpaperSource::Theme,
            custom: None,
            blur: 0,
            darken: 25,
            brightness: 100,
            saturation: 100,
            opacity: 85,
            speed: 100,
            scale: 100,
            sound: false,
            economy: false,
            transparent_panels: true,
            panel_opacity: 87,
        }
    }
}

impl WallpaperSettings {
    pub fn validate(&self) -> Result<(), String> {
        if self.blur > 40
            || self.darken > 85
            || self.brightness > 180
            || self.saturation > 200
            || self.opacity > 100
            || !(25..=200).contains(&self.speed)
            || !(100..=180).contains(&self.scale)
            || !(75..=100).contains(&self.panel_opacity)
        {
            return Err("Параметры живых обоев выходят за допустимый диапазон.".into());
        }
        if self
            .custom
            .as_ref()
            .is_some_and(|video| !managed_filename(&video.file) || video.name.chars().count() > 255)
            || (self.source == WallpaperSource::Custom && self.custom.is_none())
        {
            return Err("Не удалось распознать выбранный файл живых обоев.".into());
        }
        Ok(())
    }
}

fn managed_filename(name: &str) -> bool {
    let Some((id, extension)) = name.split_once('.') else {
        return false;
    };
    matches!(extension, "mp4" | "webm")
        && Uuid::parse_str(id).is_ok_and(|uuid| uuid.simple().to_string() == id)
}

fn managed_directory(app: &AppHandle) -> Result<PathBuf, String> {
    app.path()
        .app_local_data_dir()
        .map(|path| path.join("wallpapers"))
        .map_err(|error| error.to_string())
}

#[tauri::command]
pub async fn wallpaper_path(
    app: AppHandle,
    source: WallpaperSource,
    custom: Option<String>,
) -> Result<PathBuf, String> {
    let path = if let Some(filename) = source.bundled_file() {
        app.path()
            .resolve(format!("eekrlive/{filename}"), BaseDirectory::Resource)
            .map_err(|error| error.to_string())?
    } else if source == WallpaperSource::Custom {
        let filename = custom
            .filter(|value| managed_filename(value))
            .ok_or("Сначала выберите собственное видео.")?;
        managed_directory(&app)?.join(filename)
    } else {
        return Err("Лаунчер не смог подобрать видео для текущей темы.".into());
    };
    if !fs::symlink_metadata(&path)
        .await
        .is_ok_and(|metadata| metadata.is_file() && metadata.len() > 0)
    {
        return Err("Файл живых обоев отсутствует или пуст.".into());
    }
    Ok(path)
}

#[tauri::command]
pub async fn pick_wallpaper(
    app: AppHandle,
    window: WebviewWindow,
) -> Result<Option<CustomWallpaper>, String> {
    let (sender, receiver) = oneshot::channel();
    window
        .dialog()
        .file()
        .set_parent(&window)
        .set_title("Выберите живые обои")
        .add_filter("Видео MP4 или WebM", &["mp4", "webm"])
        .pick_file(move |path| {
            let _ = sender.send(path);
        });
    let Some(selected) = receiver.await.map_err(|error| error.to_string())? else {
        return Ok(None);
    };
    let source = selected.into_path().map_err(|error| error.to_string())?;
    let video = import_video(&source, &managed_directory(&app)?).await?;
    Ok(Some(video))
}

async fn import_video(source: &Path, directory: &Path) -> Result<CustomWallpaper, String> {
    let extension = source
        .extension()
        .and_then(|value| value.to_str())
        .map(str::to_ascii_lowercase)
        .filter(|value| matches!(value.as_str(), "mp4" | "webm"))
        .ok_or("Выберите видео в формате MP4 или WebM.")?;
    let metadata = fs::metadata(source)
        .await
        .map_err(|error| format!("Не удалось прочитать видео: {error}"))?;
    if !metadata.is_file() || metadata.len() == 0 {
        return Err("Выбранный файл пуст или недоступен.".into());
    }
    fs::create_dir_all(directory)
        .await
        .map_err(|error| format!("Не удалось создать папку живых обоев: {error}"))?;
    let id = Uuid::new_v4().simple().to_string();
    let file = format!("{id}.{extension}");
    let temporary = directory.join(format!("{id}.part"));
    let result = async {
        let copied = fs::copy(source, &temporary).await?;
        if copied != metadata.len() {
            return Err(std::io::Error::other("размер видео изменился"));
        }
        fs::rename(&temporary, directory.join(&file)).await
    }
    .await;
    if let Err(error) = result {
        let _ = fs::remove_file(temporary).await;
        return Err(format!("Не удалось импортировать видео: {error}"));
    }
    let name = source
        .file_name()
        .map(|value| {
            value
                .to_string_lossy()
                .chars()
                .filter(|character| !character.is_control())
                .take(255)
                .collect()
        })
        .unwrap_or_else(|| file.clone());
    Ok(CustomWallpaper { file, name })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_managed_names_and_wallpaper_limits() {
        let valid = format!("{}.mp4", Uuid::new_v4().simple());
        assert!(managed_filename(&valid));
        assert!(!managed_filename(&format!("../{valid}")));
        assert!(!managed_filename("default.mp4"));
        assert!(!managed_filename(&valid.replace(".mp4", ".mp4.webm")));
        assert!(WallpaperSettings::default().validate().is_ok());
        assert!(
            WallpaperSettings {
                source: WallpaperSource::Custom,
                ..WallpaperSettings::default()
            }
            .validate()
            .is_err()
        );
        assert!(
            WallpaperSettings {
                blur: 41,
                ..WallpaperSettings::default()
            }
            .validate()
            .is_err()
        );
    }

    #[tokio::test]
    async fn imports_video_in_managed_storage() {
        let root = tempfile::tempdir().unwrap();
        let original = root.path().join("Мой фон.MP4");
        let managed = root.path().join("wallpapers");
        fs::write(&original, b"example video bytes").await.unwrap();
        let video = import_video(&original, &managed).await.unwrap();
        assert!(managed_filename(&video.file));
        assert_eq!(video.name, "Мой фон.MP4");
        assert_eq!(
            fs::read(managed.join(&video.file)).await.unwrap(),
            b"example video bytes"
        );
        assert_eq!(std::fs::read_dir(&managed).unwrap().count(), 1);
        assert!(
            import_video(&root.path().join("wrong.txt"), &managed)
                .await
                .is_err()
        );
    }
}
