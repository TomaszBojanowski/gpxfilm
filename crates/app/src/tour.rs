// SPDX-License-Identifier: GPL-3.0-or-later

//! Debug builds only: a tour that uses the window as a person does and
//! checks what comes of it (tests/tour.sh). `GPXFILM_DEBUG_TOUR` names a
//! folder for its pictures, or is empty for none. Everything that can be clicked and was seen on
//! the way must have been used by the end.

mod steps;

use std::cell::{Cell, RefCell};
use std::collections::BTreeSet;
use std::env;
use std::fs;
use std::io::{self, Write};
use std::path::PathBuf;
use std::time::{Duration, Instant};

use adw::prelude::*;
use gtk::glib;

use crate::window::GpxfilmWindow;

// Around a window on a screen without transparency, where GTK draws a frame
// in place of the shadow; build-aux/zrzuty.sh cuts it off.
const EDGE: i32 = 5;
const LOOK: Duration = Duration::from_millis(20);
// A slow computer with two cores exports the film in half a minute.
const LONGEST_WAIT: Duration = Duration::from_secs(60);
const LONGEST_STOP: Duration = Duration::from_secs(5);
// For the window to be drawn anew; nothing in it is animated.
const SETTLE: Duration = Duration::from_millis(80);

pub(crate) fn start_if_asked(app: &adw::Application, window: &GpxfilmWindow) {
    let Ok(folder) = env::var("GPXFILM_DEBUG_TOUR") else {
        return;
    };
    let tour = Tour {
        window: window.clone(),
        folder: folder.into(),
        seen: RefCell::default(),
        used: RefCell::default(),
        problems: Cell::new(0),
        begun: Instant::now(),
    };
    if let Some(settings) = gtk::Settings::default() {
        settings.set_gtk_enable_animations(false);
    }
    glib::spawn_future_local(glib::clone!(
        #[weak]
        app,
        async move {
            steps::walk(&tour).await;
            steps::leave(&tour).await;
            tour.finish();
            // Ends the app when the export has stopped.
            tour.answer("stop").await;
            glib::timeout_future(LONGEST_STOP).await;
            print("problem: the app did not end");
            app.quit();
        }
    ));
}

// What a picture is about.
#[derive(Clone, Copy, PartialEq, Eq)]
enum About {
    Window,
    Options,
}

struct Tour {
    window: GpxfilmWindow,
    folder: PathBuf,
    // What can be clicked, and what was, by name.
    seen: RefCell<BTreeSet<String>>,
    used: RefCell<BTreeSet<String>>,
    problems: Cell<u32>,
    begun: Instant,
}

impl Tour {
    // Tells how long the tour has gone on.
    fn done(&self, part: &str) {
        print(&format!(
            "{:5.1} s  {part}",
            self.begun.elapsed().as_secs_f64()
        ));
    }

    fn problem(&self, text: &str) {
        self.problems.set(self.problems.get() + 1);
        print(&format!("problem: {text}"));
    }

    fn finish(&self) {
        let used = self.used.borrow();
        for name in self.seen.borrow().difference(&used) {
            self.problem(&format!("nothing used {name}"));
        }
        let (seen, problems) = (self.seen.borrow().len(), self.problems.get());
        print(&format!(
            "tour: {seen} things to click, {problems} problems"
        ));
    }

    // Waits until something holds, and says so when it never does.
    async fn expect(&self, what: &str, holds: impl Fn() -> bool) {
        let start = Instant::now();
        while !holds() {
            if start.elapsed() > LONGEST_WAIT {
                self.problem(&format!("never happened: {what}"));
                return;
            }
            glib::timeout_future(LOOK).await;
        }
        self.look();
    }

    // Notes everything that can be clicked now.
    fn look(&self) {
        let mut seen = self.seen.borrow_mut();
        each_to_click(self.window.upcast_ref(), &mut |_, name| {
            seen.insert(name);
        });
    }

    async fn settle(&self) {
        glib::timeout_future(SETTLE).await;
        self.look();
    }

    fn find(&self, wanted: &str) -> Option<gtk::Widget> {
        let mut found = None;
        each_to_click(self.window.upcast_ref(), &mut |widget, name| {
            if name == wanted && found.is_none() {
                found = Some(widget.clone());
            }
        });
        found
    }

