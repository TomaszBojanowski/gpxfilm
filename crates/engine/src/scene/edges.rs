// SPDX-License-Identifier: GPL-3.0-or-later

// What stands at the edges of the map: the north arrow, the scale bar, the
// credit and the logo.

use std::path::Path;

use image::imageops::{self, FilterType};
use tiny_skia::{IntSize, LineJoin, Pixmap, Stroke, Transform};

use super::pen::{Face, Pen};
use super::placer::Room;
use crate::Error;
use crate::LabelStyle;
use crate::sprite::{Align, LabelLook, MUTED, Sprite, line_path, paint, polygon, text_sprite};
use crate::view::View;

// In design units.
const RIGHT: f64 = 1856.0;
const NORTH_LEFT: f64 = 728.0;
const NORTH_TOP: f64 = 106.0;
const NORTH_LETTER_TOP: f64 = 170.0;
// The arrow with its letter.
const NORTH: Room = Room {
    left: 734.0,
    top: 106.0,
    right: 754.0,
    bottom: 194.0,
};
const BAR_TOP: f64 = 976.0;
const BAR_NUMBER_TOP: f64 = 950.0;
const BAR_HEIGHT: f64 = 10.0;
const LONGEST_BAR: f64 = 300.0;
const LINE_WIDTH: f64 = 2.5;
const CREDIT_TOP: f64 = 1046.0;
const CREDIT_LINE: f64 = 16.0;
const CREDIT_WIDTH: f64 = 1760.0;
const LOGO_TOP: f64 = 64.0;
const LOGO_HEIGHT: f64 = 64.0;
const LOGO_WIDTH: f64 = 220.0;

// The lengths a scale bar may have, in metres.
const BAR_LENGTHS_M: [f64; 14] = [
    50.0, 100.0, 200.0, 250.0, 500.0, 1000.0, 2000.0, 2500.0, 5000.0, 10_000.0, 20_000.0, 25_000.0,
    50_000.0, 100_000.0,
];

// Draws all of them on `base`, and gives the room they take from the labels.
pub(super) fn draw(
    base: &mut Pixmap,
    view: &View,
    credit: &str,
    logo: Option<&Sprite>,
    pen: &Pen,
) -> Vec<Room> {
    draw_north(base, pen);
    draw_credit(base, credit, pen);
    let mut taken = vec![NORTH, draw_scale_bar(base, view, pen)];
    taken.extend(logo.map(|logo| draw_logo(base, logo, pen.scale)));
    taken
}

fn draw_north(base: &mut Pixmap, pen: &Pen) {
    let k = pen.scale;
    let (left, top) = (NORTH_LEFT * k, NORTH_TOP * k);
    let at = |x: f64, y: f64| (left + x * k, top + y * k);
    line(base, &[at(16.0, 60.0), at(16.0, 18.0)], k);
    let head = [at(16.0, 2.0), at(24.0, 20.0), at(8.0, 20.0)];
    polygon(base, &head, MUTED, None);
    let letter = pen.text(&[pen.row("N", (Face::Semibold, 20.0), MUTED, 24.0)]);
    let middle = at(16.0, 0.0).0;
    letter.lay(
        base,
        (middle - letter.width_px / 2.0, NORTH_LETTER_TOP * k),
        1.0,
    );
}

fn draw_scale_bar(base: &mut Pixmap, view: &View, pen: &Pen) -> Room {
    let k = pen.scale;
    let units_per_m = view.pixels_per_m / k;
    let length_m = BAR_LENGTHS_M
        .into_iter()
        .rfind(|length_m| length_m * units_per_m <= LONGEST_BAR)
        .unwrap_or(BAR_LENGTHS_M[0]);
    let left = RIGHT - length_m * units_per_m;
    let at = |x: f64, y: f64| (x * k, (BAR_TOP + y) * k);
    let (top, bottom) = (2.0, 2.0 + BAR_HEIGHT);
    let corners = [
        at(left, top),
        at(left, bottom),
        at(RIGHT, bottom),
        at(RIGHT, top),
    ];
    line(base, &corners, k);
    let texts = pen.texts;
    let length = if length_m < 1000.0 {
        texts.metres(length_m)
    } else {
        let digits = usize::from(length_m % 1000.0 > 0.0);
        texts.with_unit(length_m / 1000.0, digits, "km")
    };
    let number = pen.text(&[pen.row(length, (Face::Regular, 20.0), MUTED, 24.0)]);
    number.lay(base, (RIGHT * k - number.width_px, BAR_NUMBER_TOP * k), 1.0);
    Room::new(left - 10.0, 944.0, RIGHT + 4.0, 996.0)
}

