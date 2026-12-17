"""Write promo/preview/raw/manifest.json: SHA-256 of every raw take and the stage build.

Usage: python promo/preview/tools/manifest.py [RAW_DIR]
"""

import hashlib
import json
import pathlib
import subprocess
import sys

KINDS = (".mkv", ".jsonl", ".phitpup.log", ".ffmpeg.log")


def sha(path: pathlib.Path) -> str:
    h = hashlib.sha256()
    with path.open("rb") as f:
        for block in iter(lambda: f.read(1 << 20), b""):
            h.update(block)
    return h.hexdigest()


def main() -> int:
    raw = pathlib.Path(sys.argv[1] if len(sys.argv) > 1 else "promo/preview/raw")
    stage = {}
    for line in (raw / "stage-bin.sha256").read_text(encoding="utf-8-sig").splitlines():
        if line.strip():
            digest, name = line.split(maxsplit=1)
            stage[name.strip()] = digest.lower()
    commit = subprocess.run(["git", "rev-parse", "v0.4.13^{commit}"], capture_output=True, text=True).stdout.strip()
    takes = []
    for log in sorted(raw.glob("*.jsonl")):
        name = log.name[: -len(".jsonl")]
        files = {}
        for kind in KINDS:
            f = raw / f"{name}{kind}"
            if f.exists():
                files[f.name] = sha(f)
        takes.append({"name": name, "files": files})
    manifest = {"version": "0.4.13", "commit": commit, "stage_bin": stage, "takes": takes}
    (raw / "manifest.json").write_text(json.dumps(manifest, ensure_ascii=False, indent=1), encoding="utf-8")
    print(f"manifest: {len(takes)} takes")
    return 0


if __name__ == "__main__":
    sys.exit(main())
