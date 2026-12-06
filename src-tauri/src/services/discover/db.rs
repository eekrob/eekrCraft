use std::path::Path;

use rusqlite::{Connection, OptionalExtension, params};
use serde::{Serialize, de::DeserializeOwned};

use super::model::{InstalledProject, RecentProject, TransferRecord, TransferStatus};

pub fn open(path: &Path) -> Result<Connection, String> {
    let db = Connection::open(path).map_err(error)?;
    db.busy_timeout(std::time::Duration::from_secs(5))
        .map_err(error)?;
    db.execute_batch(
        "PRAGMA journal_mode = WAL;
         CREATE TABLE IF NOT EXISTS cache (
             key TEXT PRIMARY KEY, body BLOB NOT NULL, recorded INTEGER NOT NULL
         );
         CREATE TABLE IF NOT EXISTS projects (
             id TEXT NOT NULL, kind TEXT NOT NULL, info TEXT NOT NULL,
             favorite INTEGER NOT NULL DEFAULT 0, viewed INTEGER NOT NULL DEFAULT 0,
             PRIMARY KEY (id, kind)
         );
         CREATE TABLE IF NOT EXISTS installed (
             profile TEXT NOT NULL, id TEXT NOT NULL, path TEXT NOT NULL,
             info TEXT NOT NULL, recorded INTEGER NOT NULL,
             PRIMARY KEY (profile, id, path)
         );
         CREATE TABLE IF NOT EXISTS update_exclusions (
             profile TEXT NOT NULL, id TEXT NOT NULL,
             PRIMARY KEY (profile, id)
         );
         CREATE TABLE IF NOT EXISTS transfers (
             sequence INTEGER PRIMARY KEY,
             id TEXT NOT NULL UNIQUE,
             record TEXT NOT NULL
         );",
    )
    .map_err(error)?;
    for mut item in transfers(&db)? {
        if item.status == TransferStatus::Running {
            item.status = TransferStatus::Failed;
            item.error = Some("Работа лаунчера прервана. Запустите загрузку заново.".into());
            put_transfer(&db, &item)?;
        }
    }
    Ok(db)
}

pub fn transfers(db: &Connection) -> Result<Vec<TransferRecord>, String> {
    let mut statement = db
        .prepare("SELECT record FROM transfers ORDER BY sequence DESC")
        .map_err(error)?;
    let rows = statement
        .query_map([], |row| row.get::<_, String>(0))
        .map_err(error)?;
    rows.map(|row| parse(&row.map_err(error)?)).collect()
}

pub fn put_transfer(db: &Connection, transfer: &TransferRecord) -> Result<(), String> {
    db.execute(
        "INSERT INTO transfers (id, record) VALUES (?1, ?2)
         ON CONFLICT(id) DO UPDATE SET record=excluded.record",
        params![transfer.id, json(transfer)?],
    )
    .map_err(error)?;
    db.execute(
        "DELETE FROM transfers WHERE sequence IN (
             SELECT sequence FROM transfers ORDER BY sequence DESC LIMIT -1 OFFSET 50
         )",
        [],
    )
    .map_err(error)?;
    Ok(())
}

pub fn get_cache(db: &Connection, key: &str) -> Option<(Vec<u8>, i64)> {
    db.query_row(
        "SELECT body, unixepoch() - recorded FROM cache WHERE key = ?1",
        [key],
        |row| Ok((row.get(0)?, row.get(1)?)),
    )
    .ok()
}

pub fn put_cache(db: &Connection, key: &str, body: &[u8]) {
    let _ = db.execute(
        "INSERT INTO cache(key, body, recorded) VALUES (?1, ?2, unixepoch())
         ON CONFLICT(key) DO UPDATE SET body=excluded.body, recorded=excluded.recorded",
        params![key, body],
    );
    let _ = db.execute(
        "DELETE FROM cache WHERE key IN (
             SELECT key FROM (
                 SELECT key, ROW_NUMBER() OVER (ORDER BY recorded DESC, key) AS sequence,
                        SUM(length(body)) OVER (ORDER BY recorded DESC, key) AS total_bytes
                 FROM cache
             ) WHERE sequence > 400 OR total_bytes > 67108864
         )",
        [],
    );
}

pub fn project(
    db: &Connection,
    item: &RecentProject,
    favorite: Option<bool>,
) -> Result<(), String> {
    let info = json(item)?;
    match favorite {
        Some(favorite) => db.execute(
            "INSERT INTO projects(id, kind, info, favorite) VALUES (?1,?2,?3,?4)
             ON CONFLICT(id,kind) DO UPDATE SET favorite=excluded.favorite, info=excluded.info",
            params![item.id, item.kind.api(), info, favorite],
        ),
        None => db.execute(
            "INSERT INTO projects(id, kind, info, viewed) VALUES (?1,?2,?3,unixepoch())
             ON CONFLICT(id,kind) DO UPDATE SET viewed=excluded.viewed, info=excluded.info",
            params![item.id, item.kind.api(), info],
        ),
    }
    .map_err(error)?;
    Ok(())
}

