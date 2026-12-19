# Elsewhere engineering priorities

The [file manager design](file-manager.md) proposes priorities for everyday browsing, safe changes, desktop integration and advanced workflows.

The desktop and [headless commands](automation.md) share provider sessions, comparison plans, transfer guards and staged publication. A release decision should consider the guarantees each server actually provides. The [provider limits](automation.md#provider-limits) describe the current boundaries.

## Implemented and exercised locally

| Area | Current behavior | Regression check |
| --- | --- | --- |
| Connections | Built-in SSH, explicit FTPS, opt-in FTP, WebDAV, S3, direct Tailscale service discovery | Encrypted in-memory SSH, loopback protocol fixtures, desktop smoke tests |
| Sites | Named accounts, production labels, FileZilla and Cyberduck import preview, optional OS credential storage | Import allowlist tests, restart smoke test, FTPS desktop sign-in and CLI credential reuse through an isolated Linux Secret Service |
| Reliability | Reviewed replacements, verified prefixes, optional full read-back, receipts, desktop history and optional headless file checkpoints | Equal-length corruption, changed destination, killed process and retry |
| Sync | Two-way desktop review, one-way saved command-line rules, dry runs, include and exclude patterns, intervals and local watching | Repeat a completed sync, reject a conflict and trigger a watched update |
| File management | Recursive name search, batch prefixes, Unix and SFTP modes, shared payload limit | Native UI actions, link refusal and shared pacing tests |

## Next release gates

1. **Identity and recovery.** Exercise OS credential storage on macOS and Windows. Test a locked vault and SSH key rotation during an interrupted copy. Add an identity inspector, explicit rotation records and per-site policy. Ensure a changed route or identity cannot inherit earlier approval.
2. **Publication and failure handling.** Extend the Linux full-disk and loopback recovery tests to native Windows and macOS filesystems. Qualify multipart recovery, conditional S3 copies and WebDAV locks against deployed services. Check server-specific FTP rename behavior and version-aware replacements. Distinguish an interrupted publication from a confirmed write in durable history.
3. **Automation and usability.** Add a desktop editor for saved rules, review of a fixed snapshot across processes, background scheduling with run history, per-site budgets and fair scheduling between sites. Keep deletion separate from repeatable copy rules. Require explicit review and a recovery policy before supporting mirrored deletes.
4. **Shipping quality.** Verify clean installs, upgrades, keyboard navigation, screen readers, display scaling and both themes on each supported OS. Measure time to first listing, browsing latency during copies, peak memory and throughput under latency and packet loss. Keep the conditions and results for each transport separate.