// The credit in the corner, on as many lines as it needs; the maps of one
// frame can have several owners. It has the outline of the labels: the
// licenses want it readable on any ground.
pub(super) fn draw_credit(base: &mut Pixmap, credit: &str, pen: &Pen) {
    let k = pen.scale;
    let row = |text: &str| pen.row(text, (Face::Regular, 13.0), MUTED, CREDIT_LINE);
    let mut lines: Vec<String> = Vec::new();
    for owner in credit.split_inclusive("; ") {
        match lines.last_mut() {
            Some(line)
                if row(line).font.width_px(&format!("{line}{owner}")) <= CREDIT_WIDTH * k =>
            {
                line.push_str(owner);
            }
            _ => lines.push(owner.to_owned()),
        }
    }
    let rows: Vec<_> = lines.iter().map(|line| row(line.trim_end())).collect();
    let look = LabelLook {
        style: LabelStyle::Strong,
        ..LabelLook::PLAIN
    };
    let credit = text_sprite(&rows, k, Align::Right, look);
    let top = CREDIT_TOP - CREDIT_LINE * (rows.len() - 1) as f64;
    credit.lay(base, (RIGHT * k - credit.width_px, top * k), 1.0);
}

// The logo in the size it has on the film.
pub(super) fn read_logo(path: &Path, scale: f64) -> Result<Sprite, Error> {
    let not_a_picture = || Error::Logo {
        path: path.to_owned(),
    };
    let logo = image::open(path).map_err(|_| not_a_picture())?.into_rgba8();
    let (width, height) = (f64::from(logo.width()), f64::from(logo.height()));
    let fit = (LOGO_HEIGHT * scale / height).min(LOGO_WIDTH * scale / width);
    let side = |length: f64| ((length * fit) as u32).max(1);
    let (width, height) = (side(width), side(height));
    let mut logo = imageops::resize(&logo, width, height, FilterType::Lanczos3);
    // The pictures of the frame have their colours multiplied by alpha.
    for pixel in logo.pixels_mut() {
        let alpha = u16::from(pixel.0[3]);
        for value in &mut pixel.0[..3] {
            *value = ((u16::from(*value) * alpha + 127) / 255) as u8;
        }
    }
    IntSize::from_wh(width, height)
        .and_then(|size| Pixmap::from_vec(logo.into_raw(), size))
        .map(Sprite::of)
        .ok_or_else(not_a_picture)
}

fn draw_logo(base: &mut Pixmap, logo: &Sprite, scale: f64) -> Room {
    let left = RIGHT * scale - logo.width_px;
    logo.lay(base, (left, LOGO_TOP * scale), 1.0);
    Room::new(
        left / scale - 8.0,
        LOGO_TOP - 8.0,
        RIGHT + 8.0,
        LOGO_TOP + logo.height_px / scale + 8.0,
    )
}

fn line(base: &mut Pixmap, points_px: &[(f64, f64)], scale: f64) {
    if let Some(path) = line_path(points_px, false) {
        let stroke = Stroke {
            width: (LINE_WIDTH * scale) as f32,
            line_join: LineJoin::Round,
            ..Stroke::default()
        };
        base.stroke_path(&path, &paint(MUTED), &stroke, Transform::identity(), None);
    }
}

#[cfg(test)]
mod tests {
    use tiny_skia::Pixmap;

    use super::{CREDIT_LINE, CREDIT_TOP, NORTH, RIGHT, draw, draw_credit};
    use crate::projection::Projection;
    use crate::scene::pen::Pen;
    use crate::scene::placer::{APART, Placer, Search};
    use crate::view::View;
    use crate::{FrameSize, Language, Settings};

