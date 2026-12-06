use crate::{
    models::{AccountKind, unix_now},
    services::core::Core,
};
use rusqlite::{Connection, OptionalExtension, TransactionBehavior, params};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    fs::File,
    io::{Cursor, Read},
    path::PathBuf,
    time::Duration,
};
use tauri::{AppHandle, Emitter, Manager, State, WebviewWindow, ipc};
use tauri_plugin_dialog::DialogExt;
use tokio::sync::oneshot;

const MAX_FILE: u64 = 512 * 1024;
const CHANGED: &str = "launcher-skin-changed";

#[derive(Clone, Copy, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum SkinModel {
    Classic,
    Slim,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SkinEntry {
    id: String,
    name: String,
    height: u32,
    favorite: bool,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SkinLibrary {
    items: Vec<SkinEntry>,
    selected_id: Option<String>,
    model: SkinModel,
    recent: Vec<String>,
}

fn db_error(error: impl std::fmt::Display) -> String {
    format!("Не удалось открыть библиотеку скинов: {error}")
}

async fn query<T: Send + 'static>(
    app: &AppHandle,
    operation: impl FnOnce(&mut Connection) -> Result<T, String> + Send + 'static,
) -> Result<T, String> {
    let path = app
        .path()
        .app_local_data_dir()
        .map_err(db_error)?
        .join("skins.sqlite3");
    tokio::task::spawn_blocking(move || {
        std::fs::create_dir_all(path.parent().ok_or("Папка приложения недоступна.")?).map_err(db_error)?;
        let mut connection = Connection::open(path).map_err(db_error)?;
        connection.busy_timeout(Duration::from_secs(5)).map_err(db_error)?;
        connection.execute_batch(
            "PRAGMA foreign_keys=ON;
             CREATE TABLE IF NOT EXISTS skin (id TEXT PRIMARY KEY, name TEXT NOT NULL, height INTEGER NOT NULL,
               favorite INTEGER NOT NULL DEFAULT 0, imported INTEGER NOT NULL, png BLOB NOT NULL);
             CREATE TABLE IF NOT EXISTS selection (account_id TEXT PRIMARY KEY,
               skin_id TEXT NOT NULL REFERENCES skin(id) ON DELETE CASCADE, model TEXT NOT NULL);
             CREATE TABLE IF NOT EXISTS recent (account_id TEXT NOT NULL,
               skin_id TEXT NOT NULL REFERENCES skin(id) ON DELETE CASCADE, used INTEGER NOT NULL,
               PRIMARY KEY(account_id, skin_id));",
        ).map_err(db_error)?;
        operation(&mut connection)
    }).await.map_err(db_error)?
}

fn valid_id(id: &str) -> bool {
    id.len() == 64
        && id
            .bytes()
            .all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f'))
}

fn validate_png(source: Vec<u8>) -> Result<(u32, Vec<u8>), String> {
    let mut decoder = png::Decoder::new(Cursor::new(source));
    decoder.set_limits(png::Limits {
        bytes: MAX_FILE as usize,
    });
    decoder.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
    let decode_error = |_| "Выберите корректный PNG-файл скина.".to_string();
    let mut reader = decoder.read_info().map_err(decode_error)?;
    let info = reader.info();
    if info.width != 64 || !matches!(info.height, 32 | 64) || info.animation_control.is_some() {
        return Err("Размер скина должен быть 64×64 или 64×32 пикселя.".into());
    }
    let mut pixels = vec![
        0;
        reader
            .output_buffer_size()
            .ok_or("Не удалось прочитать пиксели скина.")?
    ];
    let frame = reader.next_frame(&mut pixels).map_err(decode_error)?;
    reader.finish().map_err(decode_error)?;
    let mut encoded = Vec::new();
    {
        let mut encoder = png::Encoder::new(&mut encoded, frame.width, frame.height);
        encoder.set_color(frame.color_type);
        encoder.set_depth(frame.bit_depth);
        encoder
            .write_header()
            .and_then(|mut writer| writer.write_image_data(&pixels[..frame.buffer_size()]))
            .map_err(|error| format!("Не удалось сохранить PNG: {error}"))?;
    }
    Ok((frame.height, encoded))
}

