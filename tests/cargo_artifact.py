"""Select the first executable for a target from Cargo's JSON output."""
import json
import sys


def executable(lines, target):
    # Drain the entire pipe even when Cargo reports our target early.
    found = None
    for line in lines:
        if found is None:
            artifact = json.loads(line)
            if artifact.get("executable") and artifact["target"]["name"] == target:
                found = artifact["executable"]
    if found is None:
        raise ValueError(f"Cargo produced no executable for {target}")
    return found


if __name__ == "__main__":
    print(executable(sys.stdin, sys.argv[1]))
