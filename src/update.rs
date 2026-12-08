use serde_json::Value;
use std::{
    env, fs,
    path::PathBuf,
    process::{Command, Stdio},
    time::{SystemTime, UNIX_EPOCH},
};

const API: &str = "https://api.github.com/repos/Nicx-ARG/k673-tray/releases/latest";
const RELEASE_PREFIX: &str = "https://github.com/Nicx-ARG/k673-tray/releases/download/";

#[derive(Clone, Debug)]
pub struct UpdateInfo {
    pub version: String,
    pub download_url: String,
}

#[derive(Clone, Debug)]
pub enum CheckResult {
    NoRelease,
    UpToDate,
    Available(UpdateInfo),
}

fn powershell(script: &str) -> Result<String, String> {
    let mut command = Command::new("powershell.exe");
    command
        .args([
            "-NoProfile",
            "-NonInteractive",
            "-ExecutionPolicy",
            "Bypass",
            "-Command",
            script,
        ])
        .stdin(Stdio::null())
        .stderr(Stdio::piped())
        .stdout(Stdio::piped());

    // CREATE_NO_WINDOW prevents the console host from flashing over the app.
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x08000000);
    }

    let output = command
        .output()
        .map_err(|e| format!("no se pudo iniciar el proceso de actualización: {e}"))?;
    if !output.status.success() {
        return Err(String::from_utf8_lossy(&output.stderr).trim().to_owned());
    }
    Ok(String::from_utf8_lossy(&output.stdout).trim().to_owned())
}

pub fn check_latest() -> Result<CheckResult, String> {
    let script = format!(
        "$ErrorActionPreference='Stop'; $ProgressPreference='SilentlyContinue'; try {{ $r=Invoke-RestMethod -Uri '{}' -Headers @{{'User-Agent'='K673-Tray-Updater'}}; $a=$r.assets | Where-Object {{$_.name -eq 'k673-live.exe'}} | Select-Object -First 1; if (-not $a) {{ [PSCustomObject]@{{state='missing_asset'}} | ConvertTo-Json -Compress }} else {{ [PSCustomObject]@{{state='release'; tag=$r.tag_name; url=$a.browser_download_url}} | ConvertTo-Json -Compress }} }} catch {{ $status=0; if ($_.Exception.Response -and $_.Exception.Response.StatusCode) {{ $status=[int]$_.Exception.Response.StatusCode }}; if ($status -eq 404) {{ [PSCustomObject]@{{state='no_release'}} | ConvertTo-Json -Compress }} else {{ [Console]::Error.WriteLine($_.Exception.Message); exit 1 }} }}",
        API
    );
    let raw = powershell(&script)?;
    parse_check_response(&raw)
}

fn parse_check_response(raw: &str) -> Result<CheckResult, String> {
    let json: Value =
        serde_json::from_str(raw).map_err(|e| format!("respuesta de GitHub inválida: {e}"))?;

    match json["state"].as_str() {
        Some("no_release") => Ok(CheckResult::NoRelease),
        Some("missing_asset") => Err(
            "GitHub ya publicó una release, pero no contiene el archivo k673-live.exe.".into(),
        ),
        Some("release") => {
            let tag = json["tag"]
                .as_str()
                .ok_or("la release no tiene tag")?;
            let url = json["url"]
                .as_str()
                .ok_or("la release no tiene ejecutable")?;
            if !url.starts_with(RELEASE_PREFIX) || !url.ends_with("/k673-live.exe") {
                return Err("la URL del ejecutable no pertenece a la release oficial".into());
            }

            let remote = tag.trim_start_matches('v');
            if version_is_newer(remote, env!("CARGO_PKG_VERSION")) {
                Ok(CheckResult::Available(UpdateInfo {
                    version: remote.to_owned(),
                    download_url: url.to_owned(),
                }))
            } else {
                Ok(CheckResult::UpToDate)
            }
        }
        _ => Err("GitHub devolvió una respuesta de release que no se reconoce.".into()),
    }
}

fn version_is_newer(remote: &str, local: &str) -> bool {
    fn parts(v: &str) -> Option<Vec<u64>> {
        v.split('.').map(|p| p.parse::<u64>().ok()).collect()
    }
    match (parts(remote), parts(local)) {
        (Some(a), Some(b)) => {
            let n = a.len().max(b.len());
            (0..n)
                .map(|i| *a.get(i).unwrap_or(&0))
                .cmp((0..n).map(|i| *b.get(i).unwrap_or(&0)))
                .is_gt()
        }
        _ => false,
    }
}

pub fn download(info: &UpdateInfo) -> Result<PathBuf, String> {
    if !info.download_url.starts_with(RELEASE_PREFIX)
        || !info.download_url.ends_with("/k673-live.exe")
    {
        return Err("URL de descarga no válida".into());
    }

    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();
    let dir = env::temp_dir().join("k673-tray-update");
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let path = dir.join(format!("k673-live-{stamp}.exe"));
    let dest = path.to_string_lossy().replace('\'', "''");
    let url = info.download_url.replace('\'', "''");
    let script = format!(
        "$ErrorActionPreference='Stop'; $ProgressPreference='SilentlyContinue'; Invoke-WebRequest -Uri '{url}' -OutFile '{dest}'; if ((Get-Item '{dest}').Length -lt 100000) {{ throw 'El archivo descargado es demasiado pequeño' }}"
    );
    powershell(&script)?;
    Ok(path)
}

pub fn launch_installer(staged: PathBuf) -> Result<(), String> {
    if !staged.is_file() {
        return Err("no se encuentra el ejecutable descargado".into());
    }
    let current = env::current_exe().map_err(|e| e.to_string())?;
    let current_s = current.to_string_lossy().replace('\'', "''");
    let staged_s = staged.to_string_lossy().replace('\'', "''");
    let parent = std::process::id();
    let script = format!(
        "$ErrorActionPreference='Stop'; $target='{current_s}'; $source='{staged_s}'; $parent={parent}; while (Get-Process -Id $parent -ErrorAction SilentlyContinue) {{ Start-Sleep -Milliseconds 350 }}; Copy-Item -LiteralPath $source -Destination $target -Force; Start-Process -FilePath $target"
    );

    let mut command = Command::new("powershell.exe");
    command
        .args([
            "-NoProfile",
            "-NonInteractive",
            "-WindowStyle",
            "Hidden",
            "-ExecutionPolicy",
            "Bypass",
            "-Command",
            &script,
        ])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());

    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x08000000);
    }

    command
        .spawn()
        .map_err(|e| format!("no se pudo iniciar el proceso de actualización: {e}"))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{version_is_newer, CheckResult};

    #[test]
    fn compares_numeric_versions() {
        assert!(version_is_newer("0.2.0", "0.1.9"));
        assert!(version_is_newer("1.0.0", "0.9.9"));
        assert!(!version_is_newer("0.1.0", "0.1.0"));
        assert!(!version_is_newer("0.1.1", "0.2.0"));
    }

    #[test]
    fn parses_missing_release_as_an_informational_state() {
        let result = super::parse_check_response(r#"{"state":"no_release"}"#).unwrap();
        assert!(matches!(result, CheckResult::NoRelease));
    }

    #[test]
    fn missing_release_asset_is_reported_separately() {
        let result = super::parse_check_response(r#"{"state":"missing_asset"}"#);
        assert!(result.unwrap_err().contains("no contiene"));
    }
}
