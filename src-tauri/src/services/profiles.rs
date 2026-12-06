use crate::models::{ComponentStage, ComponentStatus, Loader, LocalProfile, Profile};
use uuid::Uuid;

pub const STATUS: ComponentStatus = ComponentStatus {
    name: "eekrProfiles",
    stage: ComponentStage::Available,
};
pub fn save(
    profiles: &mut Vec<LocalProfile>,
    id: Option<String>,
    mut profile: Profile,
) -> Result<String, String> {
    profile.name = profile.name.trim().to_owned();
    validate(&profile)?;
    if let Some(id) = id {
        let index = locate(profiles, &id)?;
        profiles[index].profile = profile;
        return Ok(id);
    }
    let id = Uuid::new_v4().to_string();
    profiles.push(LocalProfile {
        id: id.clone(),
        profile,
        created_at: crate::models::unix_now(),
        last_played_at: None,
        play_seconds: 0,
        archived: false,
    });
    Ok(id)
}

pub fn locate(profiles: &[LocalProfile], id: &str) -> Result<usize, String> {
    if Uuid::parse_str(id).is_err() {
        return Err("Некорректный идентификатор профиля.".into());
    }
    profiles
        .iter()
        .position(|record| record.id == id)
        .ok_or_else(|| "Игровой профиль не найден.".into())
}

fn validate(profile: &Profile) -> Result<(), String> {
    if !(2..=36).contains(&profile.name.chars().count())
        || profile.name.chars().any(char::is_control)
    {
        return Err("Название профиля должно содержать от 2 до 36 символов.".into());
    }
    if !valid_version(&profile.minecraft, false) {
        return Err("Некорректная версия Minecraft.".into());
    }
    if match profile.loader {
        Loader::Vanilla => !profile.loader_version.is_empty(),
        _ => !valid_version(&profile.loader_version, true),
    } {
        return Err("Некорректная версия загрузчика.".into());
    }
    if profile
        .source
        .as_ref()
        .is_some_and(|source| source.chars().count() > 80 || source.chars().any(char::is_control))
    {
        return Err("Некорректный источник профиля.".into());
    }
    if profile.description.chars().count() > 2000
        || profile.category.chars().count() > 64
        || profile
            .memory
            .is_some_and(|value| !(1..=128).contains(&value))
        || profile
            .width
            .is_some_and(|value| !(320..=8192).contains(&value))
        || profile
            .height
            .is_some_and(|value| !(240..=8192).contains(&value))
        || profile
            .jvm
            .as_ref()
            .is_some_and(|value| value.len() > 8192 || value.contains('\0'))
    {
        return Err("Проверьте параметры игрового профиля.".into());
    }
    Ok(())
}

fn valid_version(value: &str, spaces: bool) -> bool {
    !value.is_empty()
        && value.len() <= 48
        && value.bytes().all(|byte| {
            byte.is_ascii_alphanumeric() || b".+-_".contains(&byte) || spaces && byte == b' '
        })
        && value.bytes().any(|byte| byte.is_ascii_alphanumeric())
}
