# Elsewhere

A native, two-pane SFTP file manager for your existing OpenSSH setup. Open a local folder, choose an SSH alias, then drag files across or use the arrow between the panes.

![Elsewhere showing a local project and a connected SFTP folder](design/screens/light.png)

[See the transfer queue](design/screens/dark.png)  |  [Browse SSH aliases](design/screens/hosts.png)  |  [Compact layout](design/screens/compact.png)

## Run it

Use a current stable Rust toolchain and have OpenSSH’s `ssh` client on your PATH. From the repository root, run `cargo run --release --locked`. To start in a particular local folder, use `cargo run --release --locked -- ~/Projects`.

The app uses Rust, egui and a native OpenGL window. Files and icons render locally. Browsing, connecting and copying run off the UI thread.

| Desktop | Build and runtime notes |
| --- | --- |
| Debian, Ubuntu and Fedora | Use a graphical Wayland or X11 session, OpenGL and the distribution’s OpenSSH client. The Linux archive includes a launcher and an icon. |
| WSL | Run the Linux build through [WSLg](https://learn.microsoft.com/windows/wsl/tutorials/gui-apps) using the distribution’s SSH client and home directory. |
| macOS | The macOS build produces an ad hoc signed app bundle. It has no Developer ID signature or notarization. |
| Windows | Use the desktop executable with the Windows OpenSSH client installed. |

This is an early desktop build. The [desktop workflow](.github/workflows/desktop.yml) checks Linux, macOS and Windows and packages builds on main. For local packaging, run `cargo build --release --locked`, then `bash packaging/package.sh` on the target OS. Packages appear under `target/packages`. On Windows use Git Bash for the packaging step.

## Connect

Elsewhere lists literal Host entries from user and system SSH configuration, including files found through Include globs. Choose an alias, or enter a destination such as `alex@studio.example.com:2222`. The app reloads aliases when you switch back to it. You can also reload SSH hosts from View options.

The displayed address is a hint from the configuration. OpenSSH resolves the actual destination when you connect. This lets your keys, agent, known hosts, jump hosts and conditional configuration work through the same client you use in a terminal. Elsewhere requests the SFTP subsystem and disables forwarding, agent forwarding and configured remote commands for that session.

An existing SSH askpass helper takes precedence. Otherwise Elsewhere provides a separate prompt window for OpenSSH. The app keeps no password database.

## Move files

- Select one or more files or folders and use the arrow, drag between panes, or drop local files onto the app to upload them.
- Use **Transfers** to view progress, cancel work or reopen a completed transfer’s destination. Progress also appears in the destination folder. History lasts for the current session.
- A file is copied to a temporary name before being placed at its destination. Name conflicts stop that item. Folder copies include hidden files, and completed files stay in place if a later item fails or you cancel.
- Right-click to rename, create folders, copy paths or delete. Deletion is permanent and requires confirmation. Only empty directories can be deleted.
- Symbolic links and special files cannot be copied. Folder merging, resuming partial copies, preserving ownership and permissions, and mobile builds are outside this first version.

## Keyboard

On macOS, use Command in place of Ctrl and Option in place of Alt.

| Action | Shortcut |
| --- | --- |
| Connect | Ctrl + K |
| Switch panes | Tab |
| Go to a folder, filter files | Ctrl + L, Ctrl + F |
| Back, forward, parent folder | Alt + Left, Alt + Right, Backspace |
| Open a folder, open a local file or download a remote file | Enter |
| Send selection | Ctrl + Enter |
| Toggle transfers, toggle sidebar | Ctrl + J, Ctrl + B |
| New folder, rename, delete | Ctrl + Shift + N, F2, Delete |
| Show or hide hidden files | Ctrl + . |
| Refresh | Ctrl + R or F5 |

## Verify a build

Run `cargo fmt --check`, `cargo clippy --locked --all-targets -- -D warnings` and `cargo test --locked`.

The OpenSSH integration test uses a local SFTP subsystem over pipes. Run `cargo test --locked openssh_round_trip -- --ignored`. Set `SFTP_SERVER` to the subsystem executable if it lives outside `/usr/lib/openssh/sftp-server`.

On Linux, build with `cargo build --locked` and run [the desktop smoke test](tests/desktop-smoke.sh). It uses Xvfb, xauth, xdotool, Mesa, ssh and sshd. It creates temporary keys and folders, connects through pipes, verifies transferred bytes in both directions and checks that history opens the right folder. It opens no listening port.

Run `ELSEWHERE_STRESS=1 tests/desktop-smoke.sh` to also navigate a 25,000-file folder, check idle CPU use at the end of the list and rename the last file.

## Design

See the [design notes](design/SPEC.md) and [offline gallery](design/mockup.html). The bundled Inter typefaces use the [SIL Open Font License](assets/Inter-OFL.txt). The custom [icon sheet](assets/icons.svg) and [app icon](assets/elsewhere.svg) are included as editable SVGs.
