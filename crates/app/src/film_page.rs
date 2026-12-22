// SPDX-License-Identifier: GPL-3.0-or-later

//! The film being made: its preview, the slider of its time and the work of
//! the engine.

use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use adw::prelude::*;
use adw::subclass::prelude::*;
use gettextrs::gettext;
use gpxfilm_engine::{Error, Event, FrameSize, Halt, Notice, Scene, Settings, Track, TrackOptions};
use gtk::{gdk, gio, glib};

use crate::config::cache_folder;
use crate::export_dialog::Length;
use crate::film_job::{Film, Heard, Order, Told};
use crate::new_film;
use crate::recent::Recent;
use crate::sentences::{about_track, clock, start_of};
use crate::work_area::show_error;

// The widths of the preview. A few fixed ones, so that windows of about the
// same size are served by the same maps.
const PREVIEW_WIDTHS: [u32; 4] = [640, 960, 1280, 1920];
const FPS: u32 = 60;
// An option is shown when nothing more changes for this long.
const CHANGE_PAUSE: Duration = Duration::from_millis(300);
// The slider first stands on the whole route, this long before what comes
// after it.
const BEFORE_END_S: f64 = 0.1;

// The smallest preview that fills this many pixels of the screen, or the
// largest one.
fn preview_size(pixels: f64) -> FrameSize {
    let fills = |width: &u32| f64::from(*width) >= pixels;
    let [.., largest] = PREVIEW_WIDTHS;
    let width = PREVIEW_WIDTHS.into_iter().find(fills).unwrap_or(largest);
    FrameSize {
        width,
        height: width * 9 / 16,
    }
}

// The list of what was done in a low window, such as a phone on its side.
const LOW_LIST_HEIGHT: i32 = 48;

mod imp {
    use std::cell::{Cell, RefCell};
    use std::rc::Rc;
    use std::sync::Arc;
    use std::time::Instant;

    use adw::subclass::prelude::*;
    use gpxfilm_engine::{FrameSize, Scene, Track};
    use gtk::prelude::*;
    use gtk::{TemplateChild, gio, glib};

    use super::LOW_LIST_HEIGHT;
    use crate::film_job::{Film, Orders};
    use crate::options_panel::OptionsPanel;
    use crate::work_area::WorkArea;

    #[derive(Default, gtk::CompositeTemplate)]
    #[template(resource = "/me/bojanowski/Gpxfilm/film-page.ui")]
    pub(crate) struct FilmPage {
        #[template_child]
        pub(super) narrow: TemplateChild<adw::Breakpoint>,
        #[template_child]
        pub(super) low: TemplateChild<adw::Breakpoint>,
        #[template_child]
        pub(super) narrow_section: TemplateChild<gio::Menu>,
        #[template_child]
        pub(super) layouts: TemplateChild<adw::MultiLayoutView>,
        #[template_child]
        pub(super) split_view: TemplateChild<adw::OverlaySplitView>,
        #[template_child]
        pub(super) bottom_sheet: TemplateChild<adw::BottomSheet>,
        #[template_child]
        pub(super) panel: TemplateChild<OptionsPanel>,
        #[template_child]
        pub(super) work_area: TemplateChild<WorkArea>,
        #[template_child]
        pub(super) intro_note: TemplateChild<gtk::Label>,
        #[template_child]
        pub(super) header_bar: TemplateChild<adw::HeaderBar>,
        #[template_child]
        pub(super) title: TemplateChild<adw::WindowTitle>,
        #[template_child]
        pub(super) menu_button: TemplateChild<gtk::MenuButton>,
        #[template_child]
        pub(super) picture: TemplateChild<gtk::Picture>,
        #[template_child]
        pub(super) play_button: TemplateChild<gtk::Button>,
        #[template_child]
        pub(super) play_icon: TemplateChild<gtk::Image>,
        #[template_child]
        pub(super) time_scale: TemplateChild<gtk::Scale>,
        #[template_child]
        pub(super) time_label: TemplateChild<gtk::Label>,

