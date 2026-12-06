use crate::models::{
    Account, AccountKind, AppState, Completion, ComponentStage, ComponentStatus, GameInventory,
    GamePaths, LocalProfile, Profile, Settings, unix_now,
};
use rusqlite::{Connection, OptionalExtension, TransactionBehavior, params};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::sync::Arc;
use tokio::sync::{Mutex, OwnedMutexGuard};

use super::{COMPONENTS, accounts, mods, profiles, settings, storage, worlds};

pub const STATUS: ComponentStatus = ComponentStatus {
    name: "eekrCore",
    stage: ComponentStage::Available,
};
const SCHEMA_VERSION: u32 = 1;

#[derive(Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
struct StateFile {
    schema_version: u32,
    settings: Settings,
    #[serde(default, skip_serializing)]
    account: Option<Account>,
    #[serde(default)]
    accounts: Vec<Account>,
    #[serde(default)]
    active_account_id: Option<String>,
    #[serde(default)]
    first_run_complete: bool,
    profiles: Vec<LocalProfile>,
    active_profile_id: Option<String>,
}

pub struct Core {
    file: PathBuf,
    legacy_file: PathBuf,
    defaults: GamePaths,
    operation: Arc<Mutex<()>>,
}

impl Core {
    pub fn new(data_dir: PathBuf) -> Self {
        Self {
            file: data_dir.join("launcher.sqlite3"),
            legacy_file: data_dir.join("launcher.json"),
            defaults: GamePaths::under(data_dir.join("game")),
            operation: Arc::new(Mutex::new(())),
        }
    }

    pub async fn state(&self) -> Result<AppState, String> {
        let _operation = self.operation.lock().await;
        Ok(self.view(self.read().await?))
    }

    pub async fn save_settings(&self, mut settings: Settings) -> Result<AppState, String> {
        settings::validate(&mut settings)?;
        self.update(|store| {
            store.settings = settings;
            Ok(())
        })
        .await
    }

    pub async fn complete_first_run(
        &self,
        account: Account,
        profile: Option<Profile>,
    ) -> Result<AppState, String> {
        let operation = self.operation.clone().lock_owned().await;
        let mut store = self.read().await?;
        if store.first_run_complete {
            return Ok(self.view(store));
        }
        let account_id = match account.kind {
            AccountKind::Guest => store.add_guest(account.name)?,
            AccountKind::Microsoft => {
                if !store
                    .accounts
                    .iter()
                    .any(|entry| entry.id == account.id && entry.kind == AccountKind::Microsoft)
                {
                    return Err("Сначала войдите через Microsoft.".into());
                }
                account.id
            }
        };
        if let Some(profile) = profile {
            store.active_profile_id = Some(profiles::save(&mut store.profiles, None, profile)?);
        }
        store.settings.paths = self.prepare_directories(store.settings.paths).await?;
        store.active_account_id = Some(account_id);
        store.first_run_complete = true;
        self.commit(store, operation).await
    }

    pub async fn reset_first_run(&self) -> Result<AppState, String> {
        self.update(|store| {
            store.first_run_complete = false;
            Ok(())
        })
        .await
    }

    pub async fn save_profile(
        &self,
        id: Option<String>,
        profile: Profile,
    ) -> Result<AppState, String> {
        self.update(|store| {
            if let Some(account_id) = &profile.account_id {
                store.find_account(account_id)?;
            }
            let saved = profiles::save(&mut store.profiles, id, profile)?;
            if store.active_profile_id.is_none() {
                store.active_profile_id = Some(saved);
            }
            Ok(())
        })
        .await
    }

    pub async fn create_profile(
        &self,
        profile: Profile,
        select: bool,
    ) -> Result<(String, AppState), String> {
        let mut id = String::new();
        let state = self
            .update(|store| {
                if let Some(account_id) = &profile.account_id {
                    store.find_account(account_id)?;
                }
                id = profiles::save(&mut store.profiles, None, profile)?;
                if select || store.active_profile_id.is_none() {
                    store.active_profile_id = Some(id.clone());
                }
                Ok(())
            })
            .await?;
        Ok((id, state))
    }

