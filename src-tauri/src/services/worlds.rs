use std::cmp::Reverse;
use std::path::Path;

use super::storage;

pub fn local(minecraft_directory: &Path) -> Result<Vec<String>, String> {
    storage::list_inventory(&minecraft_directory.join("saves"), |path, metadata| {
        metadata.is_dir() && storage::is_inventory_file(&path.join("level.dat"))
    })
}

pub fn recent(minecraft_directory: &Path) -> Result<Vec<String>, String> {
    let saves = minecraft_directory.join("saves");
    let mut worlds = local(minecraft_directory)?;
    worlds.sort_by_cached_key(|world| {
        Reverse(
            std::fs::symlink_metadata(saves.join(world).join("level.dat"))
                .and_then(|metadata| metadata.modified())
                .ok(),
        )
    });
    Ok(worlds)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        fs::{self, File, FileTimes},
        time::{Duration, UNIX_EPOCH},
    };

    #[test]
    fn lists_recent_worlds_without_changing_library_order() {
        let game = tempfile::tempdir().unwrap();
        for (name, minutes) in [("First", 1), ("Last", 2)] {
            let world = game.path().join("saves").join(name);
            fs::create_dir_all(&world).unwrap();
            File::create(world.join("level.dat"))
                .unwrap()
                .set_times(
                    FileTimes::new().set_modified(UNIX_EPOCH + Duration::from_secs(minutes * 60)),
                )
                .unwrap();
        }
        assert_eq!(local(game.path()).unwrap(), ["First", "Last"]);
        assert_eq!(recent(game.path()).unwrap(), ["Last", "First"]);
    }
}
