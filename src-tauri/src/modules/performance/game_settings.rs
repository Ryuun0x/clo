use std::{
    fs, io,
    path::{Path, PathBuf},
};

use super::Perf;

pub const LOWEST_QUALITY: &str = "1";
const KEYS: [(&str, &str); 3] = [
    ("int", "FramerateCap"),
    ("token", "SavedQualityLevel"),
    ("int", "GraphicsQualityLevel"),
];

fn get<'a>(xml: &'a str, kind: &str, name: &str) -> Option<&'a str> {
    let open = format!("<{kind} name=\"{name}\">");
    let start = xml.find(&open)? + open.len();
    Some(&xml[start..start + xml[start..].find("</")?])
}

pub fn restore(xml: &str, original: &str) -> String {
    KEYS.iter().fold(xml.to_owned(), |out, (kind, name)| {
        get(original, kind, name)
            .and_then(|value| set(&out, kind, name, value))
            .unwrap_or(out)
    })
}

fn set(xml: &str, kind: &str, name: &str, value: &str) -> Option<String> {
    let open = format!("<{kind} name=\"{name}\">");
    let Some(found) = xml.find(&open) else {
        let at = xml.find("</Properties>")?;
        return Some(format!(
            "{}{open}{value}</{kind}>\n{}",
            &xml[..at],
            &xml[at..]
        ));
    };
    let start = found + open.len();
    let end = start + xml[start..].find("</")?;
    Some(format!("{}{value}{}", &xml[..start], &xml[end..]))
}

pub fn apply(xml: &str, perf: &Perf) -> String {
    let mut out = xml.to_owned();
    let mut edit = |kind: &str, name: &str, value: &str| {
        if let Some(next) = set(&out, kind, name, value) {
            out = next;
        }
    };
    if let Some(fps) = perf.fps_cap {
        edit("int", "FramerateCap", &fps.to_string());
    }
    if perf.lowest_graphics {
        edit("token", "SavedQualityLevel", LOWEST_QUALITY);
        edit("int", "GraphicsQualityLevel", LOWEST_QUALITY);
    }
    out
}

fn settings_file(dir: &Path) -> Option<PathBuf> {
    fs::read_dir(dir)
        .ok()?
        .flatten()
        .filter_map(|e| {
            let name = e.file_name().into_string().ok()?;
            let version: u32 = name
                .strip_prefix("GlobalBasicSettings_")?
                .strip_suffix(".xml")?
                .parse()
                .ok()?;
            Some((version, e.path()))
        })
        .max_by_key(|(version, _)| *version)
        .map(|(_, path)| path)
}

pub fn write(dir: &Path, perf: &Perf) -> io::Result<bool> {
    let Some(path) = settings_file(dir) else {
        return Ok(false);
    };
    let xml = fs::read_to_string(&path)?;
    let backup = path.with_extension("xml.clovermanager.bak");
    let original = fs::read_to_string(&backup).ok();
    let base = original.as_ref().map_or(xml.clone(), |o| restore(&xml, o));
    let next = apply(&base, perf);
    if next == xml {
        return Ok(false);
    }
    if original.is_none() {
        fs::copy(&path, &backup)?;
    }
    replace(&path, &next)
}

pub fn write_original(dir: &Path) -> io::Result<bool> {
    let Some(path) = settings_file(dir) else {
        return Ok(false);
    };
    let backup = path.with_extension("xml.clovermanager.bak");
    if !backup.exists() {
        return Ok(false);
    }
    let xml = fs::read_to_string(&path)?;
    let next = restore(&xml, &fs::read_to_string(backup)?);
    if next == xml {
        return Ok(false);
    }
    replace(&path, &next)
}

pub fn put_back(dir: &Path) -> io::Result<bool> {
    let changed = write_original(dir)?;
    if let Some(path) = settings_file(dir) {
        let backup = path.with_extension("xml.clovermanager.bak");
        if backup.exists() {
            set_read_only(&backup, false)?;
            fs::remove_file(backup)?;
        }
    }
    Ok(changed)
}

fn set_read_only(path: &Path, on: bool) -> io::Result<()> {
    let mut permissions = fs::metadata(path)?.permissions();
    if permissions.readonly() != on {
        permissions.set_readonly(on);
        fs::set_permissions(path, permissions)?;
    }
    Ok(())
}

fn replace(path: &Path, next: &str) -> io::Result<bool> {
    let temp = path.with_extension("xml.clovermanager.tmp");
    fs::write(&temp, next)?;
    let read_only = fs::metadata(path)?.permissions().readonly();
    set_read_only(path, false)?;
    let moved = fs::rename(&temp, path);
    set_read_only(path, read_only)?;
    moved.map(|()| true)
}

#[cfg(test)]
mod tests {
    use super::*;

    const XML: &str = r#"<Properties>
      <int name="FramerateCap">60</int>
      <token name="GraphicsOptimizationMode">1</token>
      <int name="GraphicsQualityLevel">0</int>
      <token name="SavedQualityLevel">0</token>
    </Properties>"#;

