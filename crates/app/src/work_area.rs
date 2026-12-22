// SPDX-License-Identifier: GPL-3.0-or-later

//! The work of the engine: what it does now, what the film had to do
//! without, and what it did before.

use adw::prelude::*;
use adw::subclass::prelude::*;
use gettextrs::{gettext, ngettext};
use gpxfilm_engine::{Error, Notice, Progress, Scene, Track};
use gtk::{glib, pango};

use crate::notice_text::{self, Said};
use crate::sentences::{clock, kilometres, with_unit};

mod imp {
    use std::cell::RefCell;

    use adw::subclass::prelude::*;
    use gtk::{TemplateChild, glib};

    #[derive(Default, gtk::CompositeTemplate)]
    #[template(resource = "/me/bojanowski/Gpxfilm/work-area.ui")]
    pub(crate) struct WorkArea {
        #[template_child]
        pub(super) doing_label: TemplateChild<gtk::Label>,
        #[template_child]
        pub(super) progress_bar: TemplateChild<gtk::ProgressBar>,
        #[template_child]
        pub(super) warnings: TemplateChild<gtk::ListBox>,
        #[template_child]
        pub(super) list: TemplateChild<gtk::ScrolledWindow>,
        #[template_child]
        pub(super) events: TemplateChild<gtk::ListBox>,
        // The texts of both lists, each event with its time.
        pub(super) warned: RefCell<Vec<String>>,
        pub(super) told: RefCell<Vec<(String, String)>>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for WorkArea {
        const NAME: &'static str = "GpxfilmWorkArea";
        type Type = super::WorkArea;
        type ParentType = adw::Bin;

        fn class_init(class: &mut Self::Class) {
            class.bind_template();
            class.bind_template_instance_callbacks();
        }

        fn instance_init(object: &glib::subclass::InitializingObject<Self>) {
            object.init_template();
        }
    }

