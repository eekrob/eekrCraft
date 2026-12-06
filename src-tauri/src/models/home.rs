use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum HomeRegion {
    Profile,
    Activity,
    News,
    Worlds,
    Actions,
}

const ORDER: [HomeRegion; 5] = [
    HomeRegion::Profile,
    HomeRegion::Activity,
    HomeRegion::News,
    HomeRegion::Worlds,
    HomeRegion::Actions,
];

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(default, rename_all = "camelCase")]
pub struct HomeSettings {
    order: [HomeRegion; 5],
    show_news: bool,
    show_activity: bool,
    show_worlds: bool,
    sidebar: u8,
    wave: u8,
    bulge: u8,
    flyout_speed: u8,
}

impl Default for HomeSettings {
    fn default() -> Self {
        Self {
            order: ORDER,
            show_news: true,
            show_activity: true,
            show_worlds: true,
            sidebar: 100,
            wave: 100,
            bulge: 100,
            flyout_speed: 100,
        }
    }
}

impl HomeSettings {
    pub fn validate(&self) -> Result<(), String> {
        if !ORDER.iter().all(|region| self.order.contains(region))
            || !(85..=125).contains(&self.sidebar)
            || self.wave > 140
            || self.bulge > 100
            || !(25..=200).contains(&self.flyout_speed)
        {
            return Err("Не удалось прочитать параметры главного экрана.".into());
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn loads_defaults_and_rejects_duplicate_regions() {
        let mut settings: HomeSettings = serde_json::from_str("{}").unwrap();
        assert_eq!(settings.order, ORDER);
        assert!(settings.validate().is_ok());
        settings.order[0] = HomeRegion::News;
        assert!(settings.validate().is_err());
    }
}
