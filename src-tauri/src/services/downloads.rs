use crate::models::{ComponentStage, ComponentStatus};

pub const STATUS: ComponentStatus = ComponentStatus {
    name: "eekrDownloads",
    stage: ComponentStage::Deferred,
};