    impl ObjectImpl for WorkArea {}
    impl WidgetImpl for WorkArea {}
    impl BinImpl for WorkArea {}
}

glib::wrapper! {
    pub(crate) struct WorkArea(ObjectSubclass<imp::WorkArea>)
        @extends adw::Bin, gtk::Widget,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

#[gtk::template_callbacks]
impl WorkArea {
    /// The list of what was done.
    pub(crate) fn list(&self) -> gtk::ScrolledWindow {
        self.imp().list.get()
    }

    /// A new film: nothing is known of it yet.
    pub(crate) fn clear(&self) {
        self.imp().events.remove_all();
        self.imp().told.take();
    }

    /// The film is made anew. The warnings are about one making of it.
    pub(crate) fn begin(&self) {
        let imp = self.imp();
        imp.warnings.remove_all();
        imp.warnings.set_visible(false);
        imp.warned.take();
        self.show_doing(&gettext("Reading the file"), 0.0);
    }

    pub(crate) fn show_progress(&self, progress: &Progress) {
        let share = f64::from(progress.done) / f64::from(progress.total.max(1));
        self.show_doing(&notice_text::progress(progress), share);
    }

    fn show_doing(&self, doing: &str, share: f64) {
        let imp = self.imp();
        imp.doing_label.set_label(doing);
        imp.progress_bar.set_fraction(share);
        imp.progress_bar.set_visible(true);
    }

    pub(crate) fn tell_notice(&self, notice: &Notice) {
        let Said { text, is_warning } = notice_text::notice(notice);
        if is_warning {
            self.warn(&text);
        } else {
            self.tell(text);
        }
    }

    pub(crate) fn tell_track(&self, track: &Track) {
        let points = track.point_count();
        let read = ngettext(
            "Read the route: {n} point, {distance}",
            "Read the route: {n} points, {distance}",
            points as u32,
        );
        let read = read.replace("{n}", &points.to_string());
        self.tell(read.replace("{distance}", &kilometres(track.distance_m())));
    }

    /// The scene is there: what the film has in it.
    pub(crate) fn show_done(&self, scene: &Scene, track: &Track) {
        let (stops, photos) = (scene.stop_count(), scene.photo_count());
        let counted = |text: String, count: usize| text.replace("{n}", &count.to_string());
        let mut parts = vec![
            clock(scene.duration_s()),
            kilometres(track.distance_m()),
            with_unit(scene.ascent_m(), 0, "m"),
        ];
        if stops > 0 {
            parts.push(counted(
                ngettext("{n} stop", "{n} stops", stops as u32),
                stops,
            ));
        }
        if photos > 0 {
            let text = ngettext("{n} photo", "{n} photos", photos as u32);
            parts.push(counted(text, photos));
            let of = scene.photo_files();
            let matched = ngettext(
                "Matched {n} photo of {total}",
                "Matched {n} photos of {total}",
                photos as u32,
            );
            self.tell(counted(matched, photos).replace("{total}", &of.to_string()));
        }
        let ready = gettext("The film is ready: {what}").replace("{what}", &parts.join(", "));
        self.imp().doing_label.set_label(&ready);
        self.imp().progress_bar.set_visible(false);
    }

    pub(crate) fn show_failed(&self) {
        let failed = gettext("The film could not be prepared");
        self.imp().doing_label.set_label(&failed);
        self.imp().progress_bar.set_visible(false);
    }

    fn warn(&self, text: &str) {
        let imp = self.imp();
        let mut warned = imp.warned.borrow_mut();
        if warned.iter().any(|known| known == text) {
            return;
        }
        warned.push(text.to_owned());
        let row = adw::ActionRow::builder()
            .title(glib::markup_escape_text(text))
            .build();
        row.add_prefix(&gtk::Image::from_icon_name("dialog-warning-symbolic"));
        imp.warnings.append(&row);
        imp.warnings.set_visible(true);
    }

    // Each change of an option makes the film anew, and most of what the
    // engine tells is then the same.
    fn tell(&self, text: String) {
        let imp = self.imp();
        let mut told = imp.told.borrow_mut();
        if told.iter().any(|(known, _)| *known == text) {
            return;
        }
        let time = glib::DateTime::now_local().and_then(|now| now.format("%H:%M"));
        let time = time.map(String::from).unwrap_or_default();
        let sentence = gtk::Label::builder()
            .label(&text)
            .xalign(0.0)
            .hexpand(true)
            .wrap(true)
            .wrap_mode(pango::WrapMode::WordChar)
            .build();
        let at = gtk::Label::builder()
            .label(&time)
            .css_classes(["numeric", "dimmed"])
            .valign(gtk::Align::Start)
            .build();
        let line = gtk::Box::builder()
            .spacing(12)
            .margin_start(10)
            .margin_end(10)
            .margin_top(4)
            .margin_bottom(4)
            .build();
        line.append(&sentence);
        line.append(&at);
        let row = gtk::ListBoxRow::builder()
            .child(&line)
            .activatable(false)
            .build();
        imp.events.append(&row);
        told.push((text, time));
    }

    /// Everything the area says, to paste into a report of a problem.
    pub(crate) fn text(&self) -> String {
        let imp = self.imp();
        let mut lines = vec![imp.doing_label.label().to_string()];
        lines.extend(imp.warned.borrow().iter().cloned());
        let told = imp.told.borrow();
        lines.extend(told.iter().map(|(text, time)| format!("{time} {text}")));
        lines.join("\n")
    }

    #[template_callback]
    fn on_copy(&self) {
        self.clipboard().set_text(&self.text());
    }
}

/// Tells of an error that ended the work: a sentence, and what the engine
/// said for a report of the problem.
pub(crate) fn show_error(parent: &impl IsA<gtk::Widget>, heading: &str, error: &Error) {
    let mut details = error.to_string();
    let mut cause = std::error::Error::source(error);
    while let Some(deeper) = cause {
        details = format!("{details}\n{deeper}");
        cause = deeper.source();
    }
    let text = gtk::Label::builder()
        .label(&details)
        .wrap(true)
        .wrap_mode(pango::WrapMode::WordChar)
        .selectable(true)
        .xalign(0.0)
        .css_classes(["monospace", "caption"])
        .build();
    let copy = gtk::Button::builder()
        .name("copy_details")
        .label(gettext("Copy"))
        .halign(gtk::Align::Start)
        .build();
    copy.connect_clicked(move |copy| copy.clipboard().set_text(&details));
    let content = gtk::Box::new(gtk::Orientation::Vertical, 6);
    content.append(&text);
    content.append(&copy);
    let more = gtk::Expander::builder()
        .name("error_details")
        .label(gettext("Details"))
        .child(&content)
        .build();
    let dialog = adw::AlertDialog::new(Some(heading), Some(&notice_text::error(error)));
    dialog.set_extra_child(Some(&more));
    dialog.add_response("close", &gettext("Close"));
    dialog.present(Some(parent));
}
