#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-or-later
#
# No type, function, module or source file of the Rust code has a name made
# with a word that says nothing about what the thing does in the program.
#
# Usage: names.py SOURCE_ROOT

import pathlib
import re
import sys

EMPTY_WORDS = {"manager", "helper", "util", "utils", "handler", "processor", "data", "info"}
NAMED = re.compile(r"\b(?:struct|enum|trait|type|fn|mod|union)\s+(\w+)")
WORD = re.compile(r"[A-Z]+(?![a-z])|[A-Z]?[a-z]+|\d+")


def empty_words(name):
    return sorted({word.lower() for word in WORD.findall(name)} & EMPTY_WORDS)


def main():
    root = pathlib.Path(sys.argv[1])
    problems = []
    for path in sorted((root / "crates").rglob("*.rs")):
        rel = path.relative_to(root)
        if empty_words(path.stem):
            problems.append(f"{rel}: the file name says nothing: {path.stem}")
        for number, line in enumerate(path.read_text(encoding="utf-8").splitlines(), 1):
            for name in NAMED.findall(line.split("//")[0]):
                if empty_words(name):
                    problems.append(f"{rel}:{number}: the name says nothing: {name}")

    for problem in problems:
        print(problem)
    if problems:
        return 1
    print("every name says what the thing does")
    return 0


if __name__ == "__main__":
    sys.exit(main())
