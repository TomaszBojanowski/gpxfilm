// SPDX-License-Identifier: GPL-3.0-or-later

//! Compiles the interface files and the icon into the resources that the
//! program includes, so that `cargo build` alone gives a working one.

fn main() {
    glib_build_tools::compile_resources(
        &["src", "../../data"],
        "src/gpxfilm.gresource.xml",
        "gpxfilm.gresource",
    );
}
