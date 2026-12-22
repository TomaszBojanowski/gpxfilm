// SPDX-License-Identifier: GPL-3.0-or-later

//! Files and folders given to the user by the system: chosen in its dialogs
//! and opened in its apps.

use std::path::{Path, PathBuf};

use gtk::prelude::*;
use gtk::{gio, glib};

/// Endings of the names of files that can be chosen, with the name of the
/// kind.
pub(crate) type Kinds = (String, &'static [&'static str]);

pub(crate) const GPX: &[&str] = &["gpx", "gpx.gz"];

const HOST_PATH: &str = "xattr::document-portal.host-path";

// The tour uses no dialogs and apps of the system: it says what they answer
// next.
#[cfg(debug_assertions)]
mod told {
    use std::cell::RefCell;
    use std::path::PathBuf;

    thread_local! {
        static ANSWER: RefCell<Option<PathBuf>> = const { RefCell::new(None) };
    }

    pub(crate) fn answer_next(path: PathBuf) {
        ANSWER.set(Some(path));
    }

    pub(super) fn answer() -> Option<PathBuf> {
        ANSWER.take()
    }
}
#[cfg(debug_assertions)]
pub(crate) use told::answer_next;

pub(crate) async fn file(
    parent: &impl IsA<gtk::Widget>,
    title: &str,
    kinds: Option<Kinds>,
) -> Option<PathBuf> {
    #[cfg(debug_assertions)]
    if let Some(answer) = told::answer() {
        return Some(answer);
    }
    let dialog = gtk::FileDialog::builder().title(title).modal(true).build();
    if let Some((name, endings)) = kinds {
        let filter = gtk::FileFilter::new();
        filter.set_name(Some(&name));
        for ending in endings {
            filter.add_suffix(ending);
        }
        dialog.set_filters(Some(&gio::ListStore::from_iter([filter])));
    }
    chosen(dialog.open_future(window_of(parent).as_ref()).await)
}

pub(crate) async fn folder(parent: &impl IsA<gtk::Widget>, title: &str) -> Option<PathBuf> {
    #[cfg(debug_assertions)]
    if let Some(answer) = told::answer() {
        return Some(answer);
    }
    let dialog = gtk::FileDialog::builder().title(title).modal(true).build();
    chosen(
        dialog
            .select_folder_future(window_of(parent).as_ref())
            .await,
    )
}

/// Where to save a file, `proposed` at first.
pub(crate) async fn output(
    parent: &impl IsA<gtk::Widget>,
    title: &str,
    proposed: &Path,
) -> Option<PathBuf> {
    #[cfg(debug_assertions)]
    if let Some(answer) = told::answer() {
        return Some(answer);
    }
    let dialog = gtk::FileDialog::builder()
        .title(title)
        .modal(true)
        .initial_file(&gio::File::for_path(proposed))
        .build();
    chosen(dialog.save_future(window_of(parent).as_ref()).await)
}

/// Opens a file with the app the system has for it.
pub(crate) async fn launch(parent: &impl IsA<gtk::Widget>, file: &Path) -> Result<(), glib::Error> {
    #[cfg(debug_assertions)]
    if told::answer().is_some() {
        return Ok(());
    }
    let launcher = gtk::FileLauncher::new(Some(&gio::File::for_path(file)));
    launcher.launch_future(window_of(parent).as_ref()).await
}

/// Opens the folder of a file in Files, with the file selected.
pub(crate) async fn show_in_folder(
    parent: &impl IsA<gtk::Widget>,
    file: &Path,
) -> Result<(), glib::Error> {
    #[cfg(debug_assertions)]
    if told::answer().is_some() {
        return Ok(());
    }
    let launcher = gtk::FileLauncher::new(Some(&gio::File::for_path(file)));
    launcher
        .open_containing_folder_future(window_of(parent).as_ref())
        .await
}

/// A path as people write it, with ~ for the home folder.
pub(crate) fn shown_path(path: &Path) -> String {
    // A file given to an app in a sandbox has a path of its own there. The
    // file system of such files tells the one the user knows.
    let file = gio::File::for_path(path);
    let known = file
        .query_info(
            HOST_PATH,
            gio::FileQueryInfoFlags::NONE,
            gio::Cancellable::NONE,
        )
        .ok()
        .and_then(|about| about.attribute_as_string(HOST_PATH));
    let path = known.as_deref().map_or(path, Path::new);
    match path.strip_prefix(glib::home_dir()) {
        Ok(inside) => format!("~/{}", inside.display()),
        Err(_) => path.display().to_string(),
    }
}

fn window_of(widget: &impl IsA<gtk::Widget>) -> Option<gtk::Window> {
    widget.root().and_downcast()
}

fn chosen(answer: Result<gio::File, glib::Error>) -> Option<PathBuf> {
    match answer {
        Ok(file) => file.path(),
        Err(error) => {
            if !error.matches(gtk::DialogError::Dismissed) {
                glib::g_warning!("gpxfilm", "no file can be chosen: {error}");
            }
            None
        }
    }
}
