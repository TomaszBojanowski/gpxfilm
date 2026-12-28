#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-or-later
#
# The repository has the text of its licence, and every source file names
# its licence in an SPDX line among its first three lines. Documents
# (Markdown, pictures), the test data, the data built into the engine (its
# SOURCES.md names the licences), JSON files, which cannot hold a
# comment, Cargo.lock and the licence itself have none.
#
# Usage: spdx.py SOURCE_ROOT

import fnmatch
import pathlib
import re
import subprocess
import sys

WITHOUT = ["*.md", "*.png", "*.ico", "*.json", "*.webp", "*.mp4", "website/CNAME", "tests/fixtures/*", "crates/engine/data/*", "Cargo.lock", "LICENSE"]
LICENCE = "GPL-3.0-or-later"
# Catalogs of software may use the texts of the metainfo freely.
METAINFO = ("*.metainfo.xml.in", "CC0-1.0")
SPDX = re.compile(r"SPDX-License-Identifier: ([\w.+-]+)")


def main():
    root = pathlib.Path(sys.argv[1])
    problems = []
    if not (root / "LICENSE").is_file():
        problems.append("LICENSE is missing")
    files = subprocess.run(
        ["git", "ls-files", "--cached", "--others", "--exclude-standard"],
        cwd=root, capture_output=True, text=True, check=True,
    ).stdout.split("\n")
    for rel in filter(None, files):
        path = root / rel
        if any(fnmatch.fnmatch(rel, pattern) for pattern in WITHOUT) or not path.is_file():
            continue
        head = "\n".join(path.read_text(errors="replace").splitlines()[:3])
        found = SPDX.search(head)
        if not found:
            problems.append(f"{rel}: no SPDX line among the first three lines")
        licence = METAINFO[1] if fnmatch.fnmatch(rel, METAINFO[0]) else LICENCE
        if found and found.group(1) != licence:
            problems.append(f"{rel}: {found.group(1)}, not {licence}")

    for problem in problems:
        print(problem)
    if problems:
        return 1
    print("every source file names its licence")
    return 0


if __name__ == "__main__":
    sys.exit(main())
