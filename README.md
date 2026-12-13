# Elsewhere

A two-pane SFTP file manager for macOS, Linux and Windows. Elsewhere reads your SSH aliases and uses the system OpenSSH client, including your keys, agent and jump hosts.

![Local and remote folders in Elsewhere](docs/elsewhere.png)

## Get started

Download a build from [Releases](https://github.com/killedoxygen/elsewhere/releases) or run `cargo run --release --locked` with stable Rust. Make sure `ssh` is on your PATH.

Choose a host or enter `user@host:port`. Drag files between panes or select them and press **Ctrl+Enter** (**Command+Enter** on macOS). Open **Transfers** to cancel a copy or return to its destination.

Copies stop on a name conflict. Folder copies include hidden files. Canceling leaves completed files in place. Deletion is permanent.
