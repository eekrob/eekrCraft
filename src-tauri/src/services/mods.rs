use crate::models::{ComponentStage, ComponentStatus};
use std::path::Path;

use super::storage;

pub const STATUS: ComponentStatus = ComponentStatus {
    name: "eekrMods",
    stage: ComponentStage::Available,
};

pub fn installed(directory: &Path) -> Result<Vec<String>, String> {
    storage::list_inventory(directory, |path, metadata| {
        metadata.is_file()
            && path
                .extension()
                .is_some_and(|extension| extension.eq_ignore_ascii_case("jar"))
    })
}
