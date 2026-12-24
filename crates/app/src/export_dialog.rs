// SPDX-License-Identifier: GPL-3.0-or-later

//! How the film becomes a file: its size, its format and where it goes.

use std::path::{Path, PathBuf};

use adw::prelude::*;
use adw::subclass::prelude::*;
use gettextrs::gettext;
use gpxfilm_engine::{Codec, Encoder, Encoding, FrameSize, Job};
use gtk::{gio, glib};

use crate::choose::{self, shown_path};
use crate::config::BASE_ID;
use crate::film_job::Export;
use crate::options_panel::{place_in, show_file};
use crate::sentences::{clock, with_unit};

/// The sizes of a film as the settings name them, the largest first.
pub(crate) const SIZES: [(&str, u32, u32); 4] = [
    ("4k", 3840, 2160),
    ("1440p", 2560, 1440),
    ("1080p", 1920, 1080),
    ("720p", 1280, 720),
];
pub(crate) const CODECS: [(&str, Codec); 2] = [("h264", Codec::H264), ("hevc", Codec::Hevc)];
const FPS: [u32; 2] = [60, 30];
// The quality on the scale of x264, the worst first.
const QUALITIES: [u8; 5] = [28, 24, 20, 16, 12];
const MUSIC: &[&str] = &["mp3", "m4a", "aac", "flac", "ogg", "opus", "wav"];

// How large a film gets, from films of 4K at 60 frames a second in H.264
// with the quality 16: the route in megabytes a second, and the flight of
// the intro, whose picture changes whole.
const ROUTE_MB_PER_S: f64 = 0.64;
const INTRO_MB_PER_S: f64 = 3.3;
// A film of a quarter of the pixels is 2.8 times smaller, and one of half
// the frames 1.5 times.
const PIXELS_POWER: f64 = 0.74;
const FPS_POWER: f64 = 0.59;
const CRF_STEPS_PER_HALF: f64 = 6.0;
const HEVC_SHARE: f64 = 0.43;
const HARDWARE_GROWTH: f64 = 1.7;
const HARDWARE_GROWTH_HEVC: f64 = 2.2;

/// The film to export, for its name and its size.
#[derive(Default)]
pub(crate) struct Length {
    pub(crate) title: String,
    pub(crate) intro_s: f64,
    pub(crate) all_s: f64,
}

// What the ffmpeg and the graphics card of this computer can do.
#[derive(Clone, Copy)]
struct Able {
    codec: [bool; 2],
    hardware: [bool; 2],
}

mod imp {
    use std::cell::{Cell, OnceCell, RefCell};
    use std::path::PathBuf;

    use adw::subclass::prelude::*;
    use gtk::{TemplateChild, glib};

    use super::{Able, Length};
    use crate::film_job::Export;

    type Chosen = Box<dyn Fn(Export)>;

    #[derive(Default, gtk::CompositeTemplate)]
    #[template(resource = "/me/bojanowski/Gpxfilm/export-dialog.ui")]
    pub(crate) struct ExportDialog {
        #[template_child]
        pub(super) do_export_button: TemplateChild<gtk::Button>,
        #[template_child]
        pub(super) file_row: TemplateChild<adw::ActionRow>,
        #[template_child]
        pub(super) size_group: TemplateChild<adw::ToggleGroup>,
        #[template_child]
        pub(super) fps_group: TemplateChild<adw::ToggleGroup>,
        #[template_child]
        pub(super) codec_row: TemplateChild<adw::ComboRow>,
        #[template_child]
        pub(super) quality_scale: TemplateChild<gtk::Scale>,
        #[template_child]
        pub(super) quality_label: TemplateChild<gtk::Label>,
        #[template_child]
        pub(super) hardware_row: TemplateChild<adw::SwitchRow>,
        #[template_child]
        pub(super) music_row: TemplateChild<adw::ActionRow>,
        #[template_child]
        pub(super) music_clear: TemplateChild<gtk::Button>,
        #[template_child]
        pub(super) encoder_row: TemplateChild<adw::EntryRow>,
        #[template_child]
        pub(super) slides_row: TemplateChild<adw::ActionRow>,
        #[template_child]
        pub(super) slides_clear: TemplateChild<gtk::Button>,
        #[template_child]
        pub(super) estimate_label: TemplateChild<gtk::Label>,

        pub(super) length: OnceCell<Length>,
        // Known a moment after the dialog opens.
        pub(super) able: Cell<Option<Able>>,
        // Empty until it is chosen.
        pub(super) output: RefCell<PathBuf>,
        pub(super) music: RefCell<Option<PathBuf>>,
        pub(super) slides: RefCell<Option<PathBuf>>,
        pub(super) chosen: OnceCell<Chosen>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for ExportDialog {
        const NAME: &'static str = "GpxfilmExportDialog";
        type Type = super::ExportDialog;
        type ParentType = adw::Dialog;

        fn class_init(class: &mut Self::Class) {
            class.bind_template();
            class.bind_template_instance_callbacks();
        }

        fn instance_init(object: &glib::subclass::InitializingObject<Self>) {
            object.init_template();
        }
    }

