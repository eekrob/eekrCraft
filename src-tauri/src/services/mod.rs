pub mod accounts;
pub mod analytics;
pub mod console;
pub mod core;
pub mod discover;
pub mod downloads;
pub mod launch;
pub mod mods;
pub mod packs;
pub mod performance;
pub mod profiles;
pub mod runtime;
pub mod settings;
pub mod storage;
pub mod update;
pub mod worlds;

use crate::models::ComponentStatus;

pub const COMPONENTS: &[ComponentStatus] = &[
    core::STATUS,
    launch::STATUS,
    runtime::STATUS,
    accounts::STATUS,
    profiles::STATUS,
    downloads::STATUS,
    discover::STATUS,
    mods::STATUS,
    packs::STATUS,
    storage::STATUS,
    performance::STATUS,
    settings::STATUS,
    analytics::STATUS,
    update::STATUS,
    console::STATUS,
];
