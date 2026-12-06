use crate::models::{ComponentStage, ComponentStatus, Settings};

use super::storage;

pub const STATUS: ComponentStatus = ComponentStatus {
    name: "eekrSettings",
    stage: ComponentStage::Available,
};

pub fn validate(settings: &mut Settings) -> Result<(), String> {
    settings.wallpaper.validate()?;
    settings.home.validate()?;
    if !(15..=1440).contains(&settings.update_interval_minutes) {
        return Err("Интервал проверки обновлений должен быть от 15 до 1440 минут.".into());
    }
    if settings.servers.len() > 200
        || settings.servers.iter().any(|server| {
            server.name.trim().is_empty()
                || server.name.chars().count() > 72
                || server.name.chars().any(char::is_control)
                || server.address.is_empty()
                || server.address.len() > 253
                || !server
                    .address
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || b".-:[]".contains(&byte))
        })
    {
        return Err("Проверьте названия и адреса серверов.".into());
    }
    if settings.command_history.len() > 8
        || settings.command_history.iter().any(|id| {
            id.is_empty()
                || id.len() > 32
                || !id
                    .bytes()
                    .all(|byte| byte.is_ascii_lowercase() || byte == b'-')
        })
    {
        return Err("Не удалось прочитать историю команд.".into());
    }
    if settings.accent != "theme"
        && !(settings.accent.len() == 7
            && settings
                .accent
                .strip_prefix('#')
                .is_some_and(|color| color.bytes().all(|byte| byte.is_ascii_hexdigit())))
    {
        return Err("Некорректный цвет акцента.".into());
    }
    if settings.animation > 100 {
        return Err("Интенсивность анимации должна быть от 0 до 100.".into());
    }
    if !(1..=1024).contains(&settings.memory) {
        return Err("Объём памяти для игры должен быть от 1 до 1024 ГиБ.".into());
    }
    if settings.java_path.len() > 4096 || settings.java_path.chars().any(char::is_control) {
        return Err("Некорректный путь к Java.".into());
    }
    if !settings.java_path.is_empty() {
        storage::validate_absolute_path(std::path::Path::new(&settings.java_path))?;
    }
    if settings.jvm.len() > 4096 || settings.jvm.chars().any(char::is_control) {
        return Err("Некорректные параметры JVM.".into());
    }
    if settings.reviewed.len() > 5 {
        return Err("Некорректный список категорий настройки.".into());
    }
    let mut reviewed = Vec::new();
    for category in settings.reviewed.drain(..) {
        if !reviewed.contains(&category) {
            reviewed.push(category);
        }
    }
    settings.reviewed = reviewed;
    storage::validate_paths(&settings.paths)
}