    impl ObjectImpl for ExportDialog {}
    impl WidgetImpl for ExportDialog {}
    impl AdwDialogImpl for ExportDialog {}
}

glib::wrapper! {
    pub(crate) struct ExportDialog(ObjectSubclass<imp::ExportDialog>)
        @extends adw::Dialog, gtk::Widget,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget,
            gtk::ShortcutManager;
}

#[gtk::template_callbacks]
impl ExportDialog {
    /// Calls `chosen` when the user wants the film.
    pub(crate) fn new(length: Length, chosen: impl Fn(Export) + 'static) -> Self {
        let dialog: Self = glib::Object::new();
        let imp = dialog.imp();
        let settings = gio::Settings::new(BASE_ID);
        let place = |key: &str, names: &[&str]| {
            let kept = settings.string(key);
            place_in(names, &kept.as_str())
        };
        let size = place("film-size", &SIZES.map(|(name, ..)| name));
        imp.size_group.set_active(size);
        imp.codec_row
            .set_selected(place("film-codec", &CODECS.map(|(name, _)| name)));
        if imp.length.set(length).is_err() || imp.chosen.set(Box::new(chosen)).is_err() {
            unreachable!("a new dialog has neither");
        }
        dialog.set_music(None);
        dialog.set_slides(None);
        dialog.show_choice();
        glib::spawn_future_local(glib::clone!(
            #[weak]
            dialog,
            async move { dialog.learn_encoders().await }
        ));
        dialog
    }

    async fn learn_encoders(&self) {
        // It starts ffmpeg several times.
        let able = gio::spawn_blocking(able).await;
        // Without an answer everything stays to choose, and the export tells
        // what is missing.
        if let Ok(able) = able {
            self.imp().able.set(Some(able));
            self.show_choice();
        }
    }

    #[cfg(debug_assertions)]
    pub(crate) fn knows_encoders(&self) -> bool {
        self.imp().able.get().is_some()
    }

    // What the rows say of the choice so far.
    fn show_choice(&self) {
        let imp = self.imp();
        let codec = imp.codec_row.selected() as usize;
        let able = imp.able.get();
        let has_codec = able.is_none_or(|able| able.codec[codec]);
        let about = if !has_codec {
            gettext("ffmpeg on this computer does not support this format")
        } else if codec == 0 {
            gettext("Plays on every device")
        } else {
            gettext("For newer phones, computers and TVs")
        };
        imp.codec_row.set_subtitle(&about);
        imp.do_export_button.set_sensitive(has_codec);
        imp.hardware_row
            .set_visible(able.is_some_and(|able| able.hardware[codec]));
        let quality = [
            gettext("Lowest"),
            gettext("Low"),
            gettext("Medium"),
            gettext("High"),
            gettext("Highest"),
        ];
        let step = imp.quality_scale.value().round() as usize;
        imp.quality_label.set_label(&quality[step]);
        if let Some(length) = imp.length.get() {
            let size = with_unit(estimate_mb(length, &self.choice()), 0, "MB");
            let about = gettext("Estimated size: about {size} · length {length}");
            let about = about.replace("{length}", &clock(length.all_s));
            imp.estimate_label
                .set_label(&about.replace("{size}", &size));
        }
    }

    fn choice(&self) -> Export {
        let imp = self.imp();
        let (_, width, height) = SIZES[imp.size_group.active() as usize];
        let encoder = Some(imp.encoder_row.text().trim().to_owned());
        let encoder = encoder.filter(|name| !name.is_empty());
        let (_, codec) = CODECS[imp.codec_row.selected() as usize];
        let encoding = Encoding {
            // An encoder named by the user decides them.
            codec: encoder.is_none().then_some(codec),
            hardware: encoder.is_none()
                && imp.hardware_row.is_visible()
                && imp.hardware_row.is_active(),
            crf: QUALITIES[imp.quality_scale.value().round() as usize],
            encoder,
        };
        Export {
            size: FrameSize { width, height },
            fps: FPS[imp.fps_group.active() as usize],
            encoding,
            music: imp.music.borrow().clone(),
            slides: imp.slides.borrow().clone(),
            output: imp.output.borrow().clone(),
        }
    }

    #[template_callback]
    fn on_changed(&self) {
        // The template sets the rows before the film is known.
        if self.imp().length.get().is_some() {
            self.show_choice();
        }
    }

    #[template_callback]
    async fn on_export(&self) {
        let is_chosen = || !self.imp().output.borrow().as_os_str().is_empty();
        if !is_chosen() {
            self.on_file().await;
        }
        if !is_chosen() {
            return;
        }
        let choice = self.choice();
        self.close();
        if let Some(chosen) = self.imp().chosen.get() {
            chosen(choice);
        }
    }

