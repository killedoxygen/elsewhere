use anyhow::{Result, ensure};
use tokio::process::Command;

pub fn split(input: &str) -> Result<(&str, &str)> {
    let Some(rest) = input.strip_prefix("wsl://") else {
        return Ok(("", input));
    };
    let (distro, alias) = rest
        .split_once('/')
        .ok_or_else(|| anyhow::anyhow!("Use wsl://Ubuntu/alias"))?;
    ensure!(
        !distro.is_empty()
            && !distro.starts_with(['.', '-'])
            && distro
                .chars()
                .all(|c| c.is_alphanumeric() || " _-.".contains(c)),
        "Invalid WSL distribution"
    );
    Ok((&input[..input.len() - alias.len()], alias))
}

pub fn command(prefix: &str) -> Result<Command> {
    if prefix.is_empty() {
        return Ok(Command::new("ssh"));
    }
    #[cfg(windows)]
    {
        let mut command = Command::new("wsl.exe");
        command.args([
            "--distribution",
            &prefix[6..prefix.len() - 1],
            "--exec",
            "ssh",
        ]);
        Ok(command)
    }
    #[cfg(not(windows))]
    anyhow::bail!("WSL destinations are available in the Windows app.")
}

#[cfg(windows)]
pub fn distributions() -> Vec<String> {
    use std::{os::windows::process::CommandExt, process::Command};
    let Ok(result) = Command::new("wsl.exe")
        .args(["--list", "--quiet"])
        .creation_flags(0x08000000)
        .output()
    else {
        return vec![];
    };
    if !result.status.success() {
        return vec![];
    }
    let units: Vec<_> = result
        .stdout
        .as_chunks::<2>()
        .0
        .iter()
        .copied()
        .map(u16::from_le_bytes)
        .collect();
    String::from_utf16_lossy(&units)
        .trim_start_matches('\u{feff}')
        .lines()
        .map(str::trim)
        .filter(|s| split(&format!("wsl://{s}/")).is_ok())
        .map(str::to_string)
        .collect()
}

#[cfg(windows)]
pub fn aliases(distro: &str) -> Result<Vec<crate::hosts::Host>> {
    use std::{os::windows::process::CommandExt, path::PathBuf, process::Command};
    let prefix = format!("wsl://{distro}/");
    split(&prefix)?;
    let result = Command::new("wsl.exe")
        .args(["--distribution", distro, "--exec", "printenv", "HOME"])
        .creation_flags(0x08000000)
        .output()?;
    ensure!(result.status.success(), "Could not open {distro}");
    let root = PathBuf::from(format!(r"\\wsl.localhost\{distro}"));
    let path = String::from_utf8(result.stdout)?;
    let home = root.join(path.trim().trim_start_matches('/'));
    let mut list = crate::hosts::discover_at(&home, &root.join("etc/ssh"));
    for alias in &mut list {
        alias.alias.insert_str(0, &prefix);
    }
    Ok(list)
}
