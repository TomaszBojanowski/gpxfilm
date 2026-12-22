#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-or-later
#
# The look of the window comes from GTK and libadwaita alone: there is no
# style sheet, and every style class in the code or in a .ui file is one of
# theirs.
#
# Usage: look.py SOURCE_ROOT

import pathlib
import re
import sys

# A class joins the list only when it is in the style sheet of libadwaita.
TOOLKIT_CLASSES = {
    "boxed-list", "caption", "card", "destructive-action", "devel", "dimmed", "error", "flat",
    "heading", "monospace", "navigation-sidebar", "numeric", "pill", "suggested-action",
    "title-1", "title-2", "title-3", "title-4", "toolbar", "warning",
}
IN_CODE = re.compile(r"css_classes\(\s*&?\[([^\]]*)\]|_css_class\(\s*(\"[^\"]+\")")
IN_UI = re.compile(r"<class name=\"([^\"]+)\"")


def main():
    app = pathlib.Path(sys.argv[1]) / "crates" / "app"
    problems = [f"{path.name}: a style sheet" for path in app.rglob("*.css")]
    for path in sorted(app.rglob("*.rs")):
        text = path.read_text(encoding="utf-8")
        if "CssProvider" in text:
            problems.append(f"{path.name}: a style sheet in the code")
        for several, one in IN_CODE.findall(text):
            for name in re.findall(r"\"([^\"]+)\"", several or one):
                if name not in TOOLKIT_CLASSES:
                    problems.append(f"{path.name}: the class {name} is not of libadwaita")
    for path in sorted(app.rglob("*.ui")):
        for name in IN_UI.findall(path.read_text(encoding="utf-8")):
            if name not in TOOLKIT_CLASSES:
                problems.append(f"{path.name}: the class {name} is not of libadwaita")

    for problem in problems:
        print(problem)
    if problems:
        return 1
    print("the look comes from GTK and libadwaita alone")
    return 0


if __name__ == "__main__":
    sys.exit(main())