pub fn projects(db: &Connection, favorite: bool) -> Result<Vec<RecentProject>, String> {
    let sql = if favorite {
        "SELECT info FROM projects WHERE favorite = 1 ORDER BY viewed DESC, id LIMIT 250"
    } else {
        "SELECT info FROM projects WHERE viewed > 0 ORDER BY viewed DESC, id LIMIT 100"
    };
    let mut statement = db.prepare(sql).map_err(error)?;
    let rows = statement
        .query_map([], |row| row.get::<_, String>(0))
        .map_err(error)?;
    rows.map(|row| parse(&row.map_err(error)?)).collect()
}

pub fn installed(db: &Connection, profile: &str) -> Result<Vec<InstalledProject>, String> {
    let mut statement = db
        .prepare("SELECT info FROM installed WHERE profile = ?1 ORDER BY recorded DESC, path")
        .map_err(error)?;
    let rows = statement
        .query_map([profile], |row| row.get::<_, String>(0))
        .map_err(error)?;
    rows.map(|row| parse(&row.map_err(error)?)).collect()
}

pub fn update_exclusions(db: &Connection, profile: &str) -> Result<Vec<String>, String> {
    let mut statement = db
        .prepare("SELECT id FROM update_exclusions WHERE profile = ?1")
        .map_err(error)?;
    let rows = statement
        .query_map([profile], |row| row.get::<_, String>(0))
        .map_err(error)?;
    rows.map(|row| row.map_err(error)).collect()
}

pub fn skip_update(db: &Connection, profile: &str, id: &str, excluded: bool) -> Result<(), String> {
    if excluded {
        db.execute(
            "INSERT OR IGNORE INTO update_exclusions(profile, id) VALUES (?1, ?2)",
            params![profile, id],
        )
    } else {
        db.execute(
            "DELETE FROM update_exclusions WHERE profile = ?1 AND id = ?2",
            params![profile, id],
        )
    }
    .map_err(error)?;
    Ok(())
}

pub fn put_installed(
    db: &Connection,
    profile: &str,
    entry: &InstalledProject,
    old: Option<&InstalledProject>,
) -> Result<(), String> {
    if let Some(old) = old {
        db.execute(
            "DELETE FROM installed WHERE profile = ?1 AND id = ?2 AND path = ?3",
            params![profile, old.id, old.path],
        )
        .map_err(error)?;
    }
    let occupied = db
        .query_row(
            "SELECT id FROM installed WHERE profile = ?1 AND path = ?2 LIMIT 1",
            params![profile, entry.path],
            |row| row.get::<_, String>(0),
        )
        .optional()
        .map_err(error)?;
    if occupied.is_some_and(|id| id != entry.id) {
        return Err(format!("«{}» уже принадлежит другому проекту.", entry.path));
    }
    db.execute(
        "INSERT INTO installed (profile, id, path, info, recorded)
         VALUES (?1, ?2, ?3, ?4, unixepoch())
         ON CONFLICT(profile, id, path) DO UPDATE SET info=excluded.info, recorded=excluded.recorded",
        params![profile, entry.id, entry.path, json(entry)?],
    )
    .map_err(error)?;
    Ok(())
}

fn error(cause: rusqlite::Error) -> String {
    format!("Не удалось открыть библиотеку Modrinth: {cause}")
}

fn parse<T: DeserializeOwned>(source: &str) -> Result<T, String> {
    serde_json::from_str(source).map_err(|error| error.to_string())
}

fn json(value: &impl Serialize) -> Result<String, String> {
    serde_json::to_string(value).map_err(|error| error.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_completed_transfers_and_marks_interrupted_jobs_on_restart() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("modrinth.sqlite3");
        let database = open(&path).unwrap();
        let mut job = TransferRecord {
            id: "first".into(),
            label: "Completed".into(),
            status: TransferStatus::Running,
            progress: None,
            error: None,
        };
        put_transfer(&database, &job).unwrap();
        job.status = TransferStatus::Succeeded;
        put_transfer(&database, &job).unwrap();
        job.id = "second".into();
        job.status = TransferStatus::Running;
        put_transfer(&database, &job).unwrap();
        drop(database);

        let database = open(&path).unwrap();
        let history = transfers(&database).unwrap();
        assert_eq!(history.len(), 2);
        assert_eq!(history[0].status, TransferStatus::Failed);
        assert!(history[0].error.is_some());
        assert_eq!(history[1].status, TransferStatus::Succeeded);
    }
}
