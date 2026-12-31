//! The hand of a person on Windows, played by PowerShell: the calls that send a key or look for a
//! window are `unsafe` in Rust, this crate holds none, and `t3dd_win32_bridge` does not wrap them.

/// What `script` writes; an error when it fails.
pub(crate) fn powershell(script: &str) -> Result<String, String> {
    let ran = std::process::Command::new("powershell")
        .args(["-NoProfile", "-NonInteractive", "-Command", script])
        .output()
        .map_err(|error| format!("powershell: {error}"))?;
    if !ran.status.success() {
        let why = String::from_utf8_lossy(&ran.stderr);
        return Err(format!("powershell: {}: {why}", ran.status));
    }
    Ok(String::from_utf8_lossy(&ran.stdout).trim().to_owned())
}