    #[test]
    fn the_credit_of_many_owners_goes_on_more_lines() {
        let pen = Pen::new(&Settings {
            size: FrameSize {
                width: 1920,
                height: 1080,
            },
            ..Settings::default()
        })
        .expect("the fonts are in the program");
        // The first column and the first row with anything of the credit.
        let corner = |owners: usize| {
            let mut frame = Pixmap::new(1920, 1080).expect("a frame has a size");
            let owner = "Luftbild: © GeoBasis-DE, dl-de/by-2-0, www.example.org";
            draw_credit(&mut frame, &vec![owner; owners].join("; "), &pen);
            let drawn: Vec<usize> = (0..frame.pixels().len())
                .filter(|&at| frame.pixels()[at].alpha() > 200)
                .collect();
            let left = drawn
                .iter()
                .map(|at| at % 1920)
                .min()
                .expect("a credit is drawn");
            (left as f64, (drawn[0] / 1920) as f64)
        };
        let (left, top) = corner(1);
        assert!(left > RIGHT / 2.0 && top > CREDIT_TOP - CREDIT_LINE / 2.0);
        let (left, top) = corner(9);
        assert!(left > 80.0 && top < CREDIT_TOP - CREDIT_LINE / 2.0);
    }

    #[test]
    fn the_label_of_an_end_leaves_the_north_arrow_free() {
        let settings = Settings {
            size: FrameSize {
                width: 1920,
                height: 1080,
            },
            ..Settings::default()
        };
        let pen = Pen::new(&settings).expect("the fonts are in the program");
        let projection = Projection::of_track(&[50.7, 50.75]);
        let route = [projection.point(50.7, 15.7), projection.point(50.75, 15.7)];
        let view = View::of_route(&route, projection, settings.size);
        let mut frame = Pixmap::new(1920, 1080).expect("a frame has a size");
        let taken = draw(&mut frame, &view, "Map", None, &pen);
        // Nothing else is drawn in this half of the frame; the letter has a
        // faint shadow.
        let arrow: Vec<(f64, f64)> = (0..1920 * 1080)
            .filter(|&at| at % 1920 < 960 && frame.pixels()[at].alpha() > 200)
            .map(|at| ((at % 1920) as f64 + 0.5, (at / 1920) as f64 + 0.5))
            .collect();
        assert!(!arrow.is_empty() && arrow.iter().all(|pixel| NORTH.holds(*pixel)));

        // The finish next to the arrow, and one away from it.
        let place = |finish: (f64, f64), taken| {
            let route = [finish, (1370.0, 393.0)];
            let label = Placer::new(&route, taken).place(finish, (68.0, 58.0), &Search::WIDE);
            label.expect("there is room").0
        };
        let label = |finish| (place(finish, taken.clone()), place(finish, Vec::new()));
        let (near, without_arrow) = label((790.0, 133.0));
        assert!(without_arrow.grown(APART).overlap(&NORTH) > 0.0);
        assert!(near.grown(APART).overlap(&NORTH) <= 0.0);
        let (far, without_arrow) = label((900.0, 300.0));
        assert_eq!((far.left, far.top), (without_arrow.left, without_arrow.top));
    }

    #[test]
    fn a_long_polish_credit_fits_a_small_frame() {
        let pen = Pen::new(&Settings {
            size: FrameSize {
                width: 1280,
                height: 720,
            },
            language: Language::Polish,
            ..Settings::default()
        })
        .expect("the fonts are in the program");
        let credit = "Ortofotomozaika SR © GKÚ Bratislava, NLC, CC BY 4.0, edited; \
                      Orthophotomap: Główny Urząd Geodezji i Kartografii, geoportal.gov.pl, edited; \
                      Imagery: EOxCloudless, cloudless.eox.at, EOX, CC BY 4.0 (modified Copernicus Sentinel data 2016), edited";
        let mut frame = Pixmap::new(1280, 720).expect("a frame has a size");
        draw_credit(&mut frame, &pen.texts.credit(credit), &pen);
        let is_drawn = |at: usize| frame.pixels()[at].alpha() > 0;
        let edge = (0..720).flat_map(|y| [y * 1280, y * 1280 + 1279]);
        assert!(edge.chain(719 * 1280..720 * 1280).all(|at| !is_drawn(at)));
        // Two lines: the first line starts one above the only one.
        let first = (0..720 * 1280)
            .find(|at| is_drawn(*at))
            .expect("it is drawn")
            / 1280;
        let top = (CREDIT_TOP - CREDIT_LINE) * pen.scale;
        assert!((first as f64) < top + CREDIT_LINE * pen.scale / 2.0);
    }
}
