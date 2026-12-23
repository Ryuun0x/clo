use std::{fs, io, path::Path};

use serde_json::{Map, Value};

use super::{Lighter, RenderMode};

const FILE: &str = "ClientAppSettings.json";
const BACKUP: &str = "ClientAppSettings.json.clovermanager.bak";
const LAST: &str = "ClientAppSettings.json.clovermanager.last";
const MAX_FLAGS: usize = 300;

pub type Flags = Map<String, Value>;

fn on(flags: &mut Flags, name: &str, value: &str) {
    flags.insert(name.to_owned(), Value::String(value.to_owned()));
}

pub fn lighter(l: &Lighter) -> Flags {
    let mut f = Flags::new();
    if !l.enabled {
        return f;
    }
    for distance in ["", "L12", "L23", "L34"] {
        let name = format!("DFIntCSGLevelOfDetailSwitchingDistance{distance}");
        on(&mut f, &name, "0");
    }
    if let Some(samples) = l.msaa {
        on(&mut f, "FIntDebugForceMSAASamples", &samples.to_string());
    }
    if let Some(quality) = l.texture {
        on(&mut f, "DFFlagTextureQualityOverrideEnabled", "True");
        on(&mut f, "DFIntTextureQualityOverride", &quality.to_string());
    }
    match l.render_mode {
        RenderMode::Default => {}
        RenderMode::D3d11 => on(&mut f, "FFlagDebugGraphicsPreferD3D11", "True"),
        RenderMode::Vulkan => on(&mut f, "FFlagDebugGraphicsPreferVulkan", "True"),
        RenderMode::OpenGl => on(&mut f, "FFlagDebugGraphicsPreferOpenGL", "True"),
    }
    if l.gray_sky {
        on(&mut f, "FFlagDebugSkyGray", "True");
    }
    if l.no_grass {
        on(&mut f, "FIntFRMMinGrassDistance", "0");
        on(&mut f, "FIntFRMMaxGrassDistance", "0");
        on(&mut f, "FIntRenderGrassDetailStrands", "0");
    }
    if l.lowest_render {
        on(&mut f, "DFIntDebugFRMQualityLevelOverride", "1");
    }
    if l.pause_lighting {
        on(&mut f, "DFFlagDebugPauseVoxelizer", "True");
    }
    f
}

pub fn parse(text: &str) -> Result<Flags, String> {
    if text.trim().is_empty() {
        return Ok(Flags::new());
    }
    let Value::Object(flags) =
        serde_json::from_str::<Value>(text).map_err(|e| format!("FFlags must be JSON: {e}"))?
    else {
        return Err("FFlags must be a JSON object, like {\"FFlagName\": \"True\"}".into());
    };
    if flags.len() > MAX_FLAGS {
        return Err(format!("Up to {MAX_FLAGS} FFlags"));
    }
    if let Some((name, _)) = flags.iter().find(|(name, value)| {
        name.is_empty()
            || !name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
            || !(value.is_string() || value.is_number() || value.is_boolean())
    }) {
        return Err(format!(
            "{name} isn't a valid FFlag (names are letters, digits and _, values are text, numbers or true/false)"
        ));
    }
    Ok(flags)
}

fn read(path: &Path) -> String {
    fs::read_to_string(path).unwrap_or_default()
}

pub fn write(dir: &Path, ours: &Flags) -> io::Result<bool> {
    let path = dir.join(FILE);
    let current = read(&path);
    let last = read(&dir.join(LAST));
    if current != last {
        fs::create_dir_all(dir)?;
        fs::write(dir.join(BACKUP), &current)?;
    }
    let original = read(&dir.join(BACKUP));
    if ours.is_empty() {
        if current != last || last.is_empty() {
            return Ok(false);
        }
        if original.is_empty() {
            fs::remove_file(&path)?;
        } else {
            fs::write(&path, &original)?;
        }
        fs::remove_file(dir.join(LAST))?;
        return Ok(true);
    }
    let mut merged: Flags = serde_json::from_str(&original).unwrap_or_default();
    merged.extend(ours.clone());
    let text = serde_json::to_string_pretty(&Value::Object(merged)).unwrap_or_default();
    fs::create_dir_all(dir)?;
    fs::write(&path, &text)?;
    fs::write(dir.join(LAST), &text)?;
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lighter_rendering_maps_to_flags() {
        let off = Lighter {
            gray_sky: true,
            ..Lighter::default()
        };
        assert!(lighter(&off).is_empty());
        let on = Lighter {
            enabled: true,
            msaa: Some(1),
            texture: Some(0),
            render_mode: RenderMode::D3d11,
            no_grass: true,
            ..Lighter::default()
        };
        let f = lighter(&on);
        assert_eq!(f["FIntDebugForceMSAASamples"], "1");
        assert_eq!(f["DFIntTextureQualityOverride"], "0");
        assert_eq!(f["FFlagDebugGraphicsPreferD3D11"], "True");
        assert_eq!(f["FIntFRMMaxGrassDistance"], "0");
        assert!(!f.contains_key("FFlagDebugSkyGray"));
    }

    #[test]
    fn custom_flags_are_checked() {
        assert_eq!(parse(" ").unwrap().len(), 0);
        assert_eq!(
            parse(r#"{"FFlagA": "True", "DFIntB": 3}"#).unwrap().len(),
            2
        );
        assert!(parse("[1]").is_err());
        assert!(parse(r#"{"bad name": "1"}"#).is_err());
        assert!(parse(r#"{"FFlagA": {"x": 1}}"#).is_err());
        assert!(parse("{").is_err());
    }

    #[test]
    fn writes_over_the_users_flags_and_puts_them_back() {
        let dir = std::env::temp_dir().join(format!("clover-fflags-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let mut ours = Flags::new();
        on(&mut ours, "FFlagDebugSkyGray", "True");

        assert!(write(&dir, &ours).unwrap());
        assert!(read(&dir.join(FILE)).contains("FFlagDebugSkyGray"));
        assert!(write(&dir, &Flags::new()).unwrap());
        assert!(!dir.join(FILE).exists());

        fs::write(dir.join(FILE), r#"{"FFlagUser": "1"}"#).unwrap();
        write(&dir, &ours).unwrap();
        let both: Flags = serde_json::from_str(&read(&dir.join(FILE))).unwrap();
        assert_eq!(both.len(), 2);
        write(&dir, &Flags::new()).unwrap();
        assert_eq!(read(&dir.join(FILE)), r#"{"FFlagUser": "1"}"#);

        fs::write(dir.join(FILE), r#"{"FFlagUser": "2"}"#).unwrap();
        assert!(!write(&dir, &Flags::new()).unwrap());
        assert_eq!(read(&dir.join(FILE)), r#"{"FFlagUser": "2"}"#);
        fs::remove_dir_all(dir).unwrap();
    }
}
