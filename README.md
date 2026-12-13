# Elsewhere

A native, two-pane SFTP file manager for macOS, Linux and Windows. Elsewhere uses your system’s OpenSSH client, including your SSH config, agent and jump hosts.

![Local and remote folders in Elsewhere](docs/elsewhere.png)

## Open a workspace

Download a [desktop build](https://github.com/killedoxygen/elsewhere/actions/workflows/desktop.yml) or run `cargo run --release --locked` with stable Rust. Make sure `ssh` is on your PATH.

In **Where to?**, enter an alias, `user@host:port`, `studio:~/sites/atlas` or `sftp://user@host:2222/srv/data`. To start with the current local folder and a specific remote folder, run `elsewhere . studio:~/sites/atlas`.

**Show devices** lists Tailscale peers through the local CLI. On Windows, choose a WSL distribution or enter `wsl://Ubuntu/studio` to use its SSH client. The destination must support SFTP.

## Work with files

Use Command in place of Ctrl on macOS.

| Shortcut | Action |
| --- | --- |
| Ctrl+K | Open a saved pair, recent folder or another host |
| Tab · Ctrl+L | Switch panes · Go to a folder |
| Space · Arrow keys | Preview text and images · Step through files |
| Ctrl+E | Edit a text file in your preferred editor |
| Ctrl+Enter | Send the selection to the other pane |
| Ctrl+C · Ctrl+V | Copy and paste, including between connected hosts |
| Ctrl+J | Review transfers, pause, resume or resolve conflicts |
| Ctrl+D | Save and link the two open folders |
| Ctrl+Shift+S | Compare folders, choose a direction and review changes |

Drag between panes or drop desktop files onto a remote folder. For the reverse trip, choose **Copy for file manager** and keep Elsewhere open until you paste.

Remote edits use a local working copy. Keep Elsewhere running while you edit. Saves upload automatically, with a review step if the remote file has changed. **Active edits** shows your working copies.

Folder copies include hidden files and skip links and special files. Comparison respects **Show hidden files** and never schedules deletions. Manual deletion is permanent.

**Remember activity** stores recent folder paths and transfer history on this device. Turn it off in **Settings** to clear that history and disable recovery across launches. Saved folder pairs are kept separately.
