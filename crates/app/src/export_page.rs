// SPDX-License-Identifier: GPL-3.0-or-later

//! The film while it is encoded, and what can be done with it then.

use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, Instant};

use adw::prelude::*;
use adw::subclass::prelude::*;
use gettextrs::{gettext, ngettext};
use gpxfilm_engine::{Error, Event, Progress, Scene, Stage};
use gtk::{gdk, gio, glib};

use crate::choose::{self, shown_path};
use crate::film_job::{Export, Film, Heard, Order, Told};
use crate::notice_text;
use crate::sentences::with_unit;
use crate::work_area::show_error;

// The time left is told after this long; before, it would jump.
const LEARN_PACE: Duration = Duration::from_secs(2);
const MINUTE_S: f64 = 60.0;

mod imp {
    use std::cell::{Cell, OnceCell, RefCell};
    use std::path::PathBuf;
    use std::rc::Rc;
    use std::sync::Arc;
    use std::time::Instant;

    use adw::subclass::prelude::*;
    use gpxfilm_engine::Scene;
    use gtk::{TemplateChild, glib};

    use crate::film_job::Orders;

    #[derive(Default, gtk::CompositeTemplate)]
    #[template(resource = "/me/bojanowski/Gpxfilm/export-page.ui")]
    pub(crate) struct ExportPage {
        #[template_child]
        pub(super) title: TemplateChild<adw::WindowTitle>,
        #[template_child]
        pub(super) stop_button: TemplateChild<gtk::Button>,
        #[template_child]
        pub(super) states: TemplateChild<gtk::Stack>,
        #[template_child]
        pub(super) picture: TemplateChild<gtk::Picture>,
        #[template_child]
        pub(super) doing_label: TemplateChild<gtk::Label>,
        #[template_child]
        pub(super) count_label: TemplateChild<gtk::Label>,
        #[template_child]
        pub(super) progress_bar: TemplateChild<gtk::ProgressBar>,
        #[template_child]
        pub(super) stages: TemplateChild<adw::WrapBox>,
        #[template_child]
        pub(super) done_page: TemplateChild<adw::StatusPage>,

        pub(super) exporting: Rc<Orders>,
        pub(super) frames: Rc<Orders>,
        pub(super) working: Cell<bool>,
        pub(super) drawing: Cell<bool>,
        // The scene of the preview: the same film, in a size fast to draw.
        pub(super) scene: RefCell<Option<Arc<Scene>>>,
        pub(super) output: RefCell<PathBuf>,
        // The number of the stage under way and the marks of all of them.
        pub(super) stage: Cell<usize>,
        pub(super) marks: RefCell<Vec<(gtk::Image, gtk::Label)>>,
        // When the first frame was given.
        pub(super) encoding_since: Cell<Option<Instant>>,
        // What keeps the computer awake meanwhile.
        pub(super) awake: Cell<Option<u32>>,
        pub(super) ended: OnceCell<Box<dyn Fn()>>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for ExportPage {
        const NAME: &'static str = "GpxfilmExportPage";
        type Type = super::ExportPage;
        type ParentType = adw::Bin;

        fn class_init(class: &mut Self::Class) {
            class.bind_template();
            class.bind_template_instance_callbacks();
        }

        fn instance_init(object: &glib::subclass::InitializingObject<Self>) {
            object.init_template();
        }
    }

