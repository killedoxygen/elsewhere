//! An optional form for people who have individual connection details. It
//! produces an ordinary address, leaving sign-in to the existing native flow.
use super::*;
use anyhow::{Result, ensure};
use engine::address::{Request, service::Protocol};
use kit::field;
use std::net::Ipv6Addr;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Service {
    Sftp,
    Storage(Protocol),
}

impl Service {
    pub(in crate::ui) const ALL: [Self; 5] = [
        Self::Sftp,
        Self::Storage(Protocol::Ftps),
        Self::Storage(Protocol::Ftp),
        Self::Storage(Protocol::WebDav),
        Self::Storage(Protocol::S3),
    ];

    pub(in crate::ui) fn name(self) -> &'static str {
        match self {
            Self::Sftp => "SFTP",
            Self::Storage(Protocol::Ftps) => "FTPS",
            Self::Storage(protocol) => protocol.label(),
        }
    }

    fn fields(self) -> [(&'static str, &'static str); 4] {
        let port = match self {
            Self::Storage(Protocol::S3) => {
                return [
                    ("Bucket", "Bucket name"),
                    ("Access key ID", "Public ID only"),
                    ("Region", "us-east-1"),
                    ("Folder", "Optional prefix"),
                ];
            }
            Self::Sftp => "SSH config or 22",
            Self::Storage(Protocol::WebDav) => "443",
            _ => "21",
        };
        let host = if self == Self::Sftp {
            "Hostname, IP or SSH alias"
        } else {
            "server.example.com"
        };
        [
            ("Server", host),
            ("Username", "Optional"),
            ("Port", port),
            ("Folder", "Optional path"),
        ]
    }

    fn address(self, [host, user, option, folder]: [&str; 4]) -> Result<String> {
        let bucket = self == Self::Storage(Protocol::S3);
        ensure!(
            !host.is_empty(),
            if bucket {
                "Enter a bucket name."
            } else {
                "Enter a server name."
            }
        );
        let host = if let Ok(ip) = host.parse::<Ipv6Addr>() {
            format!("[{ip}]")
        } else {
            ensure!(
                !host.contains(['@', '/', '\\', '#', '?', '%'])
                    && !host.chars().any(char::is_whitespace)
                    && (!host.contains(':')
                        || host
                            .strip_prefix('[')
                            .and_then(|s| s.strip_suffix(']'))
                            .is_some_and(|s| s.parse::<Ipv6Addr>().is_ok())),
                "Enter the server name without a protocol, username or port."
            );
            host.to_owned()
        };
        let port = if bucket || option.is_empty() {
            String::new()
        } else {
            let port = option
                .parse::<u16>()
                .ok()
                .filter(|n| *n > 0)
                .ok_or_else(|| anyhow::anyhow!("Port must be between 1 and 65535."))?;
            format!(":{port}")
        };
        let address = match self {
            Self::Sftp => {
                let login = if user.is_empty() {
                    String::new()
                } else {
                    ensure!(
                        !user.contains(['@', ':', '/']),
                        "Enter just the SSH username."
                    );
                    format!("{user}@")
                };
                let path = if folder.is_empty() {
                    String::new()
                } else if port.is_empty()
                    && folder
                        .split(':')
                        .next()
                        .is_some_and(|s| s.parse::<u16>().is_ok())
                {
                    // Without a port, a numeric relative folder is ambiguous.
                    format!(":./{folder}")
                } else {
                    format!(":{folder}")
                };
                format!("{login}{host}{port}{path}")
            }
            Self::Storage(protocol) => {
                let scheme = match protocol {
                    Protocol::Ftp => "ftp",
                    Protocol::Ftps => "ftps",
                    Protocol::WebDav => "webdavs",
                    Protocol::S3 => "s3",
                };
                let mut url = url::Url::parse(&format!("{scheme}://{host}{port}"))?;
                url.set_username(user)
                    .map_err(|_| anyhow::anyhow!("Check the username."))?;
                url.set_path(&format!(
                    "/{}",
                    folder.trim_start_matches('/').replace('%', "%25")
                ));
                if bucket && !option.is_empty() {
                    url.query_pairs_mut().append_pair("region", option);
                }
                url.to_string()
            }
        };
        Request::parse(&address)?;
        Ok(address)
    }
}

#[derive(Clone)]
pub(crate) struct ServerForm {
    service: Service,
    inputs: [Entity<Input>; 4],
    error: Option<String>,
}

impl ServerForm {
    pub(in crate::ui) fn open(
        service: Service,
        d: &mut Desktop,
        w: &mut Window,
        cx: &mut Context<Desktop>,
    ) {
        let inputs = service.fields().map(|(_, hint)| {
            cx.new(|cx| {
                let mut field = Input::new(false, d.palette, cx);
                field.hint = hint;
                field
            })
        });
        d.ask(
            Dialog::Server(Self {
                service,
                inputs: inputs.clone(),
                error: None,
            }),
            "",
        );
        inputs[0].read(cx).focus.clone().focus(w, cx);
        cx.notify();
    }

