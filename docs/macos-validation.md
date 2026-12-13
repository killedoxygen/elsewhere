# Apple Silicon validation

On 13 December 2026, Elsewhere 0.0.1-dev was built on an Apple M4 running macOS 26.4.1 (25E253) with Rust 1.100.1 and the macOS 26.4 SDK. The checks used temporary homes, synthetic files and loopback servers. The application processes used an empty executable search path for the native protocol tests.

## What passed

| Area | Evidence |
| --- | --- |
| Build | Locked debug and arm64 release builds, formatting, Clippy with warnings denied and 76 default Rust tests. The two OpenSSH subsystem tests passed three consecutive runs |
| Distribution archive | Extracted the ZIP, verified the ad hoc signature and property list, checked the arm64 executable and 1024 px icon, and found only system libraries in its direct dependencies |
| Desktop launch | The executable inside the extracted application opened a visible native window with a fresh home and again with a local folder argument |
| File operations | Verified local copies, collision handling, permissions, saved rules, timed runs, filesystem watching, interrupted replacement, resumption and checkpoint cleanup |
| macOS filesystem | Preserved existing bytes on case and Unicode-equivalent name collisions, refused symlink replacement and verified 1,200 files across 20 directories. A subsequent sync found zero changes |
| SSH and SFTP | Built-in encrypted tests, local OpenSSH subsystem tests over pipes, and an independent AsyncSSH loopback server. The packaged client refused an unknown host, used a synthetic known-hosts entry, signed in with a password and an encrypted key, verified a 64 MiB payload plus a short tail in both directions, and recovered a killed upload |
| Other providers | FTP, explicit FTPS, WebDAV and S3 against pyftpdlib, WsgiDAV and Moto. Covered staging, replacement, verification, empty files, FTP resume and refusal of unapproved cleartext or untrusted TLS |

## Release measurements

The local SFTP benchmark ran three times per condition over pipes to the macOS OpenSSH subsystem. The delayed run added 40 ms to server responses while preserving pipelining. These medians exclude SSH encryption and real network conditions. They were recorded before a subsequent change to parallel transfer scheduling. The evidence archive identifies the benchmark and packaged sources separately.

| Operation | Local | With 40 ms delay |
| --- | ---: | ---: |
| Upload 16 MiB | 6.90 ms | 399.16 ms |
| Download 16 MiB | 4.56 ms | 284.35 ms |
| Upload 48 small files | 18.97 ms | 1,122.25 ms |
| Compare 48 files | 2.14 ms | 483.66 ms |
| List 48 links and their targets | 0.37 ms | 381.98 ms |

Filtering 25,000 entries through five keystrokes and clearing the query took a median 1.19 ms in the model. Saving 5,000 jobs took 8.33 ms.

On the subsequent packaged build, the observer detected a visible window after 117 and 127 ms. Resident memory was about 95 MiB one second later in each run. These two observations measure window visibility only.

## Scope

The window launch check used the unmodified packaged executable. A separate disposable build enabled GPUI test support and captured Metal frames from the app's own scene. Its driver exercised keyboard input, sign-in, Unicode filtering, preview, comparison, settings, hosts, transfers, light and dark themes, resizing to 400 × 420 and restoring to 1240 × 768. It captured 22 states each for SFTP and WebDAV. It compared uploaded data with the original files, including a nested document and an empty directory.

Apple trust evaluation ignores the fixture's `SSL_CERT_FILE`. The Rust test adds one temporary root to the platform verifier for loopback FTPS only. The packaged client rejected the untrusted certificate even with `--allow-insecure`. A successful FTPS session with a system-trusted certificate remains unverified in the package.

The SSH session had a locked login keychain. A noninteractive check confirmed that saving reported an error and one-time credentials remained available. Saving, retrieving and deleting a credential with an unlocked macOS keychain remain unverified. No system trust settings were changed.

This run does not cover Developer ID distribution, notarization, a quarantined download, Intel hardware, older macOS releases, VoiceOver, Retina scaling or a live WAN.

## Repeat the automated checks

Run these commands from the repository root with the Python packages in the [connection checks](../README.md#connection-checks) installed.

```sh
export SFTP_SERVER=/usr/libexec/sftp-server
cargo fmt --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
cargo test --locked openssh_ -- --ignored
cargo build --locked
python3 tests/automation.py
python3 tests/protocols.py
cargo build --locked --release --target aarch64-apple-darwin
bash packaging/package.sh aarch64-apple-darwin
out=$(mktemp -d)
ditto -x -k target/packages/*-macos-arm64.zip "$out"
app="$out/Elsewhere.app"
codesign --verify --deep --strict --verbose=2 "$app"
plutil -lint "$app/Contents/Info.plist"
ELSEWHERE_BIN="$app/Contents/MacOS/elsewhere" python3 tests/automation.py
ELSEWHERE_BIN="$app/Contents/MacOS/elsewhere" python3 tests/protocols.py
cargo test --release --locked -- --ignored --nocapture --test-threads=1 performance:: history_save
```

The desktop driver, extra filesystem stress run, independent SSH server and locked-keychain probe were separate validation fixtures. The macOS CI job runs the OpenSSH and automation checks, then tests the extracted bundle on packaging runs.