fn import(connection: &Connection, path: PathBuf) -> Result<String, String> {
    let file = File::open(&path).map_err(db_error)?;
    if !file.metadata().map_err(db_error)?.is_file() {
        return Err("Выберите PNG-файл скина.".into());
    }
    let mut source = Vec::new();
    file.take(MAX_FILE + 1)
        .read_to_end(&mut source)
        .map_err(db_error)?;
    if source.len() as u64 > MAX_FILE {
        return Err("PNG-файл скина слишком велик.".into());
    }
    let (height, png) = validate_png(source)?;
    let id = Sha256::digest(&png)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect::<String>();
    let name = path
        .file_stem()
        .and_then(|name| name.to_str())
        .unwrap_or("Скин")
        .chars()
        .filter(|character| !character.is_control())
        .take(100)
        .collect::<String>();
    connection
        .execute(
            "INSERT OR IGNORE INTO skin (id,name,height,imported,png) VALUES (?1,?2,?3,?4,?5)",
            params![
                id,
                name.trim(),
                height,
                i64::try_from(unix_now()).unwrap_or(i64::MAX),
                png
            ],
        )
        .map_err(db_error)?;
    Ok(id)
}

#[tauri::command]
pub async fn skin_library(
    app: AppHandle,
    account_id: Option<String>,
) -> Result<SkinLibrary, String> {
    query(&app, move |connection| {
        let mut statement = connection.prepare(
            "SELECT id,name,height,favorite FROM skin ORDER BY favorite DESC, imported DESC, name ASC",
        ).map_err(db_error)?;
        let items = statement.query_map([], |row| Ok(SkinEntry {
            id: row.get(0)?, name: row.get(1)?, height: row.get(2)?, favorite: row.get(3)?,
        })).map_err(db_error)?.collect::<Result<Vec<_>, _>>().map_err(db_error)?;
        let mut selected_id = None;
        let mut model = SkinModel::Classic;
        let mut recent = Vec::new();
        if let Some(account) = account_id {
            if let Some((id, kind)) = connection.query_row(
                "SELECT skin_id,model FROM selection WHERE account_id=?1", [&account],
                |row| Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?)),
            ).optional().map_err(db_error)? {
                selected_id = Some(id);
                if kind == "slim" { model = SkinModel::Slim; }
            }
            let mut history = connection.prepare(
                "SELECT skin_id FROM recent WHERE account_id=?1 ORDER BY used DESC, rowid DESC LIMIT 20",
            ).map_err(db_error)?;
            recent = history.query_map([account], |row| row.get(0)).map_err(db_error)?
                .collect::<Result<Vec<_>, _>>().map_err(db_error)?;
        }
        Ok(SkinLibrary { items, selected_id, model, recent })
    }).await
}

#[tauri::command]
pub async fn skin_import(app: AppHandle, window: WebviewWindow) -> Result<Option<String>, String> {
    let (sender, receiver) = oneshot::channel();
    window
        .dialog()
        .file()
        .set_parent(&window)
        .set_title("Импорт скина")
        .add_filter("Скин Minecraft (PNG)", &["png"])
        .pick_file(move |file| {
            let _ = sender.send(file);
        });
    let Some(file) = receiver.await.map_err(db_error)? else {
        return Ok(None);
    };
    let path = file.into_path().map_err(db_error)?;
    let id = query(&app, move |connection| import(connection, path)).await?;
    Ok(Some(id))
}