    pub(in crate::ui) fn key(
        &self,
        key: &str,
        reverse: bool,
        w: &mut Window,
        cx: &mut Context<Desktop>,
        d: &mut Desktop,
    ) {
        let current = self
            .inputs
            .iter()
            .position(|field| field.read(cx).focus.is_focused(w))
            .unwrap_or(0);
        if self.inputs[current].read(cx).composing() {
            return;
        }
        match key {
            "tab" => {
                let next =
                    (current + if reverse { self.inputs.len() - 1 } else { 1 }) % self.inputs.len();
                self.inputs[next].read(cx).focus.clone().focus(w, cx);
            }
            "enter" => Self::accept(d, cx),
            "escape" => d.dismiss(),
            _ => (),
        }
    }

    fn accept(d: &mut Desktop, cx: &Context<Desktop>) {
        let Some(Dialog::Server(form)) = &mut d.view.dialog else {
            return;
        };
        match form.service.address(
            form.inputs
                .each_ref()
                .map(|input| input.read(cx).value.trim()),
        ) {
            Ok(address) => {
                d.dismiss();
                // A form names an exact destination. It is opened as typed, never as a
                // partial match such as "studio-backup" for "studio".
                let side = d.app.folders.active;
                match Request::parse(&address) {
                    Ok(request) => d.apply(Action::OpenIn(side, request)),
                    Err(e) => d.app.notice(e.to_string()),
                }
            }
            Err(e) => form.error = Some(e.to_string()),
        }
    }

    pub(in crate::ui) fn view(&self, p: Palette, cx: &Context<Desktop>) -> Div {
        let mut body = col().gap(px(9.));
        for ((title, _), field_input) in self.service.fields().into_iter().zip(&self.inputs) {
            let focus = field_input.read(cx).focus.clone();
            body = body.child(
                row()
                    .gap(px(8.))
                    .h(px(34.))
                    .flex_none()
                    .child(label(title).w(px(96.)).text_color(p.ink_2))
                    .child(
                        field(p)
                            .flex_1()
                            .border_color(p.line_strong)
                            .track_focus(&focus)
                            .focus(move |s| s.border_color(p.accent))
                            .child(field_input.clone()),
                    ),
            );
        }
        let info = match self.service {
            Service::Storage(Protocol::Ftp) => {
                "FTP is unencrypted. Use FTPS if your server supports it."
            }
            Service::Storage(Protocol::S3) => "Enter the secret key separately when you sign in.",
            _ => "Elsewhere will ask for a password or key if needed.",
        };
        let message = self.error.clone().unwrap_or_else(|| info.to_owned());
        body.child(
            div()
                .text_size(px(12.))
                .text_color(if self.error.is_some() {
                    p.danger
                } else {
                    p.ink_2
                })
                .child(message),
        )
        .child(
            row()
                .justify_end()
                .gap(px(8.))
                .child(button("Cancel", p).tap("close-form", cx, Desktop::dismiss))
                .child(
                    primary("Connect", p)
                        .id("use-address")
                        .cursor_pointer()
                        .on_click(cx.listener(|d, _, _, cx| {
                            Self::accept(d, cx);
                            cx.notify()
                        })),
                ),
        )
    }

    pub(in crate::ui) fn title(&self) -> String {
        format!("{} connection", self.service.name())
    }
}

#[cfg(test)]
mod tests {
    use super::{Protocol, Request, Service};
    #[test]
    fn individual_fields_round_trip_through_the_real_address_parser() {
        for service in Service::ALL {
            let bucket = service == Service::Storage(Protocol::S3);
            let option = if bucket { "eu-west-1" } else { "2222" };
            let input = service
                .address(["studio", "sam", option, "/a b/#100%"])
                .unwrap();
            let request = Request::parse(&input).unwrap();
            assert_eq!(request.path.as_deref(), Some("/a b/#100%"));
            assert!(request.host.contains(option));
        }
        assert_eq!(
            Service::Sftp
                .address(["::1", "alice", "2222", "~/projects"])
                .unwrap(),
            "alice@[::1]:2222:~/projects"
        );
        assert_eq!(
            Service::Sftp.address(["studio", "", "", ""]).unwrap(),
            "studio"
        );
    }
    #[test]
    fn rejects_mixed_addresses_and_invalid_ports() {
        for host in [
            "",
            "ftp://studio",
            "sam@studio",
            "sam:password@studio",
            "studio:22",
        ] {
            assert!(Service::Sftp.address([host, "", "", ""]).is_err());
        }
        let path = Service::Sftp.address(["studio", "", "", "2025"]).unwrap();
        assert_eq!(Request::parse(&path).unwrap().host, "studio");
        for port in ["0", "-1", "65536"] {
            assert!(Service::Sftp.address(["studio", "sam", port, ""]).is_err());
        }
    }
}
