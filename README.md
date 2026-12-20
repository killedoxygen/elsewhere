# ![Elsewhere](docs/banner.svg)

A native file manager for folders here and elsewhere, with built-in SFTP, FTP, explicit FTPS, WebDAV and S3. Use one folder, keep others in tabs or tile folders side by side and above one another. The desktop and the [command line](docs/automation.md) share the same Rust transfer engine.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/elsewhere-dark.png">
  <img alt="Elsewhere showing the local Atlas folder on the left and the remote Atlas folder on the right" src="docs/elsewhere.png">
</picture>

## Open a workspace

Download a [desktop release](https://github.com/killedoxygen/elsewhere/releases) or run `cargo run --release --locked` with Rust 1.100 or newer. On a Mac, [install Elsewhere in Applications](#install-on-macos) before the first launch. Direct connections work without installing OpenSSH.

The desktop interface uses GPUI. For a Linux source build on Debian or Ubuntu, install `build-essential pkg-config libglib2.0-dev libxkbcommon-dev libxkbcommon-x11-dev libxcb1-dev libfontconfig1 libvulkan1` and your graphics driver. For a software renderer, install `mesa-vulkan-drivers`. For one-step remote drops on Wayland, install `fuse3` and make sure your session can use `/dev/fuse`.

Elsewhere starts with one tab showing **Home**, or the local folder you opened. On a fresh install the sidebar shows your usual places when the window is wide enough. Click the sidebar button to hide or show it. Elsewhere remembers your choice. **Reopen tabs on launch** restores your previous layout when enabled.

Click **+** beside the last tab for another tab. In a wide window, click the **Split view** icon just left of **View** to open a folder beside the first one. Select a location from the list or use **Choose a folder…**. You can also type an absolute path or `~/Documents`.

Click **×** on any visible tab to close it, even in the background. Closing the last tab in a pane returns its space to its neighbor. Closing the last tab in the window brings back **Where to?**

Choose **Connect to server…** in the sidebar or, when the sidebar is hidden, under **More**. With one local folder open, the connection opens beside it. Enter an alias, `user@host:port`, `studio:~/sites/atlas` or `sftp://user@host:2222/srv/data`, or pick a saved site. For separate fields, choose **Enter details** or press Shift+Tab, pick a protocol and choose **Connect**.

Under **Elsewhere**, click a device name to open it or its arrow to show shortcuts. Expanding a disconnected device shows Home, Filesystem and your pins without connecting. Once connected, the sidebar, tab menu and new tab picker also show up to five folders from that device’s Home. Open Home to see them all.

Press **Command+T** on a Mac or **Ctrl+T** elsewhere to preview a new pane. It opens automatically after 1.5 seconds. Use an arrow key to take control of placement and stop the timer. With one pane open, **Right** then **Up** places the new pane across the top. If a folder is already open on the right, the same keys put the new pane above that folder. Type or paste a destination, or press **Enter** to open immediately. **Backspace** undoes a direction and **Esc** cancels. Right-click the preview or press **F10** for more options.

Each pane has its own tabs. Drag **+** to an edge of any pane to split that pane. Release in the center to cancel. Right-click **+** or choose **More → Pane layout** in that pane to split it, rotate the nearest split, balance the dividers or merge the panes back into tabs. Drag a divider to resize it, or double-click it to center it. Click the folder mark to move a tab to another pane or split it off into a new one.

The picker groups SSH aliases with matching host, user and port hints. It also tucks away local endpoints, names that look like SSH directives and entries whose name lookup has failed twice during this session. Choose **hidden** to see why, or type the alias to find it directly. The eye shows full addresses, including Tailscale names. Grouping uses local configuration and the results of connections you requested. It never probes hosts or edits SSH configuration. Choosing an alternate alias keeps its own SSH settings.

To start with the current local folder and a specific remote folder, run `elsewhere . studio:~/sites/atlas`.

**Show devices** asks the local Tailscale service for peers over a Unix socket or Windows named pipe. On Windows, choose a WSL distribution or enter `wsl://Ubuntu/studio` for its SSH client.

| Connection | Address example | Behavior |
| --- | --- | --- |
| SFTP | `sftp://sam@studio:2222/~/work` | Built-in SSH and verification of the server key |
| Explicit FTPS | `ftps://sam@studio/work` | TLS on the control and data connections, normally on port 21 |
| FTP | `ftp://sam@studio/work` | Cleartext, requires confirmation on each connection |
| WebDAV | `webdavs://sam@studio/remote.php/dav/files/sam/` | HTTPS with Basic authentication or anonymous access |
| Amazon S3 | `s3://ACCESS_KEY_ID@bucket/work?region=eu-west-1` | Defaults to `us-east-1` |
| S3-compatible | `s3+https://ACCESS_KEY_ID@studio:9000/bucket/work` | Custom path-style endpoint |

Use **Settings → Sites** to add an address or bring sites from FileZilla XML and Cyberduck XML bookmarks. Imports use the account, host, port and name. Passwords and unsupported protocols are skipped. Ticking **Live** marks a production account on its tab and on delete confirmations. A host's tab menu can also keep it as a site.

## Install on macOS

Elsewhere runs on **Apple silicon**. Development builds are ad hoc signed. They have no Apple Developer ID signature and Apple hasn’t notarized them.

1. Download the **macos-arm64.dmg** from [Elsewhere releases](https://github.com/killedoxygen/elsewhere/releases). For older releases, use **macos-arm64.zip**. Check the file against the same release’s **SHA256SUMS**. In Terminal, type `shasum -a 256` followed by a space, drag the downloaded file into Terminal and press Return. Discard the file if the hashes differ.
2. Quit any running copy. In Finder, open the disk image and drag **Elsewhere** onto **Applications**. Eject the disk image. For a ZIP, double-click it and drag the extracted app into Applications.
3. Open **Applications → Elsewhere**. If the Mac can’t verify the developer, read [Apple’s first-open guidance](https://support.apple.com/en-us/102445). Only if you trust the release and have checked your download, go to **System Settings → Privacy & Security**. Under Security, choose **Open Anyway** next to Elsewhere and confirm. Stop if macOS reports damage or malware.
4. Browse your local files, or choose **Connect to server…** to open a saved host or enter your SSH alias or `user@host`.

**Already opened the downloaded copy?** In Elsewhere’s installation window, drag the app icon onto Applications or choose **Install**. Quit that copy and reopen Elsewhere from Applications. If you dismissed the window, use **Settings → Updates → Installation**. An existing app stays untouched.

On older builds, macOS can [launch a downloaded app from a temporary read-only location](https://developer.apple.com/documentation/fileprovider/nsfileprovidererror/providertranslocated). If the updater can’t write to the application folder, quit Elsewhere and move the app in Finder as described above. If you can’t write to the shared Applications folder, use an Applications folder in your home directory (`~/Applications`) where permitted.

## Update Elsewhere

The Windows ZIP, macOS app and Linux AppImage check GitHub Releases at startup and every six hours. Elsewhere downloads a newer build in the background and verifies its size and SHA-256 against the GitHub release metadata. Stable builds stay on stable releases. Prerelease builds also see newer prereleases.

Open **Settings → Updates** to see the installed version and check for a new build. When an update is available, the right edge of the floating **Settings** button lights up in coral. Hover over the button to reveal the update action on its right. With the sidebar open, the action appears just above **Settings**.

When an update is ready, close Elsewhere normally to install it, choose **Restart now** in the notification, or use **Update and restart** in Settings. The usual prompts for active transfers and files in your editor still apply. Closing during a download discards the incomplete update.

Choose **View changelog** to search [release notes](CHANGELOG.md) offline. Update checks add newer release summaries to the list. Select a version number to open its full release on GitHub.

Turn off **Install updates on close** for manual updates. Choose **Check for updates**, then **Download update** and **Update and restart** when you’re ready. The app needs write access to its installation folder.

For Linux DEB, RPM and tarball installations or source builds, Settings offers manual checks and a link to the releases. Upgrade using your package manager, a new archive or a rebuild. The desktop release workflow enables self-updating with `--features self-update`. Headless commands never check for updates.

## Sign in

For a direct SFTP address, Elsewhere uses built-in SSH. The default port is 22 and the default username is your local account name. A host asks where its files will be shown, with what has already happened above the question: enter a password, choose a private key, use an available SSH agent or answer keyboard-interactive prompts.

Passwords and S3 secrets are typed into a field of their own. On protected connections, **Keep it in the keychain** stores the credential with the operating system once the sign-in has worked. **Use the one kept** retrieves it. The tab menu can forget it. SSH passwords are scoped to the verified server key as well as the account. Key passphrases are never saved. Cleartext connections cannot use saved credentials.

On first use, Elsewhere checks the default `~/.ssh/known_hosts` file. For an unknown server, verify the SHA-256 fingerprint with the administrator before you click **Trust and connect**. Return never accepts a key. Elsewhere remembers the key for that host and port in its configuration folder under `elsewhere/host-keys`, separately from activity history. A changed or revoked key stops sign-in. The tab menu shows the active transport and lets you copy the built-in connection’s key.

Simple SSH aliases with a literal `HostName` and optional `User` and `Port` can use built-in SSH. WSL and aliases requiring additional SSH configuration use system OpenSSH. For wildcard rules, custom trust files, certificates, proxies or managed SSH policies, turn on **Settings → Always use the system’s OpenSSH** before connecting. Reconnect existing sessions to apply the change. These routes need the appropriate `ssh` executable. Elsewhere never switches transports automatically after a failure.

## Work with files

Click **Back** to return to the last folder you visited. Open the dropdown beside it for **Up**, **Forward**, enclosing folders and **Copy path**. In narrow panes, **Back** moves into the dropdown too. Going up highlights the folder you left. Click a tab’s name to edit its path. Right-click a folder to open it in a background tab or another pane.

Elsewhere watches visible local folders for changes from other apps. While you type a new name, use a menu or drag a file, it waits to update the rows. It checks visible remote folders every 30 seconds while the window is active. Use **Refresh** for an immediate check.

Right-click empty space in a folder and choose **New folder…**, or press **Ctrl+Shift+N**. The command is also in **More**. Press **F10** and choose **Path** to open the navigation menu with the keyboard.

Type in **Search files** at the top of the sidebar to search the active folder and its subfolders. Results appear as you type. Names match regardless of case. Use `*` for any text and `?` for one character. Click a result or press **Enter** to reveal it in its folder. Press **Esc** to return. With the sidebar hidden, **Ctrl+Shift+F** or **More → Search subfolders…** opens the same field above the files.

On the right, **View** switches between List, Icons, Tree and Columns. Choose **More → Both folders** to compare, pair or swap the two most recently focused panes.

Right-click a folder or its background and choose **Pin to sidebar** to keep it under **Here** or its remote device. Drag a pin onto another pin on the same device to change their order, or choose **Move pin up** or **Move pin down** from the folder’s menu. This changes only the order of shortcuts.

Mounted drives appear in the sidebar and folder picker. Use the eject button next to removable media and wait for confirmation before disconnecting. Elsewhere checks for active transfers and asks the operating system to eject without forcing a dismount. Linux uses **gio**, macOS uses **diskutil** and Windows uses Explorer through PowerShell.

Open **Settings** with the sliders at the bottom left. Press Ctrl+F to find a setting. With the sidebar hidden, the sliders turn into a back arrow. Click it to return to the same tabs and selection.

Double-click or press Enter to enter a folder, open a local file in its default app or preview a remote file. Opening a remote file never writes to the other pane. Use **Edit** to work on text, or choose **Download** to save a copy. Space opens a preview on either side. Scroll with the wheel, Up and Down, Page Up and Page Down, Home or End. Left and Right step between files.

Hover over a local file to see its full name and default app. To open it once in a different app, right-click the file, hover over **Open with…**, then choose an app. With the keyboard, press **Right Arrow** on **Open with…** to see the apps and **Left Arrow** to return to the file menu.

In a PDF, type a page number and press **Enter** to jump there. **Home** and **End** take you to the first and last pages. Choose **Fit width** to enlarge the page and scroll within it, or **Fit page** to turn pages with the wheel. **Shift+Space** lets you page through two versions independently. Enter a document password in the masked field if prompted. Elsewhere discards the password after unlocking and renders protected pages only when you request them.

Elsewhere renders PDFs locally in an isolated WebAssembly instance with no access to the network or other files. The preview displays static pages and does not run document scripts, follow links or open attachments. Local files and SFTP supply just the parts the renderer requests. For S3 and WebDAV, Elsewhere checks each range against the same strong ETag to avoid combining different file versions. FTP and servers without ranges or a strong ETag require a temporary download, limited to 256 MiB. The renderer accepts files smaller than 4 GiB. Memory, time and read limits can stop a particularly complex page.

Drag files to a pane, subfolder, tab, or sidebar folder on a connected device. The label under the pointer shows the operation and destination. **Dragging copies by default.** To move files within Elsewhere, pick them up, then hold **Shift** until you release the mouse. Release Shift first to copy instead. Dropping back into the original folder does nothing. Esc cancels the drag and keeps your selection.

When space runs out, the focused pane fills the window. Use Tab or the layout menu to switch panes. The arrangement returns when the window grows.

To copy to several folders at once, right-click a background tab in the destination pane and choose **Add as extra destination**. Use Ctrl+Enter to send to the open folder and any checked tabs in its pane. With more than two panes, choose the destination first.

Use Command in place of Ctrl on macOS.

| Shortcut | Action |
| --- | --- |
| Ctrl+T | Place a new pane with the arrows, or press Tab for a regular tab |
| Ctrl+Shift+T | New tab in this pane |
| Ctrl+K | New tab in the previous pane, or split if there is only one |
| Ctrl+<kbd>\</kbd> | Split right |
| Ctrl+Shift+<kbd>\</kbd> | Split down |
| Ctrl+Shift+M | Maximize the focused pane or restore the layout |
| Ctrl+Shift+H or Ctrl+I in the picker | Show grouped aliases or full addresses |
| Ctrl+W | Close this folder |
| Alt+1 to 9 | Select a tab in this pane |
| Tab | Move to the next pane. On the first connection, Tab focuses a decision and Space confirms it. Enter never accepts a host key |
| Ctrl+B | Show or hide the sidebar |
| Ctrl+L | Type a path or host address. Use the arrow keys to choose a folder and Tab to complete its name |
| Backspace or Alt+↑ | Up one folder (also Command+↑ on macOS) |
| Alt+←, Alt+→ | Back and forward (also Command+[ and Command+] on macOS) |
| Enter | Open the selected item (also Command+↓ on macOS) |
| Ctrl+1 to 4 | List, icons, tree or columns |
| Ctrl+F | Filter the current listing |
| Ctrl+Shift+F | Search below this folder. Enter reveals a result and Esc returns to the folder |
| Ctrl+G | Find the selected name in the previous pane |
| Ctrl+H | Toggle hidden files |
| Letters | Jump to the name they spell |
| Space | Preview text, images and PDFs |
| Shift+Space | See both versions of a file that is on both sides |
| Ctrl+E | Edit a text file in your preferred editor |
| Ctrl+Enter | Send the selection to another pane |
| Ctrl+C, Ctrl+X, Ctrl+V | Copy, cut and paste, including from another connected host. Esc cancels a cut and leaves a copy on the clipboard |
| Ctrl+D | Duplicate |
| F2 | Rename in the row, or part of several names at once |
| Ctrl+N, Ctrl+Shift+N | New file, new folder |
| Del | Move to the Trash here, or delete elsewhere after asking |
| Ctrl+Z | Undo the last reversible file operation |
| Ctrl+Shift+Z | Redo it (also Ctrl+Y on Windows and Linux) |
| Ctrl+I | Info and permissions |
| F10 | Workspace menus |
| Shift+F10 / Ctrl+Shift+F10 | Selection menu / folder menu |
| Ctrl+J | The list of transfers |
| Ctrl+Shift+J | Review the next conflict, failed transfer or saved edit |
| Ctrl+. | Pause everything, or carry on |
| Ctrl+Shift+D | Save the two open folders as a pair |
| Ctrl+Shift+S | Compare the two open folders |
| Ctrl+, | Settings |
| ? | Every key |

Files dropped from another application are always copied. When dragging out of Elsewhere, check the operation shown by the receiving app. Elsewhere downloads remote items automatically and hands them over together when every file is ready. This leaves your clipboard alone.

On Linux, release the mouse as soon as you reach the target. On Wayland, Elsewhere uses a private, read-only FUSE mount. The receiving app gets the filenames immediately. Its first access starts the download and waits until the whole selection is ready. Some apps inspect files while you hover. Unopened offers expire after two minutes. If FUSE is unavailable, Elsewhere downloads the selection and prompts you to drag it again within two minutes.

On macOS and Windows, hold the mouse button outside Elsewhere until the file icon appears, then drop. Keep Elsewhere open until the upload or copy finishes. Elsewhere removes temporary downloads on normal quit.

To paste remote files instead, right-click the selection, choose **Copy for the file manager** and wait for the files to be ready.

Follow progress in the destination folder. Open **More → Transfers** (Ctrl+J) for the queue and completed transfers. When the sidebar is hidden, unfinished work shows a count at the top right or a small dot on **More** when space is tight. A notification collects conflicts, failed transfers and saved edits. Choose **Review** to see what needs your attention. Dismissing the notification leaves every decision available in **Transfers**.

Drag the left edge of a column heading to adjust its width. In icon view, Elsewhere requests thumbnails for visible pictures up to 2 MiB on remote hosts and 24 MiB locally. Larger images keep their file icon.

Remote edits use a local working copy. Keep Elsewhere running while you edit. By default, choose **Review** and then **Upload changes** after saving. **Discard** stops watching and keeps the unsent working copy on this computer. **Settings → Files open in your editor** shows your working copies.

Turn on **Upload remote files on save** in the review window or Settings to send future saves automatically for all remote edits. Pending changes still need approval. Both modes check the working copy and original connection and ask before replacing a changed remote file.

If a file already exists, you can compare the two versions before choosing **Skip**, **Replace** or **Keep both**. In the Transfers popover you can apply one decision to a group of conflicts in the same folder. New conflicts still need a separate decision.

In **Compare**, expand a folder and tick each file on the side you want to send from. Press Enter to review replacements. You can include both directions in the same transfer. Comparison respects each folder’s hidden file setting and never deletes files.

Folder copies include hidden files and skip links and special files. When a move needs a copy, Elsewhere checks the published files against the originals before removing anything. Skipped items, conflicts and interrupted copies leave the originals in place. Cleanup removes only the files it checked and then empty folders. If a server refuses a removal during cleanup, check both locations.

Local deletion uses the Trash by default. Open **Trash** in the sidebar or under **More** and choose **Put Back** beside an item to restore it at its original path. Move any conflicting file aside first. On macOS, Elsewhere lists items it moved to Trash and needs permission to access them. Finder can restore other items.

**More** names the operation you can undo or redo. Each window keeps up to 64 changes in memory, including local creation, renaming, moves on the same volume, Trash, Put Back and fresh copies to local destinations. Undoing a copy moves it to Trash. Elsewhere checks file identity, size and modification time and refuses to trash a copied folder whose contents changed. Replacements, merged folders, remote changes, cross-volume moves and permanent deletions stay outside Undo.

Remote deletion asks first and is permanent. Elsewhere refuses recursive WebDAV deletion because it cannot limit the server’s deletion to the reviewed items.

Select several entries and press F2 to replace part of each name, with every new name shown before anything changes. For Unix and SFTP folders, choose **Include everything inside** in **Info and permissions** to count how many items would change. This applies the same permissions to files and folders, including hidden ones. Links and special files are skipped.

**Settings → Check each file after it arrives** compares the source with the closed staging file before publication. This costs an extra read of both files. Open a completed transfer to see elapsed time, retries, verification count and the SHA-256 digest for a verified single file. **Bandwidth limit** under **Transfers** applies to new jobs in the window. Zero is unlimited.

**Files at once** limits concurrent file copies in the window, including files inside folders. Enter 0 for automatic scheduling. **Keep dates on local and SFTP files** preserves modification times when the source provides them. SFTP stores whole seconds.

The connection picker shows saved sites and pairs without keeping a list of recent destinations. **Keep transfer history** stores transfers on this device. Enable **Reopen tabs on launch** to restore panes, split positions and tabs and reconnect on the next launch. Explicit startup paths and additional windows open independently. Turning history off clears saved tabs and disables recovery across launches. Saved folder pairs are kept separately.

## Long-distance transfers

For folders of small files, Elsewhere lists sibling directories concurrently. Reads and comparisons can borrow idle SSH connections from an earlier transfer. A folder of small files never triggers extra logins.

Small SFTP uploads use [ordered requests](https://datatracker.ietf.org/doc/html/draft-ietf-secsh-filexfer-02#section-6.1) on one channel to write the temporary file, sync it when supported, close it and check its size. Elsewhere checks every reply and rechecks the source before publishing the file.

On high-latency links, Elsewhere can add three independent SSH connections when a large SFTP transfer stalls. If delays persist with enough data left to transfer, Elsewhere can add three more. Each connection’s queue follows its delivery rate. Up to three delayed reads can be retried in parallel. Upload checkpoints advance only when the server has acknowledged every preceding write.

For a new file on the same SFTP connection, Elsewhere can ask the server to [copy the data directly](https://datatracker.ietf.org/doc/html/draft-ietf-secsh-filexfer-extensions-00#section-7). It checks the source and staged file before renaming, just as for an upload. Optional content verification still reads both files back. Resumes, replacements, bandwidth limits and servers without a compatible channel use the regular transfer path.

Built-in SSH can reuse a private key selected for a single-step login for the life of that session. Each additional connection uses the original address and checks the server fingerprint. On Linux and macOS, system OpenSSH must report a matching endpoint, account, server key and user key for each noninteractive login. Existing OpenSSH control socket settings take precedence. If additional connections are unavailable, the copy continues over the original connection.

After a connection drops, Elsewhere keeps trying while a tab or active transfer needs the host. The delay starts at one second and doubles up to 30 seconds. Returning to the window can bring the next attempt forward. Choose **Retry now** to skip the wait. If you cancel sign-in or the server rejects it, choose **Reconnect** when you’re ready.

A transfer can restart automatically up to three times. If that fails, **Transfers** shows the reason and lets you retry when the connection is stable. Elsewhere checks the saved portion against the source before reusing it. If the source changed or the bytes disagree, choose **Start over** to discard the partial copy. See [provider limits and recovery](docs/automation.md#provider-limits) for differences between servers.

## How the code is laid out

The repository is a Cargo workspace. The app is at the root and three libraries sit under `crates/`.

| Crate | What it holds |
| --- | --- |
| `explorer` | A file manager's folders and the views that draw them: listing, order, filter, selection, history, and the list, icons, tree and columns layouts. It knows nothing about SSH or transfers; another GPUI app can host it by implementing one trait. Without its `view` feature it is only the model. |
| `engine` | Everything done without a window: addresses, SSH aliases, sessions over SFTP, FTP, WebDAV and S3, the transfer engine, comparison, search, previews and saved places. The command line uses it directly. |
| `kit` | The design system: tokens, primitives, the glyph sheet, the text field and the window frame. |
| `elsewhere` (root) | `src/model` is what the window knows and does, `src/ui` is how it is drawn, `src/cli` is the command line. |

`design/mock` holds the source of the design the interface follows.

## Package the Mac app

On Apple silicon with Xcode command line tools and Python 3.11 or newer, run the following from the repository root.

```sh
cargo build --locked --release --features self-update
bash packaging/package.sh
bash packaging/macos/verify.sh "target/packages/elsewhere-$(cargo pkgid --locked | sed 's/.*[@#]//')-macos-arm64.dmg"
```

The packager installs pinned Python wheels in a temporary environment. The DMG is for Finder and the ZIP is for updates. Verification copies the app from the mounted image, ejects it, checks both bundles and runs the CLI tests from the copy. To check the first-open experience, use a browser download of the published build on a Mac where it hasn’t been approved yet.

## Connection checks

`cargo test --locked` runs an encrypted client and server over memory streams with synthetic keys and files. On Linux, run `cargo build --locked` and `tests/builtin-smoke.sh` to drive the desktop against a temporary loopback server with an empty executable search path. This needs Xvfb, xauth, xdotool and Python 3. With the optional OpenSSH test tools installed, `cargo test --locked openssh_ -- --ignored` also exercises an independent server over local pipes.

On Linux, `tests/tiling-smoke.sh` checks grouped SSH aliases, sending to a specific pane and reopening from an empty window. `tests/layout-smoke.sh` checks native layouts with ImageMagick and Pillow at two display scales. `tests/accessibility-smoke.sh` checks mouse navigation, tab controls, focus and checkbox state on a private AT-SPI bus using the system Python and PyGObject. `tests/drag-out-smoke.sh` drops files into a separate GTK 3 window under Xvfb with PyGObject and `gir1.2-gtk-3.0`. `tests/wayland-drag-smoke.sh` needs Sway, Chromium, Xvfb, xdotool, the OpenSSH SFTP server and a working FUSE 3 setup. It releases a file before the download completes and verifies the checksum in a local browser upload field. Run `FUSERMOUNT_PATH=/usr/bin/fusermount3 cargo test --locked shared_readers_never_see_a_partial_batch -- --ignored` to test concurrent readers against a live mount. `tests/disk-full.sh` fills a disposable 4 MiB memory filesystem and checks that a replacement can resume. It requires user and mount namespaces.

Run `python3 tests/automation.py` after a debug build for headless automation and interrupted-copy tests. On Linux, `tests/keychain.sh` uses a disposable D-Bus session and GNOME Keyring. The independent loopback servers in `python3 tests/protocols.py` need `pyftpdlib`, `pyOpenSSL`, `wsgidav`, `cheroot` and `moto[server]` in a Python environment. The test creates a short-lived certificate authority and trusts it only inside its test processes.

On Linux, `python3 tests/protocols.py --desktop` also checks an FTPS upload in GPUI and reuses the saved OS credential from a fresh command-line process. Both application processes run with an empty executable search path and a private keyring.

On macOS, set `SFTP_SERVER=/usr/libexec/sftp-server` for the OpenSSH tests. The [Apple Silicon validation report](docs/macos-validation.md) covers the packaged app, native desktop checks and the scope of the FTPS and Keychain tests.

See the [file manager design](docs/file-manager.md) for everyday workflows and the [product roadmap](docs/product-roadmap.md) for release checks.

## Performance checks

Run `cargo test --locked -p engine large_pdf_random_access -- --nocapture` to time the first and last pages of a synthetic 5,000-page PDF. The test checks the pixels and limits the bytes fetched into the preview cache. With the standalone OpenSSH SFTP server installed, run `cargo test --locked -p engine openssh_pdf_random_access -- --ignored --nocapture` for the same check over local pipes.

For heavier workloads, run `cargo test --locked -p engine pdf_workload -- --ignored --nocapture` with 4 GiB of temporary space available. It builds two synthetic 2,000-page files, one containing full-page 2400 × 3200 JPEG scans and one containing vector floor plans. Each page has a separate copy of the same stream. The test reports time to the first page, time to jump to the last page, bytes fetched and WebAssembly memory. Timings exclude fixture creation and use the local filesystem.

On Linux with OpenSSH and `sshd` installed, run the encrypted workload with

```sh
cargo test --release --locked --config profile.release.lto=false performance::encrypted -- --ignored --nocapture
```

This runs both ends of SSH over local pipes with temporary keys and folders. Set `TMPDIR` to a directory on the disk you want to measure. It uploads 1,024 small files, checks a 64 MiB round trip byte for byte, browses 11,025 entries and compares nested folders. It also checks pause, resume, clearing history during transfers and skipping conflicts.

Times are in milliseconds. Browse and refresh include the full operation. Their foreground times cover only the app’s event handling. Sorting, queue checks and comparison ticks each measure 1,000 model operations. Filtering measures 50 typing and backspacing sequences. The test excludes window painting and network latency.

The other local performance checks use Python 3 and the standalone OpenSSH SFTP server. Set `SFTP_SERVER` if it is installed outside `/usr/lib/openssh`. Run them with `cargo test --release --locked --config profile.release.lto=false -- --ignored --nocapture --test-threads=1 performance:: history_save`.

### WAN benchmarks

The Linux runner needs Python 3.9+, OpenSSH client and server, iproute2, unprivileged user and network namespaces, and kernel support for IFB and netem. It uses isolated TCP sockets and temporary keys. The first number is the full-duplex rate limit in Mbps and the second is round-trip delay in milliseconds.

```sh
tests/performance/wan.sh --netem 1000 40
tests/performance/wan.sh --netem 10000 80
ELSEWHERE_WAN_MIB=256 tests/performance/wan.sh --netem 10000 80
ELSEWHERE_WAN_COLD=1 tests/performance/wan.sh --netem 10000 80
ELSEWHERE_WAN_VERIFY=1 tests/performance/wan.sh --netem 10000 80
ELSEWHERE_WAN_FILES=1024 tests/performance/wan.sh --netem 1000 40
ELSEWHERE_WAN_FILES=128 ELSEWHERE_WAN_DIRS=64 tests/performance/wan.sh --netem 1000 40
tests/performance/wan.sh --disconnect
tests/performance/wan.sh --limited
tests/performance/wan.sh --shared
tests/performance/wan.sh --loss 17
tests/performance/wan.sh --loss 17 0.2
ELSEWHERE_WAN_SERVER_COPY=1 ELSEWHERE_WAN_MIB=48 tests/performance/wan.sh --loss 17 0.2
```

The runner uses the app’s automatic settings and reports elapsed milliseconds for a 64 MiB upload and download, a folder of 96 small files in both directions, folder verification and resuming a half-finished download. It checks the resulting files and excludes login time. The configured link rate is a ceiling. With `ELSEWHERE_WAN_COLD=1`, the isolated fixture starts with a file already on the server and measures just the first download on a new connection.

Set `ELSEWHERE_WAN_VERIFY=1` to include content verification in transfer times. The runner checks the payload digest and the verified file count for each folder.

Set `ELSEWHERE_WAN_SERVER_COPY=1` to measure a copy between two paths on the same server in the isolated fixture. The runner creates the source before timing and checks both files byte for byte afterward.

Set `ELSEWHERE_WAN_FILES` to time a folder upload, a download and a content comparison on a fresh connection. Each file is 4 KiB. Set `ELSEWHERE_WAN_DIRS` to distribute the files across that many sibling folders. The default puts them all in one folder.

Use `--disconnect` to interrupt copies, `--limited` to restrict the server to one session, or `--shared` for an existing OpenSSH control path. All connections share one rate limit per direction. The runner reports the number of TCP connections as `wan tcp`.

The `--loss` profile takes a seed and an optional percentage of packets to drop in each direction (default 0.05%). It uses `ethtool` to disable packet aggregation inside the test namespace. Its optional seed requires `tc` with netem seed support. Set `ELSEWHERE_WAN_INTERACTIVE=1` to time folder metadata requests during uploads and downloads.

To measure a real connection, run `tests/performance/wan.sh --host my-test-host` with an authorized SSH alias that allows SFTP and noninteractive shell access. This transfers real data and needs space for two local copies plus a partial and one remote copy. The runner creates a new temporary directory under the host’s `/tmp` and removes it on exit.