#[tauri::command]
pub async fn skin_image(app: AppHandle, id: String) -> Result<ipc::Response, String> {
    if !valid_id(&id) {
        return Err("Скин не найден.".into());
    }
    let png: Vec<u8> = query(&app, move |connection| {
        connection
            .query_row("SELECT png FROM skin WHERE id=?1", [id], |row| row.get(0))
            .optional()
            .map_err(db_error)?
            .ok_or_else(|| "Скин не найден.".into())
    })
    .await?;
    Ok(ipc::Response::new(png))
}

#[tauri::command]
pub async fn skin_select(
    app: AppHandle,
    core: State<'_, Core>,
    account_id: String,
    id: Option<String>,
    model: Option<SkinModel>,
) -> Result<(), String> {
    if !core
        .state()
        .await?
        .accounts
        .iter()
        .any(|entry| entry.id == account_id && entry.kind == AccountKind::Guest)
    {
        return Err("Локальный скин можно назначить гостевому аккаунту.".into());
    }
    query(&app, move |connection| {
        let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate).map_err(db_error)?;
        if let Some(id) = id {
            if !valid_id(&id) { return Err("Скин не найден.".into()); }
            let height = transaction.query_row("SELECT height FROM skin WHERE id=?1", [&id], |row| row.get::<_, u32>(0))
                .optional().map_err(db_error)?.ok_or("Скин не найден.")?;
            let model = if height == 64 && matches!(model, Some(SkinModel::Slim)) { "slim" } else { "classic" };
            transaction.execute(
                "INSERT INTO selection VALUES (?1,?2,?3) ON CONFLICT(account_id)
                 DO UPDATE SET skin_id=excluded.skin_id,model=excluded.model",
                params![account_id, id, model],
            ).map_err(db_error)?;
            transaction.execute(
                "INSERT INTO recent VALUES (?1,?2,(SELECT COALESCE(MAX(used),0)+1 FROM recent WHERE account_id=?1))
                 ON CONFLICT(account_id,skin_id) DO UPDATE SET used=excluded.used",
                params![account_id, id],
            ).map_err(db_error)?;
        } else {
            transaction.execute("DELETE FROM selection WHERE account_id=?1", [account_id]).map_err(db_error)?;
        }
        transaction.commit().map_err(db_error)
    }).await?;
    let _ = app.emit(CHANGED, ());
    Ok(())
}

#[tauri::command]
pub async fn skin_favorite(app: AppHandle, id: String, favorite: bool) -> Result<(), String> {
    if !valid_id(&id) {
        return Err("Скин не найден.".into());
    }
    query(&app, move |connection| {
        connection
            .execute(
                "UPDATE skin SET favorite=?1 WHERE id=?2",
                params![favorite, id],
            )
            .map_err(db_error)?;
        Ok(())
    })
    .await
}

#[tauri::command]
pub async fn skin_remove(app: AppHandle, id: String) -> Result<(), String> {
    if !valid_id(&id) {
        return Err("Скин не найден.".into());
    }
    query(&app, move |connection| {
        connection
            .execute("DELETE FROM skin WHERE id=?1", [id])
            .map_err(db_error)?;
        Ok(())
    })
    .await?;
    let _ = app.emit(CHANGED, ());
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn png(width: u32, height: u32) -> Vec<u8> {
        let mut bytes = Vec::new();
        let mut encoder = png::Encoder::new(&mut bytes, width, height);
        encoder.set_color(png::ColorType::Rgba);
        let mut writer = encoder.write_header().unwrap();
        writer
            .write_image_data(&vec![255; (width * height * 4) as usize])
            .unwrap();
        writer.finish().unwrap();
        bytes
    }

    #[test]
    fn accepts_the_two_skin_dimensions_and_reencodes() {
        for height in [32, 64] {
            let (decoded_height, clean) = validate_png(png(64, height)).unwrap();
            assert_eq!(decoded_height, height);
            assert_eq!(validate_png(clean).unwrap().0, height);
        }
    }

    #[test]
    fn rejects_wrong_dimensions_and_non_png() {
        assert!(validate_png(png(128, 64)).is_err());
        assert!(validate_png(b"invalid file".to_vec()).is_err());
    }
}
