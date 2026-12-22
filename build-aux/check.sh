#!/bin/sh
# SPDX-License-Identifier: GPL-3.0-or-later
#
# Every check of the repository in one command: formatting, clippy on the
# debug and the release build with -D warnings, the tests, the checks of
# the source tree (tests/*.py), unused dependencies (cargo machete), the
# licences and advisories of the dependencies (cargo deny) and shellcheck
# on the scripts. With --quick, for a hook before each commit: formatting,
# clippy on the debug build, the tests and the checks of the source tree,
# which take seconds. A missing tool fails the check that needs it.
#
# Before a push, after this: build-aux/ci-lokalnie.sh three times in a
# row, each green, the steps of CI on a computer as slow as its own.
#
# The test of smoothness is stricter here than in CI: see SMOOTHNESS_WHOLE
# in tests/smoothness.sh.
#
# The tests need ffmpeg and ffprobe with libx264 on the PATH.
#
# Usage: build-aux/check.sh [--quick]
set -eu
cd "$(dirname "$0")/.."

quick=
case "${1:-}" in
    --quick) quick=1 ;;
    "") ;;
    *)
        echo "usage: $0 [--quick]"
        exit 2
        ;;
esac

step() {
    printf '\n== %s\n' "$1"
}

step "Formatting"
cargo fmt --check

step "Clippy, debug"
cargo clippy --all-targets -- -D warnings

if [ -n "$quick" ]; then
    step "Tests"
    cargo test
    step "Checks of the source tree"
    # The same as meson test runs, from its list.
    for check in $(sed -n "s/^foreach check : \[\(.*\)\]$/\1/p" meson.build | tr -d "',"); do
        python3 -I "tests/$check.py" "$PWD"
    done
    tests/translations.sh po
    exit 0
fi

step "Clippy, release"
cargo clippy --release --all-targets -- -D warnings

if [ ! -d build/meson-info ]; then
    step "Setting up build/"
    meson setup build -Dprofile=development
fi

step "Tests"
# This computer has cores enough: the window may not wait for one either.
SMOOTHNESS_WHOLE=1 meson test -C build --print-errorlogs

step "Unused dependencies"
cargo machete

step "Licences and advisories of the dependencies"
cargo deny check

step "Scripts"
shellcheck -S warning build-aux/*.sh build-aux/flatpak/*.sh crates/engine/tests/ffmpeg/*.sh tests/*.sh