    pub async fn import_local_installation(
        &self,
        profile: Profile,
        staged: tempfile::TempDir,
    ) -> Result<AppState, String> {
        let operation = self.operation.clone().lock_owned().await;
        let mut store = self.read().await?;
        let id = profiles::save(&mut store.profiles, None, profile)?;
        store.active_profile_id = Some(id.clone());
        let base = store.settings.paths.profiles.clone();
        let file = self.file.clone();
        let store = tokio::task::spawn_blocking(move || -> Result<StateFile, String> {
            let _operation = operation;
            let base = storage::prepare_directory(&base)?;
            let source = storage::canonical_path(staged.path()).map_err(db_error)?;
            if source.parent() != Some(base.as_path()) {
                return Err("Папка профилей изменилась во время импорта.".into());
            }
            let target = base.join(id);
            if target.exists() {
                return Err("Папка импортируемого профиля уже существует.".into());
            }
            let mut connection = open_db(&file)?;
            let transaction = connection
                .transaction_with_behavior(TransactionBehavior::Immediate)
                .map_err(db_error)?;
            write_workspace(&transaction, &store)?;
            std::fs::rename(&source, &target).map_err(db_error)?;
            if let Err(error) = transaction.commit() {
                std::fs::rename(&target, &source).map_err(db_error)?;
                return Err(db_error(error));
            }
            Ok(store)
        })
        .await
        .map_err(db_error)??;
        Ok(self.view(store))
    }

    pub async fn select_profile(&self, id: String) -> Result<AppState, String> {
        self.update(|store| {
            let index = profiles::locate(&store.profiles, &id)?;
            if store.profiles[index].archived {
                return Err("Сначала восстановите профиль из архива.".into());
            }
            store.active_profile_id = Some(id);
            Ok(())
        })
        .await
    }

    pub async fn delete_profile(&self, id: String) -> Result<AppState, String> {
        self.update(|store| {
            let index = profiles::locate(&store.profiles, &id)?;
            store.profiles.remove(index);
            if store.active_profile_id.as_deref() == Some(id.as_str()) {
                store.active_profile_id = store
                    .profiles
                    .iter()
                    .find(|record| !record.archived)
                    .map(|record| record.id.clone());
            }
            Ok(())
        })
        .await
    }

    pub async fn prepare_directories(&self, paths: GamePaths) -> Result<GamePaths, String> {
        tokio::task::spawn_blocking(move || storage::prepare_paths(paths))
            .await
            .map_err(|error| format!("Не удалось завершить подготовку папок: {error}"))?
    }

    pub async fn game_directory(&self) -> Result<PathBuf, String> {
        let state = self.state().await?;
        let configured = state
            .active_profile_id
            .as_ref()
            .and_then(|id| state.profiles.iter().find(|profile| &profile.id == id))
            .map(|profile| profile.game_directory(&state.settings.paths))
            .unwrap_or(state.settings.paths.minecraft);
        tokio::task::spawn_blocking(move || storage::prepare_directory(&configured))
            .await
            .map_err(|error| format!("Не удалось завершить подготовку папки игры: {error}"))?
    }

    pub async fn game_inventory(&self) -> Result<GameInventory, String> {
        let state = self.state().await?;
        let paths = state.settings.paths;
        let (game, mods_dir) = state
            .active_profile_id
            .and_then(|id| state.profiles.iter().find(|profile| profile.id == id))
            .map(|profile| {
                let base = profile.game_directory(&paths);
                let mods = base.join("mods");
                (base, mods)
            })
            .unwrap_or((paths.minecraft, paths.mods));
        tokio::task::spawn_blocking(move || {
            Ok(GameInventory {
                mod_files: mods::installed(&mods_dir)?,
                worlds: worlds::recent(&game)?,
            })
        })
        .await
        .map_err(|error| format!("Не удалось завершить поиск модов и миров: {error}"))?
    }

