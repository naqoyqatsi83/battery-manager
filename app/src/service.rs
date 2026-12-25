//! Starting the recorder: now, and with every login. Without administrator rights, only for this user.
use std::io;
use std::process::{Command, Stdio};

/// This program without a window, independent of the one that starts it.
fn detached() -> io::Result<()> {
    let mut c = Command::new(std::env::current_exe()?);
    c.arg("--record").stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    #[cfg(unix)]
    std::os::unix::process::CommandExt::process_group(&mut c, 0);
    #[cfg(windows)]
    std::os::windows::process::CommandExt::creation_flags(&mut c, 0x0800_0008); // no console, detached
    c.spawn().map(drop)
}

#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
fn ok(c: &mut Command) -> io::Result<()> {
    let out = c.stdin(Stdio::null()).output()?;
    if out.status.success() { Ok(()) } else { Err(io::Error::other(String::from_utf8_lossy(&out.stderr).trim().to_string())) }
}

#[cfg(target_os = "linux")]
mod system {
    use super::*;
    use std::path::PathBuf;

    const UNIT: &str = "battery-recorder.service";

    fn file() -> io::Result<PathBuf> {
        let base = directories::BaseDirs::new().ok_or_else(|| io::Error::other("no home folder"))?;
        Ok(base.config_dir().join("systemd/user").join(UNIT))
    }
    fn systemctl(args: &[&str]) -> io::Result<()> {
        ok(Command::new("systemctl").arg("--user").args(args))
    }
    /// A package brings the unit along; otherwise it is written for wherever this program lies.
    const PACKAGED: &str = "/usr/lib/systemd/user/battery-recorder.service";

    pub fn at_login() -> bool {
        systemctl(&["is-enabled", UNIT]).is_ok()
    }
    pub fn set_at_login(on: bool) -> io::Result<()> {
        let file = file()?;
        if !on {
            // the one that runs goes on until logout
            systemctl(&["disable", UNIT])?;
            if file.exists() {
                std::fs::remove_file(file)?;
            }
            return systemctl(&["daemon-reload"]);
        }
        let exe = std::env::current_exe()?;
        if !exe.starts_with("/usr/bin") || !std::path::Path::new(PACKAGED).exists() {
            std::fs::create_dir_all(file.parent().expect("a folder"))?;
            // quoted for systemd: % and \ and " mean something there
            let exe = exe.to_str().ok_or_else(|| io::Error::other("the program's path can't be used"))?;
            let exe = exe.replace('\\', "\\\\").replace('"', "\\\"").replace('%', "%%");
            let text =
                include_str!("../../setup/linux/battery-recorder.service").replace("/usr/bin/battery-manager", &format!("\"{exe}\""));
            std::fs::write(file, text)?;
        }
        systemctl(&["daemon-reload"])?;
        systemctl(&["enable", UNIT])
    }
    pub fn start() -> io::Result<()> {
        if at_login() { systemctl(&["start", UNIT]) } else { detached() }
    }
}

#[cfg(windows)]
mod system {
    use super::*;

    const KEY: &str = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run";
    const NAME: &str = "BatteryManagerRecorder";

    fn reg(args: &[&str]) -> io::Result<()> {
        let mut c = Command::new("reg");
        std::os::windows::process::CommandExt::creation_flags(&mut c, 0x0800_0000);
        ok(c.args(args))
    }
    pub fn at_login() -> bool {
        reg(&["query", KEY, "/v", NAME]).is_ok()
    }
    pub fn set_at_login(on: bool) -> io::Result<()> {
        if !on {
            return reg(&["delete", KEY, "/v", NAME, "/f"]);
        }
        let exe = std::env::current_exe()?;
        reg(&["add", KEY, "/v", NAME, "/t", "REG_SZ", "/d", &format!("\"{}\" --record", exe.display()), "/f"])
    }
    pub fn start() -> io::Result<()> {
        detached()
    }
}

#[cfg(not(any(target_os = "linux", windows)))]
mod system {
    use super::*;
    pub fn at_login() -> bool {
        false
    }
    pub fn set_at_login(_: bool) -> io::Result<()> {
        Err(io::Error::other("not possible on this system yet"))
    }
    pub fn start() -> io::Result<()> {
        detached()
    }
}

/// Opens a file with the program that is meant for it.
pub fn show(file: &std::path::Path) -> io::Result<()> {
    // explorer always says that it failed
    let program = if cfg!(windows) { "explorer" } else { "xdg-open" };
    Command::new(program).arg(file).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn().map(drop)
}

/// The address of a share that was opened in GNOME's file manager, from the path it gets there. None for other folders.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
fn share(folder: &str) -> Option<String> {
    let name = folder.split_once("/gvfs/smb-share:")?.1.split('/').next()?;
    let part = |key: &str| name.split(',').find_map(|p| p.strip_prefix(key)?.strip_prefix('='));
    let (server, share) = (part("server")?, part("share")?);
    // a user in the path belongs into the address, or the login isn't found
    let user = part("user").map(|u| format!("{u}@")).unwrap_or_default();
    Some(format!("smb://{user}{server}/{share}"))
}

/// Such a share is only there after somebody has clicked on it. This does the same, with the password that the file manager
/// has kept. Without one it fails, it never asks.
pub fn connect(folder: &str) {
    #[cfg(target_os = "linux")]
    if let Some(address) = share(folder)
        && !std::path::Path::new(folder).exists()
        && let Err(e) = ok(Command::new("timeout").args(["20", "gio", "mount", &address]))
    {
        eprintln!("{address}: {e}");
    }
    #[cfg(not(target_os = "linux"))]
    let _ = folder;
}

pub use system::{at_login, set_at_login, start};

#[cfg(test)]
mod tests {
    #[test]
    fn address_of_a_share() {
        let at = |p: &str| super::share(p);
        assert_eq!(at("/run/user/1000/gvfs/smb-share:server=nas.local,share=data/batteries").as_deref(), Some("smb://nas.local/data"));
        assert_eq!(at("/run/user/1000/gvfs/smb-share:server=nas,share=data,user=me").as_deref(), Some("smb://me@nas/data"));
        assert_eq!(at("/home/me/Nextcloud/batteries"), None);
    }
}