        pub(super) film: RefCell<Option<Film>>,
        // The size of the scene last asked for; none until the film has a
        // place in the window.
        pub(super) size: Cell<Option<FrameSize>>,
        pub(super) track: RefCell<Option<Arc<Track>>>,
        pub(super) scene: RefCell<Option<Arc<Scene>>>,
        pub(super) preparing: Rc<Orders>,
        pub(super) frames: Rc<Orders>,
        // Whether the engine works on the scene.
        pub(super) working: Cell<bool>,
        // Whether a frame is being drawn, and the time of the next one to
        // draw after it.
        pub(super) drawing: Cell<bool>,
        pub(super) wanted_s: Cell<Option<f64>>,
        // The slider stays at the end of the route until someone moves it.
        pub(super) moved: Cell<bool>,
        // The change of the options waiting to be shown, and the name of the
        // moment to show then.
        pub(super) waiting: RefCell<Option<glib::SourceId>>,
        pub(super) moment: RefCell<String>,
        // When the film started to play, as if from its beginning.
        pub(super) playing: Cell<Option<Instant>>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for FilmPage {
        const NAME: &'static str = "GpxfilmFilmPage";
        type Type = super::FilmPage;
        type ParentType = adw::Bin;

        fn class_init(class: &mut Self::Class) {
            OptionsPanel::ensure_type();
            WorkArea::ensure_type();
            class.bind_template();
            class.bind_template_instance_callbacks();
        }

        fn instance_init(object: &glib::subclass::InitializingObject<Self>) {
            object.init_template();
        }
    }

