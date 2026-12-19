"""Headless end-to-end checks using only temporary local files."""
import hashlib
import json
import os
from pathlib import Path
import subprocess
import tempfile
import time

binary = Path(os.environ.get("ELSEWHERE_BIN", "target/debug/elsewhere")).resolve()
env = {**os.environ, "PATH": "", "DISPLAY": "", "WAYLAND_DISPLAY": ""}


def command(*args, fail=False):
    result = subprocess.run([binary, *args, "--json"], env=env, capture_output=True,
                            timeout=15, text=True)
    assert (result.returncode != 0) == fail, (args, result.stderr, result.stdout)
    return [json.loads(row) for row in result.stdout.splitlines()]


with tempfile.TemporaryDirectory() as work:
    # macOS returns /var/... for temp files but canonicalizes it to /private/var.
    root = Path(work).resolve()
    env.update(HOME=str(root), CFFIXED_USER_HOME=str(root), XDG_CONFIG_HOME=str(root))
    source, dest, preset = root / "source", root / "dest", root / "rule.json"
    dest.mkdir()
    (source / "sub").mkdir(parents=True)
    (source / "skip").mkdir()
    (source / "skip/x.txt").write_bytes(b"exclude subtree")
    (source / "ignored.bin").write_bytes(b"ignore")
    (source / ".private.txt").write_bytes(b"hidden")
    file = source / "sub/data.txt"
    file.write_bytes(b"first")
    output = dest / "sub/data.txt"
    extra = dest / "only-here.txt"
    extra.write_bytes(b"keep")
    preview = command("sync", source, dest, "--include", "*.txt", "--exclude", "skip",
                      "--replace", "--save", preset, "--dry-run")
    assert preview[0]["changes"] == 1 and not output.exists()
    command("sync", source, dest, "--save", preset, "--dry-run", fail=True)
    command("sync", source, source / "sub", fail=True)
    receipts = command("run", preset, "--verify", "--limit-kib", "100")
    assert receipts[-1]["sha256"] == hashlib.sha256(file.read_bytes()).hexdigest()
    assert output.read_bytes() == b"first" and extra.read_bytes() == b"keep"
    assert not (dest / "skip").exists() and not (dest / "ignored.bin").exists()
    assert not (dest / ".private.txt").exists()
    assert command("run", preset, "--every", "1", "--runs", "2") == [dict(
        changes=0, conflicts=0, event="plan", path=str(dest), dry_run=False)] * 2
    file.write_bytes(b"other")
    command("sync", source, dest, fail=True)
    command("copy", file, output, fail=True)
    assert output.read_bytes() == b"first"
    os.utime(file, (1234567890, 1234567890))
    command("copy", file, output, "--replace", "--verify", "--preserve-times", "--max-files", "1")
    assert output.stat().st_mtime == file.stat().st_mtime
    assert output.read_bytes() == b"other"
    # On a default macOS volume these spellings refer to the same entry.
    # A copy without replacement must leave the existing bytes intact.
    existing = root / "Café.txt"
    existing.write_bytes(b"keep")
    for alias in (root / "CAFÉ.TXT", root / "Cafe\u0301.txt"):
        if alias.exists() and alias.samefile(existing):
            command("copy", file, alias, fail=True)
            assert existing.read_bytes() == b"keep"
    if os.name == "posix":
        command("chmod", "000", file)
        command("chmod", "640", file, output)
        assert all(p.stat().st_mode & 0o777 == 0o640 for p in (file, output))
        (source / "cycle").symlink_to(source)
        command("chmod", "777", source / "cycle", fail=True)
        review = command("chmod", "700", source, "--recursive", "--dry-run")[0]
        assert review["skipped"] == 1 and review["changes"] >= 1
        assert file.stat().st_mode & 0o777 == 0o640
        command("chmod", "700", source, "--recursive")
        assert file.stat().st_mode & 0o777 == 0o700
        link = root / "link"
        link.symlink_to(existing)
        command("copy", file, link, "--replace", fail=True)
        assert link.is_symlink() and existing.read_bytes() == b"keep"
    matches = command("find", source, "data.*")
    assert [r["path"] for r in matches] == [str(file)]
    # Kill the process with a partially written staging file. The old
    # destination must survive, and a second invocation must verify the prefix.
    original, target = root / "payload", root / "published"
    original.write_bytes(bytes(range(256)) * 1024)
    target.write_bytes(b"old contents")
    args = ["copy", original, target, "--resume", "--replace", "--verify"]
    def interrupt():
        with subprocess.Popen([binary, *args, "--limit-kib", "64"], env=env) as process:
            try:
                for _ in range(150):
                    if any(item.stat().st_size > 0 for item in root.glob(".elsewhere-*.part")):
                        break
                    time.sleep(.025)
                else:
                    raise AssertionError("The copy never staged a partial file")
                command(*args, fail=True)
            finally:
                process.kill()
    interrupt()
    assert target.read_bytes() == b"old contents"
    assert len(list(root.rglob("elsewhere/automation/*.json"))) == 1
    resume = command(*args)
    assert resume[0]["reused_bytes"] > 0
    assert target.read_bytes() == original.read_bytes()
    assert not list(root.glob(".elsewhere-*.part"))
    assert not list(root.rglob("elsewhere/automation/*.json"))
    interrupt()
    target.write_bytes(b"external edit")
    command(*args, fail=True)
    assert target.read_bytes() == b"external edit"
    with subprocess.Popen([binary, "run", preset, "--watch", "--runs", "2", "--json"],
                          env=env, stdout=subprocess.PIPE, text=True) as watcher:
        try:
            assert json.loads(watcher.stdout.readline())["changes"] == 0
            file.write_bytes(b"watched")
            # Continuous writes to an excluded file must not starve the saved change.
            for _ in range(80):
                if watcher.poll() is not None:
                    break
                (source / "ignored.bin").write_bytes(b"busy")
                time.sleep(.1)
            assert watcher.returncode == 0 and output.read_bytes() == b"watched"
        finally:
            watcher.kill()
print("Copy, recovery, conflict guards, verification, saved sync, interval, watch, find and chmod passed")
