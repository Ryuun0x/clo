use serde::{Deserialize, Serialize};

use crate::app_core::Report;

#[derive(Debug, Deserialize, PartialEq)]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum In {
    Hello {
        user_id: i64,
        place_id: Option<i64>,
        job_id: Option<String>,
        hub: Option<String>,
    },
    Beat {
        #[serde(default)]
        fps: Option<f32>,
        #[serde(default)]
        low: Option<f32>,
    },
    Report(Report),
}

#[derive(Debug, Clone, Copy, Default, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct HubSettings {
    pub render3d: bool,
    pub fps_cap: Option<u32>,
    pub anti_afk_min: Option<u32>,
    pub measure: bool,
}

#[derive(Debug, Serialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum Out {
    Apply(HubSettings),
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_hello_and_beat() {
        let hello: In = serde_json::from_str(
            r#"{"type":"hello","userId":1234567890,"placeId":42,"jobId":"abc","hub":"CloverHub"}"#,
        )
        .unwrap();
        assert_eq!(
            hello,
            In::Hello {
                user_id: 1234567890,
                place_id: Some(42),
                job_id: Some("abc".into()),
                hub: Some("CloverHub".into())
            }
        );
        assert_eq!(
            serde_json::from_str::<In>(r#"{"type":"beat"}"#).unwrap(),
            In::Beat {
                fps: None,
                low: None
            }
        );
        assert_eq!(
            serde_json::from_str::<In>(r#"{"type":"beat","fps":58.5,"low":31}"#).unwrap(),
            In::Beat {
                fps: Some(58.5),
                low: Some(31.0)
            }
        );
        let In::Report(report) = serde_json::from_str::<In>(
            r#"{"type":"report","title":"Game","stats":[{"key":"gems","label":"Gems","value":5,"earns":true}],"pulls":[]}"#,
        )
        .unwrap() else {
            panic!("not a report");
        };
        assert!(report.groups.is_none() && report.stats[0].earns);
        assert!(serde_json::from_str::<In>(r#"{"type":"run","code":"x"}"#).is_err());
    }

    #[test]
    fn writes_apply() {
        let out = Out::Apply(HubSettings {
            render3d: false,
            fps_cap: Some(10),
            anti_afk_min: Some(15),
            measure: true,
        });
        assert_eq!(
            serde_json::to_string(&out).unwrap(),
            r#"{"type":"apply","render3d":false,"fpsCap":10,"antiAfkMin":15,"measure":true}"#
        );
    }
}
