# Elsewhere

A two-pane SFTP file manager for macOS, Linux and Windows. Elsewhere reads your SSH aliases and uses the system OpenSSH client, including your keys, agent and jump hosts.

![Local and remote folders in Elsewhere](docs/elsewhere.png)

## Get started

Use a [desktop build](https://github.com/killedoxygen/elsewhere/actions/workflows/desktop.yml) or run `cargo run --release --locked` with stable Rust. Make sure `ssh` is on your PATH.

Choose an SSH alias or enter `user@host:port`. If you use Tailscale, choose **Show devices** to list your tailnet through the local CLI. The selected device needs an SFTP server.

Drag files between panes or select them and press **Ctrl+Enter** (**Command+Enter** on macOS). Open **Transfers** to cancel a copy or return to its destination.

Copies stop on a name conflict. Folder copies include hidden files. Canceling leaves completed files in place. Deletion is permanent.
