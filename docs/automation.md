# Automate Elsewhere

Run `elsewhere --help` or `elsewhere sync --help` for the installed options. The commands below run without opening a window. A bare local folder or host still launches the desktop. Use `./sites` for a local folder named after a command.

## Connect

Use local paths, the protocol URLs in the [connection table](../README.md#open-a-workspace), or `@Name` for a site saved in the desktop. Quote names containing spaces. Use `./@name` for a local entry starting with an at sign.

```sh
elsewhere sites --json
elsewhere find '@Design studio' '*.svg' --keychain
elsewhere find sftp://sam@studio/~/work '*.pdf' --key ~/.ssh/work
```

The command line only uses built-in connections. SSH requires an existing host key pin or a matching default known-hosts entry. Verify new servers in the desktop first. Managed SSH routes and interactive challenges require the desktop.

- Use `--keychain` for saved passwords or S3 secrets, `--key PATH` for a private key, or `--agent-key SHA256:…` for one specific SSH agent key.
- `--password-stdin` reads one line for one remote account, including an encrypted key's passphrase. Keep credentials out of arguments, URLs, preset files and logs.
- Plain FTP, `webdav+http://` and `s3+http://` require `--allow-insecure` each time. These connections expose data and cannot use the keychain. Use a protected protocol whenever possible.

## Copy and recover

```sh
elsewhere copy ./archive.zip sftp://sam@studio/~/archive.zip --keychain --resume --verify --json
elsewhere copy ./data ./backup/data --limit-kib 2048 --max-files 4 --preserve-times
elsewhere chmod 640 ./report.csv ./summary.csv --dry-run
elsewhere chmod 750 ./reports --recursive --dry-run
```

`copy` takes the exact destination path. Its parent must exist. It refuses to overwrite a file unless you pass `--replace`. Use `sync` to merge folders. `chmod` applies to the named items by default. With `--recursive`, it reports the count before changing files and folders, including hidden ones. Links and special files inside those folders are skipped. Use `--dry-run` to inspect counts without applying changes.

Use `--resume` from the first invocation for a regular file. Repeat the command after interruption. Elsewhere records the source metadata, SSH identities, staging ID and any replacement approval under `elsewhere/automation` in the OS configuration directory. It locks that destination across participating processes, checks the previous contents before replacing them, and compares a saved prefix before reusing it. Interrupted parallel writes can leave gaps. If a prefix or identity check fails, review the destination and start a fresh copy without `--resume`. A successful resumed copy clears the checkpoint. Copying without this option does not create or consume a checkpoint.

`--verify` reads the staged file and source back before publication. A successful single-file read-back produces a SHA-256 digest. `--limit-kib` caps the flow of copied data in KiB per second. `--max-files` limits concurrent files across a run and `--preserve-times` keeps modification dates on local and SFTP files. Protocol buffers, comparison reads and verification traffic can change the instantaneous network rate.

## Preview and save a one-way rule

```sh
elsewhere sync ./public '@Staging' --keychain --dry-run \
  --include '*.html' --include '*.css' --exclude drafts --save ./publish.json
elsewhere run ./publish.json --dry-run --keychain --json
elsewhere run ./publish.json --keychain --verify
```

Both roots must already exist and must be separate. Every run builds a fresh comparison. A rule records direction, addresses, hidden-file policy, patterns and replacement policy. It stores absolute local paths. Save it outside both trees and use a new filename. A preview with `--save` writes the requested rule while leaving both trees untouched. Treat rules as instructions to move data and review them before running them.

- Patterns are case-sensitive globs against relative paths with `/` separators. `*` can match across directories. Excluding a folder name prunes its entire subtree. Exclusions take priority. Add `--hidden` to include dotfiles and hidden entries.
- Unchanged files and destination-only entries stay in place. A conflict or unsupported source entry stops a live run before copying. The preview lists conflicts. Add `--replace` when creating a rule only if you intend every future run to replace changed destination files. Each run rechecks the versions it compared before publishing replacements.
- The desktop comparison supports reviewed changes in both directions. Automated rules copy one way and never propagate deletions.

## Run on changes or an interval

```sh
elsewhere run ./publish.json --watch --keychain --verify
elsewhere run ./publish.json --every 900 --runs 4 --keychain --json
```

Both modes run once immediately. `--watch` uses native filesystem notifications on a local source and waits for changes to settle before comparing again. `--every` waits the given number of seconds after a run completes. Runs never overlap in one process. `--runs` includes the first run. Without a count, these modes continue while the process is running. An error stops the process. Use a system scheduler to start a single run at a particular calendar time.

## Output and exit codes

`--json` emits one JSON object per line on stdout. Events include `site`, `match`, `plan`, `conflict`, `unsupported`, `chmod`, `copy` and `replace`. Each includes `path` and `dry_run`. Copy receipts report bytes, reused bytes, elapsed milliseconds, skipped entries, verified file count and an optional SHA-256 digest. Paths and account names can appear in the output.

Sync copies independent files concurrently. Live receipts arrive in completion order. Preview output follows plan order. If a copy fails, sync stops starting new jobs and waits for active jobs to finish. Run the same rule again to compare what remains.

Success exits with 0. A preview can succeed with conflicts, so check the plan's `conflicts` field. Runtime failures exit with 1 and command syntax errors with 2. Diagnostics go to stderr.

## Provider limits

New desktop jobs and opted-in file checkpoints record a digest of the connection route. Changing the built-in SSH account, server fingerprint or transport blocks automatic reuse. With system OpenSSH, Elsewhere compares the reported login identity for additional data connections. Recovery across sessions relies on the configured SSH route and OpenSSH’s host checks.

- **SFTP** supports built-in password, key and agent authentication. SFTP file permissions use the server's own permissions policy.
- **FTP and explicit FTPS** use passive binary transfers. An upload can resume when the server supports restart offsets for writes. Rename and overwrite guarantees depend on the server. Elsewhere never deletes an existing file to force a refused rename. Implicit FTPS bookmarks are skipped. FileZilla profiles that try explicit TLS are imported with TLS required.
- **WebDAV** needs PROPFIND, lengths for regular files and MOVE for publication. Replacing a file also requires a strong ETag and an exclusive write lock. If the server won’t provide either, choose Keep both or use another destination. The client refuses recursive collection deletion.
- **S3** uses directory prefixes and server-side copy followed by deletion of the staging object. This takes two operations. For individual files over 8 MiB and up to 625 GiB, `--resume` saves the upload ID and confirmed part hashes and revisions in `elsewhere/multipart`. Restarting reads the source again to check each saved part. The desktop uses the same records when **Keep transfer history** is enabled. Configure a bucket lifecycle rule for abandoned multipart uploads. Renaming prefixes and resolving a prefix and object with the same name are unsupported.
- **WebDAV and S3** can require a fresh upload after interruption. A checksum receipt describes the staged contents checked before publication. It cannot certify later server-side changes.