    impl ObjectImpl for FilmPage {
        fn constructed(&self) {
            self.parent_constructed();
            self.obj().hear_panel();
            // A narrow window keeps the button that closes it, on the side
            // where the system has it, and gives the room to the title.
            let layout = gtk::Settings::default()
                .and_then(|settings| settings.gtk_decoration_layout())
                .unwrap_or_default();
            let layout = layout.replace("minimize", "").replace("maximize", "");
            let layout = layout.to_value();
            self.narrow
                .add_setter(&*self.header_bar, "decoration-layout", Some(&layout));
            let list = self.work_area.list();
            let height = LOW_LIST_HEIGHT.to_value();
            self.low
                .add_setter(&list, "min-content-height", Some(&height));
        }
    }
    impl WidgetImpl for FilmPage {}
    impl BinImpl for FilmPage {}
}

glib::wrapper! {
    pub(crate) struct FilmPage(ObjectSubclass<imp::FilmPage>)
        @extends adw::Bin, gtk::Widget,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

#[gtk::template_callbacks]
impl FilmPage {
    pub(crate) fn set_menu(&self, menu: &gio::MenuModel) {
        let imp = self.imp();
        imp.menu_button.set_menu_model(Some(menu));
        let narrow = gio::Menu::new();
        narrow.append_section(None, &*imp.narrow_section);
        narrow.append_section(None, menu);
        let narrow = narrow.to_value();
        imp.narrow
            .add_setter(&*imp.menu_button, "menu-model", Some(&narrow));
    }

    /// Starts a new film of a file.
    pub(crate) fn open(&self, gpx: PathBuf) {
        let imp = self.imp();
        self.stop_playing();
        self.set_ready(false);
        imp.track.take();
        imp.scene.take();
        imp.moved.set(false);
        imp.picture.set_paintable(gdk::Paintable::NONE);
        imp.title.set_title("");
        imp.title.set_subtitle("");
        imp.size.set(None);
        let settings = new_film::settings(Settings::default().size, FPS);
        imp.work_area.clear();
        imp.panel.fill(&settings, &new_film::own_map());
        imp.film.replace(Some(Film {
            gpx,
            options: TrackOptions::default(),
            settings: imp.panel.settings(settings),
            network: new_film::network(cache_folder()),
        }));
        self.prepare();
    }

    fn hear_panel(&self) {
        let panel = &self.imp().panel;
        panel.connect_changed(glib::clone!(
            #[weak(rename_to = page)]
            self,
            move |moment| page.wait_with_change(moment)
        ));
        panel.connect_page_shown(glib::clone!(
            #[weak(rename_to = page)]
            self,
            move |tag| page.imp().intro_note.set_visible(tag == "intro")
        ));
    }

    // Changes come in runs, as someone types or holds a button: the film is
    // made anew after the last one.
    fn wait_with_change(&self, moment: &str) {
        self.imp().moment.replace(moment.to_owned());
        self.set_ready(false);
        self.wait(CHANGE_PAUSE, Self::change);
    }

    fn wait(&self, pause: Duration, then: fn(&Self)) {
        let imp = self.imp();
        if let Some(waiting) = imp.waiting.take() {
            waiting.remove();
        }
        let page = self.downgrade();
        let waiting = glib::timeout_add_local_once(pause, move || {
            if let Some(page) = page.upgrade() {
                page.imp().waiting.take();
                then(&page);
            }
        });
        imp.waiting.replace(Some(waiting));
    }

    fn change(&self) {
        let imp = self.imp();
        if let Some(film) = &mut *imp.film.borrow_mut() {
            film.settings = imp.panel.settings(film.settings.clone());
            film.options = imp.panel.track_options();
        }
        self.stop_playing();
        self.prepare();
    }

    /// The film to export with the scene of its preview; None before there is
    /// one.
    pub(crate) fn exported(&self) -> Option<(Film, Arc<Scene>, Length)> {
        let imp = self.imp();
        let film = imp.film.borrow().clone()?;
        let scene = imp.scene.borrow().clone()?;
        let title = film.settings.title.clone();
        let title = title.or_else(|| Some(imp.track.borrow().as_ref()?.title().to_owned()));
        let moments = scene.moments();
        let route = moments.iter().find(|(name, _)| *name == "route_first");
        let length = Length {
            title: title.unwrap_or_default(),
            intro_s: route.map_or(0.0, |(_, frame)| f64::from(*frame) / f64::from(FPS)),
            all_s: scene.duration_s(),
        };
        self.stop_playing();
        Some((film, scene, length))
    }

    pub(crate) fn toggle_options(&self) {
        let imp = self.imp();
        if imp.layouts.layout_name().as_deref() == Some("narrow") {
            imp.bottom_sheet.set_open(!imp.bottom_sheet.is_open());
        } else {
            let is_shown = imp.split_view.shows_sidebar();
            imp.split_view.set_show_sidebar(!is_shown);
        }
    }

    // The size of a preview as sharp as its place in the window; None before
    // it has one.
    fn fitting_size(&self) -> Option<FrameSize> {
        let picture = &self.imp().picture;
        let scale = picture.native()?.surface()?.scale();
        let width = f64::from(picture.width());
        (width > 0.0).then(|| preview_size(width * scale))
    }

    // The film goes on as it is until the scene of the new size is there.
    #[template_callback]
    fn fit_preview(&self) {
        let imp = self.imp();
        let is_right = imp.size.get() == self.fitting_size();
        // A change that waits is shown in the size of that moment.
        if is_right || imp.film.borrow().is_none() || imp.waiting.borrow().is_some() {
            return;
        }
        let pause = if imp.size.get().is_some() {
            CHANGE_PAUSE
        } else {
            Duration::ZERO
        };
        self.wait(pause, Self::prepare);
    }

    // Asks the engine for the scene of the film as it is now.
    fn prepare(&self) {
        let imp = self.imp();
        let (Some(mut film), Some(size)) = (imp.film.borrow().clone(), self.fitting_size()) else {
            return;
        };
        film.settings.size = size;
        imp.size.set(Some(size));
        imp.working.set(true);
        imp.work_area.begin();
        let page = self.downgrade();
        imp.preparing.start(Order::Prepare(film), move |heard| {
            if let Some(page) = page.upgrade() {
                page.hear(heard);
            }
        });
    }

    fn hear(&self, heard: Heard) {
        if matches!(heard, Ok(Told::Prepared(_)) | Err(_)) {
            self.imp().working.set(false);
        }
        match heard {
            Ok(Told::Read { track, rough }) => self.show_track(track, rough.as_ref()),
            Ok(Told::Prepared(scene)) => self.show_scene(scene),
            Ok(Told::Event(Event::Progress(progress))) => {
                self.imp().work_area.show_progress(&progress);
            }
            Ok(Told::Event(Event::Notice(notice))) => {
                if let Notice::SeveralTracks { tracks, .. } = &notice {
                    self.imp().panel.set_tracks(tracks);
                }
                self.imp().work_area.tell_notice(&notice);
            }
            Ok(_) => {}
            Err(error) => self.fail(&error),
        }
    }

    fn show_track(&self, track: Arc<Track>, rough: Option<&gdk::MemoryTexture>) {
        let imp = self.imp();
        if imp.track.borrow().is_none() {
            imp.picture.set_paintable(rough);
            if let Some(film) = &*imp.film.borrow() {
                Recent::of(&film.gpx, &track).remember();
                imp.title.set_title(track.title());
                imp.panel.set_title(track.title());
                imp.title.set_subtitle(&about_track(
                    &film.gpx.file_name().unwrap_or_default().to_string_lossy(),
                    track.distance_m(),
                    start_of(&track),
                ));
            }
        }
        imp.work_area.tell_track(&track);
        imp.track.replace(Some(track));
    }

    fn show_scene(&self, scene: Arc<Scene>) {
        let imp = self.imp();
        let scale = &imp.time_scale;
        let length_s = scene.duration_s();
        scale.set_range(0.0, length_s);
        scale.set_increments(1.0, 5.0);
        scale.clear_marks();
        for (at_s, halt) in scene.halts() {
            let side = match halt {
                Halt::Stop => gtk::PositionType::Top,
                Halt::Photos => gtk::PositionType::Bottom,
            };
            scale.add_mark(at_s, side, None);
        }
        scale.set_sensitive(true);
        self.set_ready(true);
        let moment = imp.moment.take();
        let moments = scene.moments();
        if let Some((_, frame)) = moments.iter().find(|(name, _)| *name == moment) {
            imp.moved.set(true);
            scale.set_value(f64::from(*frame) / f64::from(FPS));
        } else if !imp.moved.get() {
            scale.set_value(scene.route_end_s() - BEFORE_END_S);
        }
        imp.panel.show_scene(&scene);
        if let Some(track) = &*imp.track.borrow() {
            imp.work_area.show_done(&scene, track);
        }
        imp.scene.replace(Some(scene));
        // A film that plays goes on with the next frame.
        if imp.playing.get().is_none() {
            self.show_frame(scale.value());
        }
    }

    // Whether the scene is that of the options as they are.
    fn set_ready(&self, is_ready: bool) {
        self.imp().play_button.set_sensitive(is_ready);
        // The window has the action when the page is in it.
        if let Some(window) = self.root().and_downcast::<gtk::Window>() {
            window.action_set_enabled("win.export", is_ready);
        }
    }

    fn fail(&self, error: &Error) {
        if matches!(error, Error::Cancelled) {
            return;
        }
        let imp = self.imp();
        imp.work_area.show_failed();
        let heading = gettext("The Film Could Not Be Prepared");
        show_error(self, &heading, error);
        // A file that never became a film leaves nothing to show.
        if imp.scene.borrow().is_none() {
            let went = self.activate_action("win.show-start", None);
            went.expect("the page is in the window that has the action");
        }
    }

    // Shows the frame at a time of the film, after the one being drawn. Of
    // several asked for meanwhile only the last one is drawn.
    fn show_frame(&self, at_s: f64) {
        let imp = self.imp();
        let length_s = imp.time_scale.adjustment().upper();
        let time = format!("{} / {}", clock(at_s), clock(length_s));
        imp.time_label.set_label(&time);
        if imp.drawing.get() {
            imp.wanted_s.set(Some(at_s));
            return;
        }
        let Some(scene) = imp.scene.borrow().clone() else {
            return;
        };
        imp.drawing.set(true);
        let page = self.downgrade();
        imp.frames
            .start(Order::Frame { scene, at_s }, move |heard| {
                let Some(page) = page.upgrade() else {
                    return;
                };
                let imp = page.imp();
                imp.drawing.set(false);
                if let Ok(Told::Frame(frame)) = heard {
                    imp.picture.set_paintable(Some(&frame));
                }
                if let Some(started) = imp.playing.get() {
                    page.play_on(started.elapsed().as_secs_f64());
                } else if let Some(at_s) = imp.wanted_s.take() {
                    page.show_frame(at_s);
                }
            });
    }

    /// Whether the engine works on the scene or on a frame of it.
    #[cfg(debug_assertions)]
    pub(crate) fn is_busy(&self) -> bool {
        let imp = self.imp();
        let is_unseen = imp.film.borrow().is_some() && imp.size.get().is_none();
        is_unseen || imp.waiting.borrow().is_some() || imp.working.get() || imp.drawing.get()
    }

    #[cfg(debug_assertions)]
    pub(crate) fn film(&self) -> Option<Film> {
        self.imp().film.borrow().clone()
    }

    #[cfg(debug_assertions)]
    pub(crate) fn scene(&self) -> Option<Arc<Scene>> {
        self.imp().scene.borrow().clone()
    }

    #[cfg(debug_assertions)]
    pub(crate) fn shown_frame(&self) -> Option<gdk::Texture> {
        self.imp().picture.paintable().and_downcast()
    }

    #[cfg(debug_assertions)]
    pub(crate) fn picture_width(&self) -> i32 {
        self.imp().picture.width()
    }

    #[cfg(debug_assertions)]
    pub(crate) fn time_s(&self) -> f64 {
        self.imp().time_scale.value()
    }

    /// Shows the frame at a time, as the slider moved there does.
    pub(crate) fn seek(&self, at_s: f64) {
        let imp = self.imp();
        self.stop_playing();
        imp.moved.set(true);
        imp.time_scale.set_value(at_s);
        self.show_frame(imp.time_scale.value());
    }

    #[template_callback]
    fn on_seek(&self, _scroll: gtk::ScrollType, at_s: f64) -> glib::Propagation {
        self.seek(at_s);
        glib::Propagation::Stop
    }

    #[template_callback]
    fn on_play(&self) {
        let imp = self.imp();
        if imp.playing.get().is_some() {
            self.stop_playing();
            return;
        }
        // From where the slider stands; from the start when no one moved it.
        let (at_s, length_s) = (imp.time_scale.value(), imp.time_scale.adjustment().upper());
        let is_over = at_s > length_s - BEFORE_END_S;
        let from_s = if imp.moved.get() && !is_over {
            at_s
        } else {
            0.0
        };
        let started = Instant::now().checked_sub(Duration::from_secs_f64(from_s));
        imp.playing.set(started);
        imp.moved.set(true);
        self.show_play_state();
        self.play_on(from_s);
    }

    // The next frame of the film being played.
    fn play_on(&self, at_s: f64) {
        let scale = &self.imp().time_scale;
        let length_s = scale.adjustment().upper();
        if at_s >= length_s {
            self.stop_playing();
        }
        scale.set_value(at_s.min(length_s));
        self.show_frame(at_s.min(length_s));
    }

    fn stop_playing(&self) {
        if self.imp().playing.take().is_some() {
            self.show_play_state();
        }
    }

    fn show_play_state(&self) {
        let imp = self.imp();
        let (icon, tooltip) = if imp.playing.get().is_some() {
            ("media-playback-pause-symbolic", gettext("Pause"))
        } else {
            ("media-playback-start-symbolic", gettext("Play the Film"))
        };
        imp.play_icon.set_icon_name(Some(icon));
        imp.play_button.set_tooltip_text(Some(&tooltip));
    }
}

#[cfg(test)]
mod tests {
    use super::preview_size;

    #[test]
    fn a_preview_fills_its_place() {
        let widths = [336.0, 640.0, 820.0, 961.0, 1640.0, 3000.0].map(|px| preview_size(px).width);
        assert_eq!(widths, [640, 640, 960, 1280, 1920, 1920]);
        assert_eq!(preview_size(820.0).height, 540);
    }
}