    #[test]
    fn sets_only_what_is_asked() {
        let fps = Perf {
            fps_cap: Some(30),
            ..Perf::default()
        };
        let out = apply(XML, &fps);
        assert!(out.contains(r#"<int name="FramerateCap">30</int>"#));
        assert!(out.contains(r#"<token name="SavedQualityLevel">0</token>"#));
        assert_eq!(apply(XML, &Perf::default()), XML);
    }

    #[test]
    fn low_caps_are_written_as_is_and_restore_puts_back_the_original() {
        let low = Perf {
            fps_cap: Some(10),
            lowest_graphics: true,
            ..Perf::default()
        };
        let tuned = apply(XML, &low);
        assert!(tuned.contains(r#"<int name="FramerateCap">10</int>"#));
        assert_eq!(restore(&tuned, XML), XML);
        let bare = XML.replace("      <int name=\"FramerateCap\">60</int>\n", "");
        assert!(apply(&bare, &low).contains("<int name=\"FramerateCap\">10</int>\n</Properties>"));
    }

    #[test]
    fn lowest_graphics_sets_both_levels() {
        let low = Perf {
            lowest_graphics: true,
            ..Perf::default()
        };
        let out = apply(XML, &low);
        assert!(out.contains(r#"<token name="SavedQualityLevel">1</token>"#));
        assert!(out.contains(r#"<int name="GraphicsQualityLevel">1</int>"#));
        assert!(out.contains(r#"<token name="GraphicsOptimizationMode">1</token>"#));
    }

    #[test]
    #[ignore = "reads this PC's Roblox settings"]
    fn a_copy_of_the_real_file_changes_only_three_values() {
        let real = settings_file(&super::super::roblox_dir()).expect("no Roblox settings file");
        let xml = fs::read_to_string(real).unwrap();
        let perf = Perf {
            fps_cap: Some(30),
            lowest_graphics: true,
            ..Perf::default()
        };
        let out = apply(&xml, &perf);
        let changed: Vec<_> = xml
            .lines()
            .zip(out.lines())
            .filter(|(a, b)| a != b)
            .map(|(_, b)| b.trim())
            .collect();
        assert_eq!(xml.lines().count(), out.lines().count());
        assert_eq!(
            changed,
            [
                r#"<int name="FramerateCap">30</int>"#,
                r#"<int name="GraphicsQualityLevel">1</int>"#,
                r#"<token name="SavedQualityLevel">1</token>"#,
            ]
        );
    }

    #[test]
    fn a_read_only_file_is_changed_put_back_and_stays_read_only() {
        let dir = std::env::temp_dir().join(format!("clover-gbs-ro-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("GlobalBasicSettings_13.xml");
        fs::write(&path, XML).unwrap();
        set_read_only(&path, true).unwrap();
        let perf = Perf {
            fps_cap: Some(10),
            ..Perf::default()
        };
        assert!(write(&dir, &perf).unwrap());
        assert!(fs::read_to_string(&path).unwrap().contains(">10<"));
        assert!(fs::metadata(&path).unwrap().permissions().readonly());
        assert!(put_back(&dir).unwrap());
        assert_eq!(fs::read_to_string(&path).unwrap(), XML);
        assert!(fs::metadata(&path).unwrap().permissions().readonly());
        assert!(!path.with_extension("xml.clovermanager.bak").exists());
        assert!(!put_back(&dir).unwrap());
        set_read_only(&path, false).unwrap();
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn writes_the_newest_file_once_with_a_backup() {
        let dir = std::env::temp_dir().join(format!("clover-gbs-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("GlobalBasicSettings_12.xml"), XML).unwrap();
        fs::write(dir.join("GlobalBasicSettings_13.xml"), XML).unwrap();
        fs::write(dir.join("GlobalBasicSettings_13_Studio.xml"), XML).unwrap();
        let perf = Perf {
            fps_cap: Some(30),
            lowest_graphics: true,
            ..Perf::default()
        };

        assert!(write(&dir, &perf).unwrap());
        assert!(!write(&dir, &perf).unwrap());
        let uncapped = Perf {
            fps_cap: None,
            ..perf.clone()
        };
        assert!(write(&dir, &uncapped).unwrap());
        assert!(
            fs::read_to_string(dir.join("GlobalBasicSettings_13.xml"))
                .unwrap()
                .contains(r#"<int name="FramerateCap">60</int>"#)
        );
        assert!(write(&dir, &perf).unwrap());
        let read = |name: &str| fs::read_to_string(dir.join(name)).unwrap();
        assert!(read("GlobalBasicSettings_13.xml").contains(">30<"));
        assert_eq!(read("GlobalBasicSettings_12.xml"), XML);
        assert_eq!(read("GlobalBasicSettings_13_Studio.xml"), XML);
        assert_eq!(read("GlobalBasicSettings_13.xml.clovermanager.bak"), XML);
        fs::remove_dir_all(dir).unwrap();
    }
}
