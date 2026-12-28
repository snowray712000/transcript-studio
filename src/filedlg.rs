//! 系統的「選擇檔案」視窗：macOS 用 osascript，Windows 用 PowerShell，Linux 用 zenity 或 kdialog。
//! 視窗開在**跑伺服器的那台機器**上。自 sermon-proof 的 `internal/filedlg` 移植。

use std::io::ErrorKind;
use std::path::PathBuf;
use std::time::Duration;

use tokio::process::Command;

const TIMEOUT: Duration = Duration::from_secs(600);

#[derive(Clone, Copy)]
pub enum Kind {
    Transcript,
    Audio,
}

impl Kind {
    fn prompt(self) -> &'static str {
        match self {
            Kind::Transcript => "選擇逐字稿 (.md / .vtt)",
            Kind::Audio => "選擇音檔",
        }
    }

    fn extensions(self) -> &'static [&'static str] {
        match self {
            Kind::Transcript => &["md", "vtt"],
            Kind::Audio => &["mp3", "m4a", "wav"],
        }
    }

    fn patterns(self, separator: &str) -> String {
        self.extensions().iter().map(|e| format!("*.{e}")).collect::<Vec<_>>().join(separator)
    }
}

/// 選到的路徑；使用者取消回 `Ok(None)`。
pub async fn pick(kind: Kind) -> Result<Option<PathBuf>, String> {
    if cfg!(target_os = "macos") {
        let types = kind.extensions().join("\",\"");
        let script = format!("POSIX path of (choose file with prompt \"{}\" of type {{\"{types}\"}})", kind.prompt());
        let mut cmd = Command::new("osascript");
        cmd.args(["-e", &script]);
        run(cmd, |_, stderr| stderr.contains("-128")).await
    } else if cfg!(windows) {
        let (exts, patterns) = (kind.extensions().join("/"), kind.patterns(";"));
        let script = format!(
            "Add-Type -AssemblyName System.Windows.Forms;\
             $d = New-Object System.Windows.Forms.OpenFileDialog;\
             $d.Title = '{}';$d.Filter = '{exts} ({patterns})|{patterns}';\
             if ($d.ShowDialog() -eq 'OK') {{ [Console]::OutputEncoding = [Text.Encoding]::UTF8; $d.FileName }} else {{ exit 2 }}",
            kind.prompt()
        );
        let mut cmd = Command::new("powershell");
        cmd.args(["-NoProfile", "-STA", "-Command", &script]);
        run(cmd, |code, _| code == 2).await
    } else {
        pick_linux(kind).await
    }
}

async fn pick_linux(kind: Kind) -> Result<Option<PathBuf>, String> {
    let installed = |name: &str| {
        std::env::var_os("PATH").is_some_and(|path| std::env::split_paths(&path).any(|d| d.join(name).is_file()))
    };
    let patterns = kind.patterns(" ");
    let mut cmd;
    if installed("zenity") {
        cmd = Command::new("zenity");
        cmd.arg("--file-selection")
            .arg(format!("--title={}", kind.prompt()))
            .arg(format!("--file-filter={} | {patterns}", kind.prompt()));
    } else if installed("kdialog") {
        cmd = Command::new("kdialog");
        cmd.args(["--title", kind.prompt(), "--getopenfilename", ".", &patterns]);
    } else {
        return Err("找不到 zenity 或 kdialog，無法顯示選檔視窗；請改用拖曳檔案到頁面，或在命令列帶檔名開啟".into());
    }
    run(cmd, |code, _| code == 1).await
}

async fn run(mut cmd: Command, cancelled: impl Fn(i32, &str) -> bool) -> Result<Option<PathBuf>, String> {
    cmd.kill_on_drop(true);
    let output = match tokio::time::timeout(TIMEOUT, cmd.output()).await {
        Err(_) => return Err("選檔視窗逾時".into()),
        Ok(Err(e)) if e.kind() == ErrorKind::NotFound => return Err("這台機器沒有可用的選檔視窗".into()),
        Ok(Err(e)) => return Err(format!("無法開啟選檔視窗: {e}")),
        Ok(Ok(o)) => o,
    };
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return match stderr.trim() {
            _ if cancelled(output.status.code().unwrap_or(-1), &stderr) => Ok(None),
            "" => Err(format!("選檔視窗失敗（{}）", output.status)),
            message => Err(message.to_string()),
        };
    }
    let path = String::from_utf8_lossy(&output.stdout).trim().to_string();
    Ok((!path.is_empty()).then(|| path.into()))
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;

    fn sh(script: &str) -> Command {
        let mut cmd = Command::new("sh");
        cmd.args(["-c", script]);
        cmd
    }

    #[tokio::test]
    async fn maps_output_cancel_and_errors() {
        let cancel = |_: i32, stderr: &str| stderr.contains("-128");
        assert_eq!(run(sh("echo /a/b.md"), cancel).await, Ok(Some("/a/b.md".into())));
        assert_eq!(run(sh("echo 'canceled (-128)' >&2; exit 1"), cancel).await, Ok(None));
        assert_eq!(run(sh("echo boom >&2; exit 1"), cancel).await, Err("boom".into()));
        assert!(run(sh("exit 3"), cancel).await.is_err());
        assert!(run(Command::new("no-such-dialog-program"), cancel).await.is_err());
    }
}