    // Uses one thing as a click or a key would.
    async fn click(&self, name: &str) {
        self.look();
        let Some(widget) = self.find(name) else {
            self.problem(&format!("{name} is not there to click"));
            return;
        };
        if !widget.is_sensitive() {
            self.problem(&format!("{name} cannot be clicked"));
        }
        self.used.borrow_mut().insert(name.to_owned());
        if let Some(row) = widget.downcast_ref::<adw::SwitchRow>() {
            row.set_active(!row.is_active());
        } else if let Some(row) = widget.downcast_ref::<adw::ExpanderRow>() {
            row.set_expanded(!row.is_expanded());
        } else if let Some(button) = widget.downcast_ref::<gtk::Button>() {
            // An activated one waits to look pressed first.
            button.emit_clicked();
        } else {
            widget.activate();
        }
        self.settle().await;
    }

    async fn set_number(&self, name: &str, value: f64) {
        self.change(name, |row: &adw::SpinRow| row.set_value(value));
        self.settle().await;
    }

    async fn choose(&self, name: &str, item: u32) {
        self.change(name, |row: &adw::ComboRow| row.set_selected(item));
        self.settle().await;
    }

    async fn write(&self, name: &str, text: &str) {
        self.change(name, |row: &adw::EntryRow| {
            row.set_text(text);
            if row.shows_apply_button() {
                row.emit_by_name::<()>("apply", &[]);
            }
        });
        self.settle().await;
    }

    async fn answer(&self, response: &str) {
        match self
            .window
            .visible_dialog()
            .and_downcast::<adw::AlertDialog>()
        {
            Some(dialog) => {
                let detail = glib::Quark::from_str(response);
                dialog.emit_by_name_with_details::<()>("response", detail, &[&response]);
                dialog.force_close();
            }
            None => self.problem(&format!("no question to answer with {response}")),
        }
        self.settle().await;
    }

    fn is_question(&self) -> bool {
        let dialog = self.window.visible_dialog();
        dialog.is_some_and(|dialog| dialog.is::<adw::AlertDialog>() && dialog.is_mapped())
    }

    fn close_dialog(&self) {
        match self.window.visible_dialog() {
            Some(dialog) => {
                dialog.close();
                self.used("close_button");
            }
            None => self.problem("there is no dialog to close"),
        }
    }

    // Something used in another way than by a click.
    fn used(&self, name: &str) {
        self.used.borrow_mut().insert(name.to_owned());
    }

    // A file of the tour itself.
    fn file(&self, name: &str, text: &str) -> PathBuf {
        let path = PathBuf::from(env::var("GPXFILM_DEBUG_FILES").unwrap_or_default()).join(name);
        if let Err(error) = fs::write(&path, text) {
            self.problem(&format!("cannot write {name}: {error}"));
        }
        path
    }

    fn change<T: IsA<gtk::Widget>>(&self, name: &str, change: impl FnOnce(&T)) {
        self.look();
        if let Some(widget) = self.find(name).and_downcast::<T>() {
            change(&widget);
            self.used.borrow_mut().insert(name.to_owned());
        } else {
            self.problem(&format!("{name} is not there to change"));
        }
    }

    fn takes_pictures(&self) -> bool {
        !self.folder.as_os_str().is_empty()
    }

    // A picture of the window as it is now, at 1200 and at 360 pixels, in
    // light and in dark, with the edge it has on such a screen; the narrow one with its options when the picture is
    // about them.
    async fn picture(&self, name: &str, about: About) {
        if !self.takes_pictures() {
            return;
        }
        let style = adw::StyleManager::default();
        for (width, height) in [(1200, 800), (360, 720)] {
            self.window
                .set_default_size(width + 2 * EDGE, height + 2 * EDGE);
            self.settle().await;
            // The preview is made anew in the size of its new place.
            let page = self.window.film_page();
            self.expect("the preview fits the window", || !page.is_busy())
                .await;
            let with_sheet = width < 600 && about == About::Options;
            if with_sheet {
                self.toggle_options();
            }
            for (scheme, dark) in [
                (adw::ColorScheme::ForceLight, "light"),
                (adw::ColorScheme::ForceDark, "dark"),
            ] {
                style.set_color_scheme(scheme);
                self.settle().await;
                // A dialog that came just now is drawn a little later.
                for _ in 0..10 {
                    if self.is_drawn() {
                        break;
                    }
                    self.settle().await;
                }
                let file = self.folder.join(format!("{name}-{width}-{dark}.png"));
                if let Err(why) = self.save_picture(&file) {
                    self.problem(&format!("no picture {name}: {why}"));
                }
            }
            if with_sheet {
                self.toggle_options();
            }
        }
        style.set_color_scheme(adw::ColorScheme::ForceLight);
        self.window.set_default_size(1200, 900);
        self.settle().await;
    }