    pub async fn launch_context(
        &self,
        id: &str,
    ) -> Result<(Settings, LocalProfile, Option<Account>), String> {
        let _operation = self.operation.lock().await;
        let store = self.read().await?;
        let profile = store.profiles[profiles::locate(&store.profiles, id)?].clone();
        if profile.archived {
            return Err("Сначала восстановите профиль из архива.".into());
        }
        let account = profile
            .profile
            .account_id
            .as_ref()
            .or(store.active_account_id.as_ref())
            .and_then(|id| store.accounts.iter().find(|entry| &entry.id == id))
            .cloned();
        Ok((store.settings, profile, account))
    }

    pub async fn record_play(&self, id: &str, seconds: u64) -> Result<AppState, String> {
        self.update(|store| {
            if let Ok(index) = profiles::locate(&store.profiles, id) {
                let profile = &mut store.profiles[index];
                profile.last_played_at = Some(unix_now());
                profile.play_seconds = profile.play_seconds.saturating_add(seconds);
            }
            Ok(())
        })
        .await
    }

    pub async fn add_guest(&self, name: String) -> Result<AppState, String> {
        self.update(|store| {
            store.active_account_id = Some(store.add_guest(name)?);
            Ok(())
        })
        .await
    }

    pub async fn save_microsoft(&self, account: Account) -> Result<AppState, String> {
        self.update(|store| {
            let existing = store
                .accounts
                .iter_mut()
                .find(|entry| entry.id == account.id);
            if let Some(existing) = existing {
                *existing = account.clone();
            } else {
                store.accounts.push(account.clone());
            }
            store.active_account_id = Some(account.id);
            Ok(())
        })
        .await
    }

    pub async fn select_account(&self, id: String) -> Result<AppState, String> {
        self.update(|store| {
            store.find_account(&id)?;
            store.active_account_id = Some(id);
            Ok(())
        })
        .await
    }

    pub async fn remove_account(&self, id: &str) -> Result<AppState, String> {
        self.update(|store| {
            store.find_account(id)?;
            if store.first_run_complete && store.accounts.len() == 1 {
                return Err("Добавьте другой аккаунт, прежде чем удалить текущий.".into());
            }
            store.accounts.retain(|entry| entry.id != id);
            if store.active_account_id.as_deref() == Some(id) {
                store.active_account_id = store.accounts.first().map(|entry| entry.id.clone());
            }
            for entry in &mut store.profiles {
                if entry.profile.account_id.as_deref() == Some(id) {
                    entry.profile.account_id = None;
                }
            }
            Ok(())
        })
        .await
    }

    pub async fn archive_profile(&self, id: String, archived: bool) -> Result<AppState, String> {
        self.update(|store| {
            let index = profiles::locate(&store.profiles, &id)?;
            store.profiles[index].archived = archived;
            if archived && store.active_profile_id.as_ref() == Some(&id) {
                store.active_profile_id = store
                    .profiles
                    .iter()
                    .find(|profile| !profile.archived)
                    .map(|profile| profile.id.clone());
            } else if !archived && store.active_profile_id.is_none() {
                store.active_profile_id = Some(id);
            }
            Ok(())
        })
        .await
    }

    async fn update(
        &self,
        apply: impl FnOnce(&mut StateFile) -> Result<(), String>,
    ) -> Result<AppState, String> {
        let operation = self.operation.clone().lock_owned().await;
        let mut store = self.read().await?;
        apply(&mut store)?;
        self.commit(store, operation).await
    }

