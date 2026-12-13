//! Finding out what could be reached: SSH aliases, WSL distributions, tailnet devices.
use super::*;
use engine::tailscale;
impl Model {
    pub fn reload_hosts(&mut self) {
        self.host_revision += 1;
        let revision = self.host_revision;
        let send = self.send.clone();
        self.runtime
            .spawn_blocking(move || send.send(Event::Hosts(revision, hosts::discover())));
    }

    #[cfg(windows)]
    pub fn list_wsl(&self, distro: Option<String>) {
        use engine::address::wsl;
        let send = self.send.clone();
        self.runtime.spawn_blocking(move || match distro {
            Some(name) => send.send(Event::Wsl(wsl::aliases(&name))),
            None => {
                let list = wsl::distributions();
                if list.is_empty() {
                    send.send(Event::Notice("No WSL distributions found.".into()));
                }
                send.send(Event::Distributions(list))
            }
        });
    }
    pub fn reload_devices(&mut self) {
        if matches!(self.devices, Devices::Loading) {
            return;
        }
        self.devices = Devices::Loading;
        let send = self.send.clone();
        self.runtime.spawn(async move {
            let state = match tailscale::discover().await {
                Ok(list) => Devices::Ready(list),
                Err(err) => Devices::Failed(err.to_string()),
            };
            send.send(Event::Tailnet(state));
        });
    }
}
