# Elsewhere desktop design

The [native gallery](mockup.html) shows an OpenSSH host list, a connected session, a transfer in progress and two narrow-window views. The captures use sample files and a local OpenSSH server. All dimensions below are in egui points.

## File browser

A new window opens at 1240 × 768. Both folders share a flat background. A single vertical line divides the folders, another separates the sidebar, and horizontal lines sit below the column captions and above the footer. The lists have no grid lines. Leave the space below the files blank.

| Region | Size | Contents |
| --- | --- | --- |
| Sidebar | 196 wide | Sidebar control and Transfers, followed by Here and Elsewhere |
| Pane toolbar | 44 high | Back, forward, location, breadcrumbs, filter and folder options |
| Column captions | 24 high | Name, Size and Modified, with a chevron for the current sort |
| Rows | 28 high | File icon, name and metadata |
| Footer | 32 high | Item count or selection and byte total, with View options at the far end |

The first row starts four points below the caption rule. Both panes use the same baselines, including the host picker. Adjacent selected rows share one highlight with rounded ends. A single selection has four rounded corners. Size aligns right and Modified aligns left.

The sidebar lists existing local places, the current folder and the filesystem. SSH aliases follow under Elsewhere. Spacing separates the groups. A check beside the active alias and the host name in the toolbar identify the connection. The app icon stays in the operating system's window and launcher.

## Navigation

The Here and host buttons open location menus. Clicking a parent breadcrumb goes to its folder. Clicking the current folder opens the location field. Long paths keep their final components. The filter replaces the navigation controls in its own pane. Menus use short groups separated by space, with one outside border and a light shadow.

Before connection, the remote pane lists aliases and their configured addresses. The address field filters this list and accepts a typed destination. With no aliases the pane presents a single connection form. During connection it shows the destination and a Cancel button.

Drag the divider to adjust the split. Double-click to restore equal widths. The drag target extends three points to each side of the line, below the toolbar.

## Transfers

The 28-point arrow at the top of the divider has a 34-point hit area. It points away from the focused selection and turns blue when a transfer is available. The destination shows an incoming file immediately, with progress in the size column and the direction in the date column. The row opens transfer details.

Transfers at the top of the sidebar replaces the places list with the queue. The two file panes keep their widths and scroll positions. Active jobs appear first in queue order. Finished jobs follow in reverse chronological order. Each transfer takes one 28-point row, aligned with the file list. Arrows match the direction of the send button. The heading shows how many items remain and the current speed. The running row shows its progress. Hover for the full name, host and transfer details. Each pending item has a cancel action. Click a completed item to reopen its destination. Files returns to the places list.

## Narrow windows

- Below 960 points the sidebar hides and Transfers opens from the toolbar in a popover.
- Below 440 points per pane the Modified column drops out.
- Below 640 points overall a 36-point strip switches between Here and the remote location. The path bar below it is also 36 points high. Filter, options, Transfers and the send arrow stay within reach.
- The minimum window is 400 × 420.

## Type and color

Use proportional Inter throughout, including paths, SSH aliases, keyboard shortcuts, dates and sizes. The regular face has weight 420 and the emphasis face 590. File names use 13 points, metadata 12, column captions 11.5, and sidebar headings 11.

| Role | Light | Dark |
| --- | --- | --- |
| Sidebar and footer | #F4F4F2 | #17181B |
| File panes | #FCFCFB | #1C1D21 |
| Dividers | #DDDED9 | #33353C |
| Text | #1B1C1F | #ECEDEF |
| Secondary text | #55575F | #A8ABB3 |
| Metadata | #696B74 | #8B8E97 |
| Selection | #E1E5FC | #2A3062 |
| Accent text | #2F43D6 | #9AA5FF |
| Send control | #2F43D6 | #5464EE |

The [icon sheet](../assets/icons.svg) uses 12 columns and five rows of 24-point cells. Controls and documents use tinted outlines. Folders use two overlapping shapes in muted blue. The app loads a local sheet at 1×, 1.25×, 1.5× or 2× and aligns it to physical pixels. The [launcher icon](../assets/elsewhere.svg) uses two offset shapes in ink and cobalt.