    async fn read(&self) -> Result<StateFile, String> {
        let file = self.file.clone();
        let stored = tokio::task::spawn_blocking(move || {
            let connection = open_db(&file)?;
            let json = connection
                .query_row("SELECT document FROM workspace WHERE id = 1", [], |row| {
                    row.get::<_, String>(0)
                })
                .optional()
                .map_err(db_error)?;
            json.map(|json| serde_json::from_str::<StateFile>(&json).map_err(db_error))
                .transpose()
        })
        .await
        .map_err(db_error)??;
        if let Some(store) = stored {
            return Ok(store);
        }
        if let Some(mut legacy) = storage::read_json::<StateFile>(&self.legacy_file).await? {
            if legacy.schema_version != SCHEMA_VERSION {
                return Err("Версия прежних локальных данных не поддерживается.".into());
            }
            if let Some(account) = legacy
                .account
                .take()
                .filter(|account| account.kind == AccountKind::Guest)
            {
                legacy.active_account_id = Some(legacy.add_guest(account.name)?);
                legacy.first_run_complete = true;
            }
            let file = self.file.clone();
            let json = serde_json::to_string(&legacy).map_err(db_error)?;
            tokio::task::spawn_blocking(move || {
                open_db(&file)?
                    .execute(
                        "INSERT OR IGNORE INTO workspace (id, document) VALUES (1, ?1)",
                        [json],
                    )
                    .map_err(db_error)?;
                Ok::<_, String>(())
            })
            .await
            .map_err(db_error)??;
            return Ok(legacy);
        }
        Ok(StateFile {
            schema_version: SCHEMA_VERSION,
            settings: Settings::recommended(self.defaults.clone()),
            account: None,
            accounts: Vec::new(),
            active_account_id: None,
            first_run_complete: false,
            profiles: Vec::new(),
            active_profile_id: None,
        })
    }

    async fn commit(
        &self,
        store: StateFile,
        operation: OwnedMutexGuard<()>,
    ) -> Result<AppState, String> {
        let file = self.file.clone();
        let saved = tokio::task::spawn_blocking(move || {
            // Hold the lock through the write even if the caller stops awaiting the result.
            let _operation = operation;
            write_workspace(&open_db(&file)?, &store)?;
            Ok::<_, String>(store)
        })
        .await
        .map_err(|error| format!("Не удалось завершить сохранение: {error}"))??;
        Ok(self.view(saved))
    }

    fn view(&self, store: StateFile) -> AppState {
        let completion = store
            .active_account_id
            .as_ref()
            .filter(|_| store.first_run_complete)
            .and_then(|id| {
                store
                    .accounts
                    .iter()
                    .find(|account| &account.id == id)
                    .cloned()
            })
            .map(|account| {
                let profile = store.active_profile_id.as_deref().and_then(|id| {
                    store
                        .profiles
                        .iter()
                        .find(|record| record.id == id)
                        .map(|record| record.profile.clone())
                });
                Completion { account, profile }
            });
        AppState {
            settings: store.settings,
            default_paths: self.defaults.clone(),
            completion,
            profiles: store.profiles,
            accounts: store.accounts,
            microsoft_login_available: accounts::microsoft_login_available(),
            active_profile_id: store.active_profile_id,
            components: COMPONENTS,
        }
    }
}

impl StateFile {
    fn add_guest(&mut self, name: String) -> Result<String, String> {
        accounts::validate_name(&name)?;
        if let Some(account) = self.accounts.iter().find(|entry| {
            entry.kind == AccountKind::Guest && entry.name.eq_ignore_ascii_case(&name)
        }) {
            return Ok(account.id.clone());
        }
        let id = uuid::Uuid::new_v4().to_string();
        self.accounts.push(Account {
            kind: AccountKind::Guest,
            name,
            id: id.clone(),
            skin_url: None,
        });
        Ok(id)
    }

    fn find_account(&self, id: &str) -> Result<&Account, String> {
        self.accounts
            .iter()
            .find(|entry| entry.id == id)
            .ok_or_else(|| "Аккаунт не найден.".into())
    }
}

fn open_db(path: &std::path::Path) -> Result<Connection, String> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(db_error)?;
    }
    let mut connection = Connection::open(path).map_err(db_error)?;
    connection
        .busy_timeout(std::time::Duration::from_secs(5))
        .map_err(db_error)?;
    let version = connection
        .pragma_query_value(None, "user_version", |row| row.get::<_, u32>(0))
        .map_err(db_error)?;
    match version {
        SCHEMA_VERSION => {}
        0 => {
            let migration = connection
                .transaction_with_behavior(TransactionBehavior::Immediate)
                .map_err(db_error)?;
            migration.execute_batch("CREATE TABLE IF NOT EXISTS workspace (id INTEGER PRIMARY KEY CHECK(id = 1), document TEXT NOT NULL); PRAGMA user_version = 1;").map_err(db_error)?;
            migration.commit().map_err(db_error)?;
        }
        _ => return Err("Эта база eekrCraft создана несовместимой версией лаунчера.".into()),
    }
    Ok(connection)
}