    fn toggle_options(&self) {
        let toggled = WidgetExt::activate_action(&self.window, "win.toggle-options", None);
        if let Err(error) = toggled {
            self.problem(&error.to_string());
        }
    }

    fn is_drawn(&self) -> bool {
        let snapshot = gtk::Snapshot::new();
        gtk::WidgetPaintable::new(Some(&self.window)).snapshot(&snapshot, 1.0, 1.0);
        snapshot.to_node().is_some()
    }

    fn save_picture(&self, file: &std::path::Path) -> Result<(), String> {
        let (width, height) = (self.window.width(), self.window.height());
        let paintable = gtk::WidgetPaintable::new(Some(&self.window));
        let snapshot = gtk::Snapshot::new();
        paintable.snapshot(&snapshot, width.into(), height.into());
        let node = snapshot.to_node().ok_or("nothing is drawn")?;
        let renderer = self.window.renderer().ok_or("no renderer")?;
        let texture = renderer.render_texture(&node, None);
        texture.save_to_png(file).map_err(|error| error.to_string())
    }
}

// Calls `each` with everything on the screen that can be clicked and its
// name: its id in the .ui file, or what it does.
fn each_to_click(widget: &gtk::Widget, each: &mut impl FnMut(&gtk::Widget, String)) {
    // The buttons of the window are not of this app.
    // The row inside an expander row does what that one does.
    let is_inner = widget.buildable_id().as_deref() == Some("action_row");
    if !widget.is_mapped() || widget.is::<gtk::WindowControls>() || is_inner {
        return;
    }
    let is_row = widget
        .downcast_ref::<gtk::ListBoxRow>()
        .is_some_and(|row| row.is_activatable());
    let is_whole = widget.is::<adw::SwitchRow>()
        || widget.is::<adw::ComboRow>()
        || widget.is::<adw::SpinRow>()
        || widget.is::<adw::EntryRow>()
        || widget.is::<adw::ExpanderRow>()
        || widget.is::<adw::ToggleGroup>()
        || widget.is::<gtk::Button>()
        || widget.is::<gtk::MenuButton>()
        || widget.is::<gtk::ColorDialogButton>()
        || widget.is::<gtk::Entry>()
        || widget.is::<gtk::Expander>()
        || widget.is::<gtk::Scale>();
    // The answers to a question are given by their names, not clicked.
    let is_answer = widget.is::<gtk::Button>()
        && widget.widget_name() == widget.type_().name()
        && widget.ancestor(adw::AlertDialog::static_type()).is_some();
    if (is_whole || is_row) && !is_answer {
        each(widget, name_of(widget));
    }
    // What is inside a whole one is a part of it, but for the menu a button
    // opens and the rows inside another one.
    let opens = widget.is::<adw::ExpanderRow>() || widget.is::<gtk::Expander>();
    let mut child = widget.first_child();
    while let Some(inside) = child {
        child = inside.next_sibling();
        if !is_whole || inside.is::<gtk::Popover>() || opens {
            each_to_click(&inside, each);
        }
    }
}

fn name_of(widget: &gtk::Widget) -> String {
    // GTK makes up an id where a template gives none, and one made of a
    // template has the name of its class.
    let id = widget
        .buildable_id()
        .filter(|id| !id.starts_with("___") && id != widget.type_().name());
    if let Some(id) = id {
        return id.into();
    }
    // One made by the code has a name of its own.
    if widget.widget_name() != widget.type_().name() {
        return widget.widget_name().into();
    }
    let actionable = widget.downcast_ref::<gtk::Actionable>();
    if let Some(action) = actionable.and_then(ActionableExt::action_name) {
        return action.into();
    }
    if let Some(label) = widget
        .downcast_ref::<gtk::Button>()
        .and_then(ButtonExt::label)
    {
        return label.into();
    }
    widget.type_().name().to_owned()
}

fn print(line: &str) {
    // The script that reads this fails when a line is missing.
    let _ = writeln!(io::stdout(), "{line}");
}
