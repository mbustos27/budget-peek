//! Starts the window at sign-in, with what each system already has: a Startup shortcut on Windows, a launch
//! agent on a Mac, a systemd user service on Linux.

use std::path::{Path, PathBuf};
use std::process::Command;

fn home() -> Result<PathBuf, String> {
    std::env::var_os("HOME").map(PathBuf::from).ok_or_else(|| "HOME is not set.".into())
}

fn run(program: &str, args: &[&str], exe: &Path) -> Result<(), String> {
    let out = Command::new(program)
        .args(args)
        .env("PEEK_EXE", exe)
        .output()
        .map_err(|e| format!("{program} did not run: {e}"))?;
    if out.status.success() {
        return Ok(());
    }
    Err(format!("{program} stopped: {}", String::from_utf8_lossy(&out.stderr).trim()))
}

/// The Mac launch agent.
fn agent(exe: &Path) -> String {
    let exe = exe.display().to_string().replace('&', "&amp;").replace('<', "&lt;");
    format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
  <key>Label</key><string>budget-peek</string>
  <key>ProgramArguments</key><array><string>{exe}</string><string>ui</string><string>--no-open</string></array>
  <key>RunAtLoad</key><true/>
</dict></plist>
"#
    )
}

/// The systemd user service.
fn unit(exe: &Path) -> String {
    let exe = exe
        .display()
        .to_string()
        .replace('\\', "\\\\")
        .replace('"', "\\\"")
        .replace('%', "%%")
        .replace('$', "$$");
    format!("[Service]\nExecStart=\"{exe}\" ui --no-open\n\n[Install]\nWantedBy=default.target\n")
}

const LINK: &str = "$ErrorActionPreference = 'Stop'; $p = Join-Path ([Environment]::GetFolderPath('Startup')) 'budget-peek.lnk'; ";
const MAKE: &str = "$l = (New-Object -ComObject WScript.Shell).CreateShortcut($p); $l.TargetPath = $env:PEEK_EXE; $l.Arguments = 'ui --no-open'; $l.WindowStyle = 7; $l.Save()";
const DROP: &str = "if (Test-Path -LiteralPath $p) { Remove-Item -LiteralPath $p }";

pub fn set(on: bool) -> Result<String, String> {
    let exe = std::env::current_exe().map_err(|e| format!("This program's own path is not known: {e}"))?;
    let write = |p: &Path, text: String| {
        std::fs::create_dir_all(p.parent().expect("a file in a folder"))
            .and_then(|()| std::fs::write(p, text))
            .map_err(|e| format!("{} could not be written: {e}", p.display()))
    };
    let drop = |p: &Path| std::fs::remove_file(p).map_err(|e| format!("{} could not be removed: {e}", p.display()));
    if cfg!(windows) {
        let script = format!("{LINK}{}", if on { MAKE } else { DROP });
        run("powershell", &["-NoProfile", "-NonInteractive", "-Command", &script], &exe)?;
    } else if cfg!(target_os = "macos") {
        let p = home()?.join("Library/LaunchAgents/budget-peek.plist");
        let path = p.display().to_string();
        if p.exists() {
            // Not loaded is fine: the file is replaced or removed next.
            let _ = run("launchctl", &["unload", &path], &exe);
        }
        if on {
            write(&p, agent(&exe))?;
            run("launchctl", &["load", &path], &exe)?;
        } else if p.exists() {
            drop(&p)?;
        }
    } else {
        let p = home()?.join(".config/systemd/user/budget-peek.service");
        if on {
            write(&p, unit(&exe))?;
            run("systemctl", &["--user", "daemon-reload"], &exe)?;
            run("systemctl", &["--user", "enable", "--now", "budget-peek"], &exe)?;
        } else if p.exists() {
            run("systemctl", &["--user", "disable", "--now", "budget-peek"], &exe)?;
            drop(&p)?;
        }
    }
    Ok(if on {
        format!(
            "The window starts when you sign in, from {}. `peek autostart off` undoes it.",
            exe.display()
        )
    } else {
        "The window no longer starts when you sign in.".into()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_path_with_odd_characters_stays_one_path() {
        let p = Path::new("/opt/a b/100% & <$x>/peek");
        assert!(agent(p).contains("<string>/opt/a b/100% &amp; &lt;$x>/peek</string><string>ui</string>"));
        assert!(unit(p).contains("ExecStart=\"/opt/a b/100%% & <$$x>/peek\" ui --no-open\n"));
    }
}
