//! An opt-in view of the local Tailscale client's device list.
//! Read only the local daemon's status endpoint over OS IPC.
use anyhow::{Context, Result, bail};
use serde::Deserialize;
use std::{collections::HashMap, net::IpAddr, time::Duration};

#[derive(Default)]
pub enum Devices {
    #[default]
    Idle,
    Loading,
    Ready(Vec<Device>),
    Failed(String),
}

#[derive(Debug)]
pub struct Device {
    pub name: String,
    pub dns: String,
    pub address: String,
    pub online: bool,
}

#[derive(Deserialize)]
struct Status {
    #[serde(rename = "BackendState")]
    state: String,
    #[serde(rename = "Peer")]
    peers: Option<HashMap<String, Peer>>,
}

#[derive(Deserialize)]
struct Peer {
    #[serde(rename = "DNSName", default)]
    dns: String,
    #[serde(rename = "HostName", default)]
    hostname: String,
    #[serde(rename = "TailscaleIPs")]
    addresses: Option<Vec<IpAddr>>,
    #[serde(rename = "Online", default)]
    online: bool,
}

fn devices(output: &[u8]) -> Result<Vec<Device>> {
    let status: Status = serde_json::from_slice(output)
        .map_err(|_| anyhow::anyhow!("Could not read Tailscale status."))?;
    match status.state.as_str() {
        "Running" => (),
        "NeedsLogin" => bail!("Sign in to Tailscale, then refresh."),
        "NeedsMachineAuth" => bail!("This device needs Tailscale approval."),
        _ => bail!("Connect Tailscale, then refresh."),
    }
    let mut devices: Vec<_> = status
        .peers
        .unwrap_or_default()
        .into_values()
        .filter_map(|peer| {
            let addresses = peer.addresses?;
            let address = addresses
                .iter()
                .find(|a| a.is_ipv4())
                .or_else(|| addresses.first())?
                .to_string();
            let dns = peer.dns.trim_end_matches('.').to_owned();
            let name = dns
                .split('.')
                .next()
                .filter(|s| !s.is_empty())
                .unwrap_or(&peer.hostname)
                .trim();
            Some(Device {
                name: if name.is_empty() {
                    address.clone()
                } else {
                    name.to_owned()
                },
                dns,
                address,
                online: peer.online,
            })
        })
        .collect();
    devices.sort_by_cached_key(|d| (!d.online, d.name.to_lowercase(), d.address.clone()));
    Ok(devices)
}

pub async fn discover() -> Result<Vec<Device>> {
    let builder = reqwest::Client::builder()
        .no_proxy()
        .redirect(reqwest::redirect::Policy::none())
        .timeout(Duration::from_secs(4));
    #[cfg(unix)]
    let builder = {
        let default = if cfg!(target_os = "macos") {
            "/var/run/tailscaled.socket"
        } else {
            "/var/run/tailscale/tailscaled.sock"
        };
        let path = std::env::var_os("ELSEWHERE_TAILSCALE_SOCKET").unwrap_or_else(|| default.into());
        builder.unix_socket(std::path::PathBuf::from(path))
    };
    #[cfg(windows)]
    let builder =
        builder.windows_named_pipe(r"\\.\pipe\ProtectedPrefix\Administrators\Tailscale\tailscaled");
    let mut response = builder
        .build()?
        .get("http://local-tailscaled.sock/localapi/v0/status")
        .send()
        .await
        .context("Couldn’t reach the local Tailscale service. Check that it’s running.")?
        .error_for_status()
        .context("Tailscale didn’t allow device discovery.")?;
    let mut body = Vec::new();
    while let Some(data) = response.chunk().await? {
        anyhow::ensure!(
            body.len() + data.len() <= 16 * 1024 * 1024,
            "Tailscale returned too much data."
        );
        body.extend_from_slice(&data);
    }
    devices(&body)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prefer_device_dns_label_and_ipv4_without_listing_self() {
        let list = devices(br#"{
            "BackendState":"Running",
            "Self":{"HostName":"here","Online":true,"TailscaleIPs":["100.64.0.1"]},
            "Peer":{
                "a":{"HostName":"sleeping","TailscaleIPs":["100.64.1.1"],"Online":false},
                "b":{"HostName":"old name","DNSName":"studio.example.ts.net.","TailscaleIPs":["fd7a:115c:a1e0::2","100.64.1.2"],"Online":true},
                "c":{"HostName":"work","TailscaleIPs":["fd7a:115c:a1e0::3"],"Online":true},
                "d":{"HostName":"unavailable","TailscaleIPs":null}
            }
        }"#).unwrap();
        assert_eq!(list.len(), 3);
        assert_eq!(list[0].name, "studio");
        assert_eq!(list[0].dns, "studio.example.ts.net");
        assert_eq!(list[0].address, "100.64.1.2");
        assert_eq!(list[1].address, "fd7a:115c:a1e0::3");
        assert!(!list[2].online);
    }

    #[test]
    fn distinguish_no_devices_from_sign_in_and_bad_output() {
        assert!(
            devices(br#"{"BackendState":"Running","Peer":null}"#)
                .unwrap()
                .is_empty()
        );
        assert!(
            devices(br#"{"BackendState":"NeedsLogin"}"#)
                .unwrap_err()
                .to_string()
                .contains("Sign in")
        );
        assert!(devices(b"unexpected response").is_err());
    }
}