    impl ObjectImpl for ExportPage {}
    impl WidgetImpl for ExportPage {}
    impl BinImpl for ExportPage {}
}

glib::wrapper! {
    pub(crate) struct ExportPage(ObjectSubclass<imp::ExportPage>)
        @extends adw::Bin, gtk::Widget,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

#[gtk::template_callbacks]
impl ExportPage {
    /// Calls `ended` when an export is over: done, failed or stopped.
    pub(crate) fn connect_ended(&self, ended: impl Fn() + 'static) {
        if self.imp().ended.set(Box::new(ended)).is_err() {
            unreachable!("the window connects once");
        }
    }

    #[cfg(debug_assertions)]
    pub(crate) fn is_encoding(&self) -> bool {
        self.is_working() && self.imp().encoding_since.get().is_some()
    }

    pub(crate) fn is_working(&self) -> bool {
        self.imp().working.get()
    }

    /// Makes the file of a film; `scene` is that of its preview.
    pub(crate) fn start(&self, film: Film, export: Export, scene: Arc<Scene>) {
        let imp = self.imp();
        imp.output.replace(export.output.clone());
        let name = file_name(&export.output);
        imp.title.set_title(&gettext("Exporting the Film"));
        imp.title.set_subtitle(&name);
        imp.stop_button.set_visible(true);
        imp.stop_button.set_sensitive(true);
        imp.states.set_visible_child_name("working");
        imp.working.set(true);
        imp.encoding_since.set(None);
        imp.scene.replace(Some(scene));
        imp.picture.set_paintable(gdk::Paintable::NONE);
        self.show_stages(film.settings.intro);
        self.show_frame(0.0);
        self.keep_awake();

        imp.doing_label.set_label(&gettext("Reading the file"));
        imp.count_label.set_label("");
        imp.progress_bar.set_fraction(0.0);
        let page = self.downgrade();
        imp.exporting
            .start(Order::Export(film, export), move |heard| {
                if let Some(page) = page.upgrade() {
                    page.hear(heard);
                }
            });
    }

    /// Asks the engine to stop; the page tells when it has.
    #[template_callback]
    pub(crate) fn stop(&self) {
        self.imp().stop_button.set_sensitive(false);
        self.imp().exporting.stop();
    }

    fn hear(&self, heard: Heard) {
        match heard {
            Ok(Told::Event(Event::Progress(progress))) => self.show_progress(&progress),
            Ok(Told::Exported) => {
                self.show_done();
                self.end();
            }
            Ok(_) => {}
            Err(error) => {
                self.end();
                self.show_film();
                if !matches!(error, Error::Cancelled) {
                    show_error(self, &gettext("The Film Could Not Be Exported"), &error);
                }
            }
        }
    }

    fn show_film(&self) {
        let went = self.activate_action("win.show-film", None);
        went.expect("the page is in the window that has the action");
    }

    fn end(&self) {
        let imp = self.imp();
        imp.working.set(false);
        if let (Some(awake), Some(app)) = (imp.awake.take(), app()) {
            app.uninhibit(awake);
        }
        if let Some(ended) = imp.ended.get() {
            ended();
        }
    }

    fn keep_awake(&self) {
        let window = self.root().and_downcast::<gtk::Window>();
        let what = gtk::ApplicationInhibitFlags::SUSPEND | gtk::ApplicationInhibitFlags::LOGOUT;
        let why = gettext("A film is being exported");
        let awake = app().map(|app| app.inhibit(window.as_ref(), what, Some(&why)));
        // 0 where the system knows no such thing.
        self.imp().awake.set(awake.filter(|awake| *awake != 0));
    }

    // The parts of the work, in their order.
    fn show_stages(&self, with_intro: bool) {
        let imp = self.imp();
        imp.stages.remove_all();
        let names = [
            gettext("Route"),
            gettext("Map"),
            gettext("Intro"),
            gettext("Encoding"),
            gettext("Saving"),
        ];
        let marks = names.iter().enumerate().map(|(at, name)| {
            let done = gtk::Image::from_icon_name("object-select-symbolic");
            let label = gtk::Label::new(Some(name));
            let mark = gtk::Box::new(gtk::Orientation::Horizontal, 6);
            mark.append(&done);
            mark.append(&label);
            mark.set_visible(at != INTRO || with_intro);
            imp.stages.append(&mark);
            (done, label)
        });
        let marks = marks.collect();
        imp.marks.replace(marks);
        self.reach_stage(0);
    }

    fn reach_stage(&self, stage: usize) {
        self.imp().stage.set(stage);
        for (at, (done, label)) in self.imp().marks.borrow().iter().enumerate() {
            done.set_visible(at < stage);
            let class = if at == stage { "heading" } else { "dimmed" };
            label.set_css_classes(&[class]);
        }
    }

    fn show_progress(&self, progress: &Progress) {
        let imp = self.imp();
        let stage = match progress.stage {
            Stage::Terrain | Stage::MapFeatures | Stage::MapTiles | Stage::Background => 1,
            Stage::Intro => INTRO,
            Stage::Frames => 3,
            Stage::Saving => 4,
        };
        // The questions about the region of the intro come after the map.
        if stage > imp.stage.get() {
            self.reach_stage(stage);
        }
        imp.doing_label.set_label(&notice_text::progress(progress));
        let share = f64::from(progress.done) / f64::from(progress.total.max(1));
        imp.progress_bar.set_fraction(share);
        if progress.stage != Stage::Frames {
            imp.count_label.set_label("");
            return;
        }
        let since = imp.encoding_since.get().unwrap_or_else(Instant::now);
        imp.encoding_since.set(Some(since));
        let count = gettext("frame {n} of {total}");
        let count = count.replace("{n}", &progress.done.to_string());
        let mut count = count.replace("{total}", &progress.total.to_string());
        if since.elapsed() > LEARN_PACE {
            let left_s = since.elapsed().as_secs_f64() * (1.0 - share) / share;
            count = format!("{count} · {}", time_left(left_s));
        }
        imp.count_label.set_label(&count);
        self.show_frame(share);
    }

    // The frame at a share of the film, unless one is being drawn.
    fn show_frame(&self, share: f64) {
        let imp = self.imp();
        let Some(scene) = imp.scene.borrow().clone() else {
            return;
        };
        if imp.drawing.replace(true) {
            return;
        }
        let at_s = share * scene.duration_s();
        let page = self.downgrade();
        imp.frames
            .start(Order::Frame { scene, at_s }, move |heard| {
                let Some(page) = page.upgrade() else {
                    return;
                };
                page.imp().drawing.set(false);
                if let Ok(Told::Frame(frame)) = heard {
                    page.imp().picture.set_paintable(Some(&frame));
                }
            });
    }

    fn show_done(&self) {
        let imp = self.imp();
        let output = imp.output.borrow();
        let size = std::fs::metadata(&*output).map_or(0, |file| file.len());
        let size = with_unit(size as f64 / 1e6, 1, "MB");
        let about = format!("{} · {size}", shown_path(&output));
        imp.done_page
            .set_description(Some(&glib::markup_escape_text(&about)));
        imp.title.set_title("");
        imp.title.set_subtitle("");
        imp.stop_button.set_visible(false);
        imp.states.set_visible_child_name("done");
        let is_seen = self
            .root()
            .and_downcast::<gtk::Window>()
            .is_some_and(|window| window.is_active());
        if let Some(app) = app().filter(|_| !is_seen) {
            let notification = gio::Notification::new(&gettext("The film is ready"));
            notification.set_body(Some(&file_name(&output)));
            app.send_notification(Some("exported"), &notification);
        }
    }

    #[template_callback]
    async fn on_play(&self) {
        let output = self.imp().output.borrow().clone();
        self.told_of(choose::launch(self, &output).await);
    }

    #[template_callback]
    async fn on_show(&self) {
        let output = self.imp().output.borrow().clone();
        self.told_of(choose::show_in_folder(self, &output).await);
    }

    fn told_of(&self, launched: Result<(), glib::Error>) {
        if let Err(error) = launched {
            glib::g_message!("gpxfilm", "nothing opened the film: {error}");
            let sentence = gettext("There is no app to open the film with.");
            let dialog = adw::AlertDialog::new(None, Some(&sentence));
            dialog.add_response("close", &gettext("Close"));
            dialog.present(Some(self));
        }
    }
}

// The place of the intro among the stages.
const INTRO: usize = 2;

fn app() -> Option<gtk::Application> {
    gio::Application::default().and_downcast()
}

fn file_name(path: &Path) -> String {
    let name = path.file_name().unwrap_or_default();
    name.to_string_lossy().into_owned()
}

fn time_left(seconds: f64) -> String {
    if seconds < MINUTE_S {
        let seconds = seconds.ceil() as u32;
        let left = ngettext("about {n} s left", "about {n} s left", seconds);
        return left.replace("{n}", &seconds.to_string());
    }
    let minutes = (seconds / MINUTE_S).ceil() as u32;
    let left = ngettext("about {n} min left", "about {n} min left", minutes);
    left.replace("{n}", &minutes.to_string())
}
