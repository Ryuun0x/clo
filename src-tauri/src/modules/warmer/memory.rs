use std::collections::HashMap;

use serde::{Deserialize, Serialize};

use crate::app_core::{Core, Event};

const KEY: &str = "warmer.outfits";
const AREA: &str = "warmer";

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Source {
    pub user_id: i64,
    pub name: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Run {
    pub started: u64,
    pub source: Option<Source>,
    pub get_free: bool,
    pub claim_gifts: bool,
    pub ids: Vec<i64>,
    pub done: Vec<i64>,
}

impl Run {
    pub fn left(&self) -> Vec<i64> {
        self.ids
            .iter()
            .filter(|id| !self.done.contains(id))
            .copied()
            .collect()
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Memory {
    pub run: Option<Run>,
    pub dressed: HashMap<i64, u64>,
}

impl Memory {
    pub fn dressed_in_this_run(&self, user_id: i64) -> bool {
        let at = self.dressed.get(&user_id);
        self.run
            .as_ref()
            .is_some_and(|run| at.is_some_and(|at| *at >= run.started))
    }

    pub fn finish(&mut self, id: i64) {
        if let Some(run) = &mut self.run {
            run.done.push(id);
        }
        self.run.take_if(|run| run.left().is_empty());
    }
}

pub fn read(core: &Core) -> Memory {
    core.store.setting(KEY).unwrap_or_default()
}

pub fn change(core: &Core, with: impl FnOnce(&mut Memory)) -> Result<(), String> {
    let mut memory = read(core);
    with(&mut memory);
    core.store
        .set_setting(KEY, &memory)
        .map_err(|e| e.to_string())?;
    changed(core);
    Ok(())
}

pub fn changed(core: &Core) {
    core.bus
        .publish(Event::SettingsChanged { area: AREA.into() });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_interrupted_run_knows_who_is_left_after_a_restart() {
        let mut memory = Memory {
            run: Some(Run {
                started: 100,
                source: None,
                get_free: true,
                claim_gifts: true,
                ids: vec![1, 2, 3],
                done: vec![],
            }),
            dressed: HashMap::from([(20, 50), (30, 120)]),
        };
        memory.finish(1);
        let saved = serde_json::to_string(&memory).unwrap();
        let mut memory: Memory = serde_json::from_str(&saved).unwrap();
        assert_eq!(memory.run.as_ref().unwrap().left(), [2, 3]);
        assert!(!memory.dressed_in_this_run(20));
        assert!(memory.dressed_in_this_run(30));
        memory.finish(2);
        memory.finish(3);
        assert!(memory.run.is_none());
        assert!(!memory.dressed_in_this_run(30));
    }
}