    #[template_callback]
    async fn on_file(&self) {
        let title = gettext("Save the Film");
        let length = self.imp().length.get();
        let proposed = proposed_path(length.map_or("", |length| &length.title));
        if let Some(output) = choose::output(self, &title, &proposed).await {
            let shown = glib::markup_escape_text(&shown_path(&output));
            self.imp().file_row.set_subtitle(&shown);
            self.imp().output.replace(output);
        }
    }

    #[template_callback]
    async fn on_music(&self) {
        let title = gettext("Choose Music");
        let kinds = (gettext("Music"), MUSIC);
        if let Some(music) = choose::file(self, &title, Some(kinds)).await {
            self.set_music(Some(music));
        }
    }

    #[template_callback]
    fn on_no_music(&self) {
        self.set_music(None);
    }

    #[template_callback]
    async fn on_slides(&self) {
        let title = gettext("Choose a Folder for the Pictures");
        if let Some(folder) = choose::folder(self, &title).await {
            self.set_slides(Some(folder));
        }
    }

    #[template_callback]
    fn on_no_slides(&self) {
        self.set_slides(None);
    }

    fn set_music(&self, music: Option<PathBuf>) {
        let imp = self.imp();
        let without = gettext("No music");
        show_file(&imp.music_row, &imp.music_clear, music.as_deref(), &without);
        imp.music.replace(music);
    }

    fn set_slides(&self, folder: Option<PathBuf>) {
        let imp = self.imp();
        let without = gettext("The map, each place and the whole route");
        show_file(
            &imp.slides_row,
            &imp.slides_clear,
            folder.as_deref(),
            &without,
        );
        imp.slides.replace(folder);
    }
}

fn able() -> Able {
    let can = |codec, hardware| {
        let encoding = Encoding {
            codec: Some(codec),
            hardware,
            ..Encoding::default()
        };
        Encoder::find(&encoding, Path::new("ffmpeg"), &Job::new(|_| {})).is_ok()
    };
    Able {
        codec: CODECS.map(|(_, codec)| can(codec, false)),
        hardware: CODECS.map(|(_, codec)| can(codec, true)),
    }
}

// The dialog of the system asks about a film that is already there.
fn proposed_path(title: &str) -> PathBuf {
    let videos = glib::user_special_dir(glib::UserDirectory::Videos);
    let folder = videos.unwrap_or_else(glib::home_dir);
    let title = title.trim().replace('/', "-");
    let title = if title.is_empty() { "gpxfilm" } else { &title };
    folder.join(format!("{title}.mp4"))
}

fn estimate_mb(length: &Length, export: &Export) -> f64 {
    let (_, width, height) = SIZES[0];
    let pixels = |width: u32, height: u32| f64::from(width) * f64::from(height);
    let pixels = pixels(export.size.width, export.size.height) / pixels(width, height);
    let fps = f64::from(export.fps) / f64::from(FPS[0]);
    let steps = f64::from(Encoding::default().crf) - f64::from(export.encoding.crf);
    let codec = match (export.encoding.codec, export.encoding.hardware) {
        (Some(Codec::Hevc), false) => HEVC_SHARE,
        (Some(Codec::Hevc), true) => HEVC_SHARE * HARDWARE_GROWTH_HEVC,
        (_, false) => 1.0,
        (_, true) => HARDWARE_GROWTH,
    };
    let full = length.intro_s * INTRO_MB_PER_S + (length.all_s - length.intro_s) * ROUTE_MB_PER_S;
    full * pixels.powf(PIXELS_POWER)
        * fps.powf(FPS_POWER)
        * (steps / CRF_STEPS_PER_HALF).exp2()
        * codec
}

#[cfg(test)]
mod tests {
    use gpxfilm_engine::{Codec, Encoding, FrameSize};

    use super::{Length, estimate_mb};
    use crate::film_job::Export;

    // Films made on 2026-12-15 and 2026-12-22 and their sizes.
    #[test]
    fn the_size_of_a_film_is_told_to_a_quarter() {
        let estimate = |intro_s, all_s, height, fps, codec| {
            let length = Length {
                title: String::new(),
                intro_s,
                all_s,
            };
            let export = Export {
                size: FrameSize {
                    width: height * 16 / 9,
                    height,
                },
                fps,
                encoding: Encoding {
                    codec: Some(codec),
                    ..Encoding::default()
                },
                music: None,
                slides: None,
                output: "film.mp4".into(),
            };
            estimate_mb(&length, &export)
        };
        for (estimate_mb, made_mb) in [
            (estimate(0.0, 21.4, 2160, 60, Codec::H264), 13.6),
            (estimate(0.0, 21.4, 1440, 60, Codec::H264), 7.5),
            (estimate(0.0, 21.4, 1080, 30, Codec::H264), 3.3),
            (estimate(0.0, 21.4, 720, 30, Codec::H264), 1.8),
            (estimate(14.7, 40.0, 2160, 60, Codec::H264), 62.0),
        ] {
            let off = estimate_mb / made_mb;
            assert!((0.75..1.25).contains(&off), "{estimate_mb} and {made_mb}");
        }
    }
}