fn write_workspace(connection: &Connection, store: &StateFile) -> Result<(), String> {
    let json = serde_json::to_string(store).map_err(db_error)?;
    connection.execute(
        "INSERT INTO workspace (id, document) VALUES (1, ?1) ON CONFLICT(id) DO UPDATE SET document = excluded.document",
        params![json],
    ).map_err(db_error)?;
    Ok(())
}

fn db_error(error: impl std::fmt::Display) -> String {
    format!("SQLite eekrCraft: {error}")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::{AccountKind, Loader, ProfileIcon, Theme};

    fn account() -> Account {
        Account {
            kind: AccountKind::Guest,
            name: "Player_1".into(),
            id: String::new(),
            skin_url: None,
        }
    }

    fn profile(name: &str) -> Profile {
        Profile {
            loader: Loader::Vanilla,
            minecraft: "1.21.1".into(),
            loader_version: String::new(),
            name: name.into(),
            icon: ProfileIcon::Box,
            auto_java: true,
            source: None,
            ..Profile::default()
        }
    }

    #[tokio::test]
    async fn persist_first_run_settings_and_profiles_across_instances() {
        let data = tempfile::tempdir().unwrap();
        let core = Core::new(data.path().to_owned());
        let mut settings = core.state().await.unwrap().settings;
        settings.theme = Theme::Forest;
        core.save_settings(settings).await.unwrap();

        let completed = core
            .complete_first_run(account(), Some(profile("  Первый мир  ")))
            .await
            .unwrap();
        assert!(
            completed
                .settings
                .paths
                .all()
                .iter()
                .all(|path| path.is_dir())
        );
        assert_eq!(completed.profiles.len(), 1);
        assert_eq!(completed.profiles[0].profile.name, "Первый мир");
        let first = completed.active_profile_id.unwrap();
        assert_eq!(first, completed.profiles[0].id);
        let repeated = core
            .complete_first_run(account(), Some(profile("Лишний дубль")))
            .await
            .unwrap();
        assert_eq!(repeated.profiles.len(), 1);

        let reopened = Core::new(data.path().to_owned());
        let state = reopened.state().await.unwrap();
        assert_eq!(state.settings.theme, Theme::Forest);
        assert_eq!(state.completion.unwrap().account.name, "Player_1");
        assert_eq!(state.active_profile_id.as_deref(), Some(first.as_str()));

        let saved = reopened
            .save_profile(None, profile("Второй мир"))
            .await
            .unwrap();
        let second = saved.profiles[1].id.clone();
        let selected = reopened.select_profile(second.clone()).await.unwrap();
        assert_eq!(selected.active_profile_id, Some(second.clone()));
        let updated = reopened
            .save_profile(Some(second.clone()), profile("Другой мир"))
            .await
            .unwrap();
        assert_eq!(updated.profiles[1].profile.name, "Другой мир");
        let removed = reopened.delete_profile(second).await.unwrap();
        assert_eq!(removed.active_profile_id, Some(first));
        let reset = reopened.reset_first_run().await.unwrap();
        assert!(reset.completion.is_none());
        assert_eq!(reset.profiles.len(), 1);
        assert_eq!(reset.settings.theme, Theme::Forest);
    }

    #[tokio::test]
    async fn failed_directory_creation_does_not_complete_first_run() {
        let data = tempfile::tempdir().unwrap();
        let core = Core::new(data.path().to_owned());
        let mut settings = core.state().await.unwrap().settings;
        let invalid = data.path().join("not-a-directory");
        tokio::fs::write(&invalid, "file").await.unwrap();
        settings.paths.mods = invalid.join("mods");
        core.save_settings(settings).await.unwrap();

        assert!(
            core.complete_first_run(account(), Some(profile("Первый мир")))
                .await
                .is_err()
        );
        let state = core.state().await.unwrap();
        assert!(state.completion.is_none());
        assert!(state.profiles.is_empty());
        assert!(!state.settings.paths.minecraft.exists());
    }

    #[tokio::test]
    async fn rejects_invalid_settings_and_profile_input() {
        let data = tempfile::tempdir().unwrap();
        let core = Core::new(data.path().to_owned());
        let mut settings = core.state().await.unwrap().settings;
        settings.paths.minecraft = PathBuf::from("a").join("b");
        assert!(core.save_settings(settings).await.is_err());
        assert!(core.save_profile(None, profile(" ")).await.is_err());
        assert!(core.select_profile("../profiles".into()).await.is_err());
        assert!(!data.path().join("launcher.json").exists());
    }

    #[tokio::test]
    async fn concurrent_settings_and_profile_updates_are_preserved() {
        let data = tempfile::tempdir().unwrap();
        let core = Core::new(data.path().to_owned());
        let mut settings = core.state().await.unwrap().settings;
        settings.theme = Theme::Ocean;
        let (saved_settings, saved_profile) = tokio::join!(
            core.save_settings(settings),
            core.save_profile(None, profile("Параллельное сохранение"))
        );
        saved_settings.unwrap();
        saved_profile.unwrap();
        let state = core.state().await.unwrap();
        assert_eq!(state.settings.theme, Theme::Ocean);
        assert_eq!(state.profiles.len(), 1);
    }

    #[tokio::test]
    async fn migrates_legacy_workspace_and_keeps_source_file() {
        let data = tempfile::tempdir().unwrap();
        let core = Core::new(data.path().to_owned());
        let mut settings = core.state().await.unwrap().settings;
        settings.theme = Theme::Sunset;
        let mut old = serde_json::json!({
            "schemaVersion": 1, "settings": settings, "profiles": [], "activeProfileId": null,
            "account": { "kind": "guest", "name": "LegacyGuest" }
        });
        for key in [
            "wallpaper",
            "gameBehavior",
            "restoreAfterPlay",
            "home",
            "updateChannel",
            "updateIntervalMinutes",
        ] {
            old["settings"].as_object_mut().unwrap().remove(key);
        }
        let legacy = data.path().join("launcher.json");
        storage::write_json(&legacy, &old).unwrap();
        let loaded = core.state().await.unwrap();
        assert_eq!(loaded.completion.unwrap().account.name, "LegacyGuest");
        assert_eq!(loaded.accounts.len(), 1);
        assert_eq!(loaded.settings.theme, Theme::Sunset);
        assert!(legacy.exists());
        assert!(data.path().join("launcher.sqlite3").exists());
    }

    #[tokio::test]
    async fn inventories_game_directories_without_creating_them() {
        let data = tempfile::tempdir().unwrap();
        let core = Core::new(data.path().to_owned());
        let paths = core.state().await.unwrap().settings.paths;
        let empty = core.game_inventory().await.unwrap();
        assert!(empty.mod_files.is_empty() && empty.worlds.is_empty());
        assert!(!paths.minecraft.exists());

        tokio::fs::create_dir_all(&paths.mods).await.unwrap();
        tokio::fs::write(paths.mods.join("fabric-api.JAR"), [])
            .await
            .unwrap();
        tokio::fs::write(paths.mods.join("notes.txt"), [])
            .await
            .unwrap();
        tokio::fs::create_dir(paths.mods.join("folder.jar"))
            .await
            .unwrap();
        let saves = paths.minecraft.join("saves");
        let world = saves.join("Мой мир");
        tokio::fs::create_dir_all(&world).await.unwrap();
        tokio::fs::create_dir(saves.join("Пустая папка"))
            .await
            .unwrap();
        tokio::fs::write(world.join("level.dat"), []).await.unwrap();

        let inventory = core.game_inventory().await.unwrap();
        assert_eq!(inventory.mod_files, ["fabric-api.JAR"]);
        assert_eq!(inventory.worlds, ["Мой мир"]);
    }
}
