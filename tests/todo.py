#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-or-later
#
# No TODO, FIXME or XXX: work left for later is an issue, not a note in
# the code. The documents, the test data and this file are not read.
#
# Usage: todo.py SOURCE_ROOT

import pathlib
import re
import subprocess
import sys

NOT_READ = ("docs/", "tests/fixtures/", "tests/todo.py", "Cargo.lock", "LICENSE")
NOTE = re.compile(r"\b(?:TODO|FIXME|XXX)\b")


def main():
    root = pathlib.Path(sys.argv[1])
    files = subprocess.run(
        ["git", "ls-files", "--cached", "--others", "--exclude-standard"],
        cwd=root, capture_output=True, text=True, check=True,
    ).stdout.split("\n")
    problems = []
    for rel in filter(None, files):
        path = root / rel
        if rel.startswith(NOT_READ) or not path.is_file():
            continue
        try:
            lines = path.read_text(encoding="utf-8").splitlines()
        except UnicodeDecodeError:
            continue  # a picture
        for number, line in enumerate(lines, 1):
            found = NOTE.search(line)
            if found:
                problems.append(f"{rel}:{number}: {found.group()}")

    for problem in problems:
        print(problem)
    if problems:
        return 1
    print("no note of work left in the code")
    return 0


if __name__ == "__main__":
    sys.exit(main())
