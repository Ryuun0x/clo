use serde::{Deserialize, Serialize};

use crate::app_core::Store;
use crate::modules::performance::{CPU_LIMITS, FPS_CAPS, Priority};

#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", default)]
pub struct Overrides {
    pub fps_cap: Option<u32>,
    pub lowest_graphics: Option<bool>,
    pub hide_3d: Option<bool>,
    pub priority: Option<Priority>,
    pub cpu_limit: Option<u32>,
    pub start_tiny: Option<bool>,
    pub mute: Option<bool>,
    pub rejoin: Option<bool>,
}

pub const NO_LIMIT: u32 = 0;

impl Overrides {
    pub fn validate(&self) -> Result<(), String> {
        let ok = |value: Option<u32>, allowed: &[u32]| {
            value.is_none_or(|v| v == NO_LIMIT || allowed.contains(&v))
        };
        if !ok(self.fps_cap, &FPS_CAPS) {
            return Err("Pick one of the FPS caps shown".into());
        }
        if !ok(self.cpu_limit, &CPU_LIMITS) {
            return Err("Pick one of the CPU limits shown".into());
        }
        Ok(())
    }
}

pub fn of_user(store: &Store, user_id: i64) -> Overrides {
    super::repo::overrides_of_user(store, user_id).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_known_values_are_accepted_and_missing_means_follow() {
        assert_eq!(
            serde_json::from_str::<Overrides>("{}").unwrap(),
            Overrides::default()
        );
        let with = |fps_cap, cpu_limit| Overrides {
            fps_cap,
            cpu_limit,
            ..Overrides::default()
        };
        assert!(with(Some(NO_LIMIT), Some(NO_LIMIT)).validate().is_ok());
        assert!(with(Some(10), Some(25)).validate().is_ok());
        assert!(with(Some(11), None).validate().is_err());
        assert!(with(None, Some(33)).validate().is_err());
    }
}
