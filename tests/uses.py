#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-or-later
#
# Nothing of the window is there without a use: the code reads every key of
# the settings, uses every .ui file of the resources, and every action has
# a menu item, a widget, a shortcut or a place in the code that calls it.
#
# Usage: uses.py SOURCE_ROOT

import pathlib
import re
import sys

# libadwaita loads it by its name.
LOADED_BY_LIBADWAITA = "shortcuts-dialog.ui"


def main():
    root = pathlib.Path(sys.argv[1])
    app = root / "crates" / "app" / "src"
    # The tour is no use.
    code = "\n".join(
        path.read_text(encoding="utf-8")
        for path in sorted(app.rglob("*.rs"))
        if "tour" not in path.relative_to(app).as_posix()
    )
    ui = "\n".join(path.read_text(encoding="utf-8") for path in sorted(app.rglob("*.ui")))
    problems = []

    for schema in (root / "data").glob("*.gschema.xml"):
        for key in re.findall(r"<key name=\"([^\"]+)\"", schema.read_text(encoding="utf-8")):
            if f'"{key}"' not in code:
                problems.append(f"nothing reads the settings key {key}")

    resources = (app / "gpxfilm.gresource.xml").read_text(encoding="utf-8")
    for name in re.findall(r">([\w-]+\.ui)</file>", resources):
        if name != LOADED_BY_LIBADWAITA and f'/{name}"' not in code:
            problems.append(f"nothing uses {name}")

    window_actions = re.findall(r"install_action(?:_async)?\(\s*\"(win\.[a-z-]+)\"", code)
    app_actions = re.findall(r"ActionEntry::builder\(\s*\"([a-z-]+)\"", code)
    for action in window_actions + [f"app.{name}" for name in app_actions]:
        # Where a window action is installed it is named once.
        in_code = code.count(f'"{action}"') - window_actions.count(action)
        if not in_code and f">{action}</" not in ui:
            problems.append(f"nothing calls the action {action}")

    for problem in problems:
        print(problem)
    if problems:
        return 1
    print("every settings key, .ui file and action is used")
    return 0


if __name__ == "__main__":
    sys.exit(main())
