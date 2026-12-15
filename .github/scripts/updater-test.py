"""Find the app test binary via Cargo's JSON output, independent of target layout."""

import json
from pathlib import Path
import shutil
import sys

(binary,) = (
    Path(item["executable"])
    for item in map(json.loads, sys.stdin)
    if item["reason"] == "compiler-artifact"
    and item["target"]["name"] == "elsewhere"
    and item["target"]["kind"] == ["bin"]
    and item["profile"]["test"]
    and item["executable"]
)
shutil.copyfile(binary, "updater-test" + binary.suffix)
