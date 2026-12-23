use std::{
    fs,
    path::{Path, PathBuf},
    time::SystemTime,
};

const EXE: &str = "RobloxPlayerBeta.exe";

pub fn find() -> Option<PathBuf> {
    let mut roots = Vec::new();
    if let Some(local) = std::env::var_os("LOCALAPPDATA") {
        for app in ["Fishstrap", "Bloxstrap", "Roblox"] {
            roots.push(Path::new(&local).join(app).join("Versions"));
        }
    }
    if let Some(pf) = std::env::var_os("ProgramFiles(x86)") {
        roots.push(Path::new(&pf).join("Roblox").join("Versions"));
    }
    newest(&roots)
}

fn newest(roots: &[PathBuf]) -> Option<PathBuf> {
    roots
        .iter()
        .filter_map(|root| fs::read_dir(root).ok())
        .flatten()
        .flatten()
        .map(|entry| entry.path().join(EXE))
        .filter_map(|exe| {
            let modified = fs::metadata(&exe).and_then(|m| m.modified()).ok()?;
            Some((modified, exe))
        })
        .max_by_key(|(modified, _): &(SystemTime, PathBuf)| *modified)
        .map(|(_, exe)| exe)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{fs::File, time::Duration};

    #[test]
    fn picks_the_newest_player_across_roots() {
        let base = std::env::temp_dir().join(format!("clover-player-test-{}", std::process::id()));
        let a = base.join("a").join("Versions");
        let b = base.join("b").join("Versions");
        for dir in [
            a.join("version-old"),
            b.join("version-new"),
            b.join("version-empty"),
        ] {
            fs::create_dir_all(dir).unwrap();
        }
        let old = a.join("version-old").join(EXE);
        let new = b.join("version-new").join(EXE);
        let now = SystemTime::now();
        File::create(&old)
            .unwrap()
            .set_modified(now - Duration::from_secs(3600))
            .unwrap();
        File::create(&new).unwrap().set_modified(now).unwrap();

        assert_eq!(newest(&[a, b, base.join("missing")]), Some(new));
        fs::remove_dir_all(base).unwrap();
    }
}
