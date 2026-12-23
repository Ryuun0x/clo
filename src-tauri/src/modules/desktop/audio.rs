use windows::{
    Win32::{
        Media::Audio::{
            DEVICE_STATE_ACTIVE, IAudioSessionControl2, IAudioSessionManager2, IMMDeviceEnumerator,
            ISimpleAudioVolume, MMDeviceEnumerator, eRender,
        },
        System::Com::{CLSCTX_ALL, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx},
    },
    core::Interface,
};

fn volumes_of(pid: u32) -> windows::core::Result<Vec<ISimpleAudioVolume>> {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let devices =
            CoCreateInstance::<_, IMMDeviceEnumerator>(&MMDeviceEnumerator, None, CLSCTX_ALL)?
                .EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE)?;
        let mut found = Vec::new();
        for i in 0..devices.GetCount()? {
            let manager: IAudioSessionManager2 = devices.Item(i)?.Activate(CLSCTX_ALL, None)?;
            let sessions = manager.GetSessionEnumerator()?;
            for j in 0..sessions.GetCount()? {
                let session = sessions.GetSession(j)?;
                if session.cast::<IAudioSessionControl2>()?.GetProcessId().ok() == Some(pid) {
                    found.push(session.cast()?);
                }
            }
        }
        Ok(found)
    }
}

pub fn set_mute(pid: u32, mute: bool) -> bool {
    let volumes = volumes_of(pid).unwrap_or_default();
    for v in &volumes {
        let _ = unsafe { v.SetMute(mute, std::ptr::null()) };
    }
    !volumes.is_empty()
}

pub fn muted(pid: u32) -> Option<bool> {
    let volumes = volumes_of(pid).ok()?;
    let first = volumes.first()?;
    unsafe { first.GetMute() }.ok().map(|b| b.as_bool())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{process::Command, thread::sleep, time::Duration};

    fn quiet_player() -> std::process::Child {
        Command::new("powershell.exe")
            .args([
                "-NoProfile",
                "-Command",
                "Add-Type -AssemblyName PresentationCore; $p = New-Object System.Windows.Media.MediaPlayer; $p.Volume = 0; $p.Open([Uri]'C:\\Windows\\Media\\Ring01.wav'); $p.Play(); Start-Sleep 20",
            ])
            .spawn()
            .unwrap()
    }

    fn wait_for_session(pid: u32) -> bool {
        (0..40).any(|_| {
            sleep(Duration::from_millis(250));
            muted(pid).is_some()
        })
    }

    #[test]
    #[ignore = "plays a silent sound in a throwaway process"]
    fn mutes_one_process_and_does_not_carry_over() {
        let mut first = quiet_player();
        assert!(wait_for_session(first.id()), "no audio session appeared");
        assert!(set_mute(first.id(), true));
        assert_eq!(muted(first.id()), Some(true));
        let _ = first.kill();
        let _ = first.wait();
        let mut second = quiet_player();
        assert!(wait_for_session(second.id()));
        let carried = muted(second.id());
        set_mute(second.id(), false);
        let _ = second.kill();
        let _ = second.wait();
        assert_eq!(
            carried,
            Some(false),
            "a new process of the same program started muted"
        );
    }
}
