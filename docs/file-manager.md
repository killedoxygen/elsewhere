# Elsewhere as an everyday file manager

The first test is a week of ordinary work. Can someone download a form, find it, rename it, send it to a colleague, put it on a USB drive, and recover from a mistake without reaching for another file manager? The second test is whether that same person can open a server beside the folder and publish a project with confidence.

I would build toward both. Keep the first window simple. Make a tab mean “keep this place” and a split mean “work in both places at once.” Give users a reason to choose Elsewhere even if they never connect to a server.

## What works today

A normal launch opens Home or the requested local folder. The sidebar, tab close buttons and **Split view** make the basic workflow available by mouse. A new tab accepts a folder path or a server address. Explicit remote launches and saved layouts can still open multiple panes.

Elsewhere already has list, icons, tree and columns views, thumbnail loading, Space previews, clipboard operations, drag and drop across apps, batch rename, recursive name search and a transfer queue. Its strongest advantage is what happens when two locations meet. It can compare folders, review replacements, resume copies and check a move before removing the source. Keep these capabilities available from the same window and use plain actions like **Copy to Downloads** whenever the destination is known.

## What I would build next

### 1. Make the folder trustworthy

**Live updates come first.** A browser finishes a download while Downloads is open. The file should appear immediately, stay selected through a rename and disappear if another app moves it. Today the [folder model](../src/model/folders/browse.rs) refreshes after known changes and on request. Add one shared watcher per visible local directory, coalesce bursts, and reconcile on focus or missed events. Preserve the scroll anchor, selection and inline edits. Give remote folders a visible refresh state and respect connection costs.

**Make mistakes reversible.** The [Trash notification](../src/ui/notices.rs) offers a brief undo where [restore is supported](../crates/engine/src/files.rs). macOS currently requires recovery outside Elsewhere. Add a Trash location with Put Back, then an operation history with named Undo and Redo actions for rename, create, move and copy. Record completed items, including partial successes. Check identity and changes before reversing anything. Never remove a copy that someone has since edited. Show permanent deletion explicitly on providers without recovery.

**Make copy and move predictable.** Today dragging copies. Show the operation and destination under the pointer, offer a move modifier and keep cross-server moves explicit. Explain skipped links before a large copy. Test packages, aliases, symlinks, tags, permissions, extended attributes and timestamps on each filesystem. Warn before a destination loses meaningful metadata.

The release test is to download, rename, move and undo a folder of mixed files while a second app edits one of them. Every changed or skipped item must be accounted for.

### 2. Finish navigation and desktop integration

Put mounted disks, network shares, cloud storage, free space and safe eject in the sidebar. Let users drag folders into Favorites, reorder them and drop files onto them. Offer Recents only when history is enabled. Show clickable path segments when space allows. Remember the view and sort order per folder.

Make **New window**, **Open with**, **Share**, **Show in folder** and **Open in Terminal** easy to find. Support dragging tabs to reorder them or move them between windows. Add Reopen Closed Tab and restore the folder, selection and scroll position. Keep saved sessions free of credentials and half-typed addresses.

Offer a familiar shortcut preset. [Finder uses Command+T for a new tab](https://support.apple.com/en-gb/guide/mac-help/mchld6b9e240/mac). Elsewhere currently uses it for timed pane placement. I would make New Tab the default for new users in a future release, give placement its own shortcut, and preserve existing bindings and an explicit placement preset for current users.

| Platform | What would make switching practical |
| --- | --- |
| macOS | Open folders sent to the app, treat app bundles as launchable items, support Quick Look, tags, iCloud status and native sharing. Test VoiceOver, protected folders and a signed, notarized install. |
| Windows | Show drives, UNC shares and OneDrive availability. Support Explorer clipboard and context actions, Recycle Bin recovery, and file selection requests from other apps. Test with Narrator. |
| Linux | Handle directory associations and [FileManager1 requests](https://wiki.freedesktop.org/www/Specifications/file-manager-interface/), mounted volumes, desktop Trash and portal handoffs. Test Orca, X11 and Wayland. |

Offer system integration as an explicit, reversible choice. Treat opening a folder from another app as a separate task from replacing an operating system component. For example, Mac apps can use their own [AppKit Open panel](https://developer.apple.com/documentation/appkit/nsopenpanel). A useful first milestone is opening a download from a browser with the right file selected.

### 3. Find and organize files across locations

Unify **Filter this folder** and **Search subfolders** behind a visible search field with scope controls. Show the parent path in results and let people preview, copy or move several matches directly. Add kind, date, size and content filters, then saved searches. Use local indexes when available. Start remote searches only on request, with progress, cancel and clear limits.

Add a persistent preview and information pane for comparing photos, PDFs and media without repeatedly opening a viewer. Add ZIP creation, browsing and extraction with a destination preview, conflict review and limits on expanded size. A good test is finding last week’s invoices across several folders, checking each PDF, then creating a ZIP without disturbing the originals.

### 4. Give experienced users a reason to stay

Save named workspaces containing tabs, split positions, folder pairs and view settings. Let a user reopen a local project, staging server and production bucket with one command. Keep live destinations visibly marked. Put the existing comparison and command-line sync rules behind a desktop editor with a dry run, per-file decisions and a run history. Reopening a workspace should never silently start a sync.

Then add a command palette, reusable rename templates, a duplicate finder and collections of references spanning locations. Removing a reference should leave the file alone. Defer a general plugin system until the core operations have consistent progress, cancellation and recovery.

## Which ideas are worth borrowing

| Reference | Design lesson for Elsewhere |
| --- | --- |
| [Finder](https://support.apple.com/guide/mac-help/organize-your-files-in-the-finder-mchle9f0a1b2/mac) and [Smart Folders](https://support.apple.com/en-lamr/guide/mac-help/mchlp2804/mac) | Put preview, tags and saved searches close to the files. A folder can answer a recurring question like “What did I edit this week?” |
| [File Explorer](https://support.microsoft.com/en-us/windows/experience/fileexplorer/file-explorer-in-windows) | Make frequently used folders easy to pin and reach from anywhere. |
| [GNOME Files](https://help.gnome.org/gnome-help/files-search.html) and [KDE Dolphin](https://apps.kde.org/dolphin/) | Let people act directly on search results and add a second view when a task needs it. |
| [Thunar](https://docs.xfce.org/xfce/thunar/custom-actions) | Let people add actions to the right-click menu for specific file types. A photographer could add **Convert to JPEG** for selected images and keep it out of the way when browsing documents. |
| [Total Commander](https://www.ghisler.com/index.html) and [Directory Opus](https://docs.dopus.com/doku.php?id=basic_concepts%3Avirtual_file_system%3Afile_collections) | Treat archives and collections as places where ordinary file actions still work. |
| [ForkLift](https://binarynights.com/manual) and [Yazi](https://yazi-rs.github.io/docs/quick-start/) | Make recurring sync jobs reusable and give keyboard users quick navigation, previews and access to background work. |

For each milestone, repeat the task with a mouse, keyboard and screen reader, in a small window and at high display scaling. Track where users leave Elsewhere, what confused them, and whether they could recover independently. Use those observations to choose the next feature.
