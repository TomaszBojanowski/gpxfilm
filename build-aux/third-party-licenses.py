#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-or-later
#
# The table of crates at the end of THIRD-PARTY-LICENSES.md: those in the
# programs on Linux, each with its license as the crate says it. Run it
# again when Cargo.lock changes; with --check it only says whether the
# table is up to date (`meson test`). With --texts FILE it writes the full
# texts of their licenses to FILE instead, each once, under the crates it
# comes with: the Flatpak installs it. Whether a license fits the program
# is checked by `cargo deny`.
#
# Usage: build-aux/third-party-licenses.py [--check | --texts FILE]

import json
import pathlib
import re
import subprocess
import sys

ROOT = pathlib.Path(__file__).resolve().parent.parent
TARGET = "x86_64-unknown-linux-gnu"
TABLE = "| Crate | Version | License |\n|---|---|---|\n"
LICENSE_FILE = re.compile(r"(LICEN[CS]E|COPYING|COPYRIGHT|NOTICE|UNLICENSE)([-._].*)?", re.I)


def crates():
    """The crates that are linked into the programs, sorted by name."""
    metadata = json.loads(
        subprocess.run(
            ["cargo", "metadata", "--offline", "--locked", "--format-version", "1",
             "--filter-platform", TARGET],
            cwd=ROOT, check=True, capture_output=True, text=True,
        ).stdout
    )
    packages = {p["id"]: p for p in metadata["packages"]}
    nodes = {n["id"]: n for n in metadata["resolve"]["nodes"]}
    own = set(metadata["workspace_members"])
    seen, todo = set(), list(own)
    while todo:
        node = todo.pop()
        if node in seen:
            continue
        seen.add(node)
        for dep in nodes[node]["deps"]:
            if any(kind["kind"] is None for kind in dep["dep_kinds"]):
                todo.append(dep["pkg"])
    return sorted((packages[i] for i in seen - own), key=lambda p: (p["name"], p["version"]))


def texts():
    holders, without = {}, []
    for crate in crates():
        name = f"{crate['name']} {crate['version']}"
        folder = pathlib.Path(crate["manifest_path"]).parent
        found = sorted(f for f in folder.iterdir() if f.is_file() and LICENSE_FILE.fullmatch(f.name))
        for file in found:
            text = file.read_text(errors="replace").strip()
            holders.setdefault(text, []).append(f"{name} ({file.name})")
        if not found:
            without.append(f"{name}: {crate['license']}")
    parts = ["The licenses of the crates in gpxfilm, as each crate has them.\n"]
    if without:
        parts.append("Without a file of their license:\n" + "\n".join(without) + "\n")
    for text, names in sorted(holders.items(), key=lambda item: item[1]):
        parts.append("=" * 72 + "\n" + "\n".join(names) + "\n" + "-" * 72 + "\n" + text + "\n")
    return "\n".join(parts)


def main():
    if sys.argv[1:2] == ["--texts"]:
        out = pathlib.Path(sys.argv[2])
        out.parent.mkdir(parents=True, exist_ok=True)
        out.write_text(texts())
        return
    file = ROOT / "THIRD-PARTY-LICENSES.md"
    old = file.read_text()
    rows = "".join(f"| {c['name']} | {c['version']} | {c['license']} |\n" for c in crates())
    new = old[: old.index(TABLE)] + TABLE + rows
    if "--check" not in sys.argv:
        file.write_text(new)
    elif new != old:
        sys.exit(f"{file.name} is not as Cargo.lock: run build-aux/third-party-licenses.py")


if __name__ == "__main__":
    main()
