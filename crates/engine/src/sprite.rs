// SPDX-License-Identifier: GPL-3.0-or-later

// Small pictures that are laid over a frame: texts with a dark glow, and
// shapes.

use tiny_skia::{
    FillRule, FilterQuality, LineCap, LineJoin, Mask, Paint, Path, PathBuilder, Pixmap,
    PixmapPaint, PremultipliedColorU8, Rect, Stroke, Transform,
};

use crate::LabelStyle;
use crate::blur::blur;
use crate::text::SizedFont;

// Red, green, blue and alpha.
pub(crate) type Rgba = [u8; 4];

pub(crate) const WHITE: Rgba = [255, 255, 255, 255];
// Captions, next to names and numbers in white.
pub(crate) const MUTED: Rgba = [230, 233, 235, 255];
// Captions on a label with an outline or a badge.
const BRIGHT_MUTED: Rgba = [236, 239, 241, 255];
// The outline of shapes.
pub(crate) const DARK: Rgba = [14, 17, 19, 255];
const TEXT_OUTLINE: Rgba = [8, 10, 12, 255];
const BADGE: Rgba = [10, 13, 15, 180];

// In design units: room around a text for its glow, the two blurs the
// glow is made of, the outline of strong labels, the margins and the
// corners of a badge.
const GLOW_ROOM: f64 = 16.0;
const WIDE_GLOW: f64 = 5.0;
const NARROW_GLOW: f64 = 1.6;
const TEXT_OUTLINE_WIDTH: f64 = 1.7;
const BADGE_MARGIN_X: f64 = 9.0;
const BADGE_MARGIN_Y: f64 = 5.0;
const BADGE_CORNER: f64 = 7.0;
const DARKEST_GLOW: f32 = 235.0 / 255.0;

pub(crate) struct Sprite {
    pixmap: Pixmap,
    // The glow reaches this far around what the sprite is about,
    margin_px: i32,
    // whose size is this.
    pub(crate) width_px: f64,
    pub(crate) height_px: f64,
}

impl Sprite {
    // A picture of the given size in pixels with what `draw` puts on it.
    pub(crate) fn drawn(width_px: f64, height_px: f64, draw: impl FnOnce(&mut Pixmap)) -> Self {
        let mut pixmap = canvas(width_px, height_px);
        draw(&mut pixmap);
        Self::of(pixmap)
    }

    pub(crate) fn of(pixmap: Pixmap) -> Self {
        Self {
            width_px: f64::from(pixmap.width()),
            height_px: f64::from(pixmap.height()),
            pixmap,
            margin_px: 0,
        }
    }

    // Lays the sprite over a frame with its top left corner at the nearest
    // whole pixel.
    pub(crate) fn lay(&self, frame: &mut Pixmap, (x_px, y_px): (f64, f64), opacity: f64) {
        if opacity <= 0.0 {
            return;
        }
        let paint = PixmapPaint {
            opacity: opacity as f32,
            quality: FilterQuality::Nearest,
            ..PixmapPaint::default()
        };
        frame.draw_pixmap(
            x_px.round_ties_even() as i32 - self.margin_px,
            y_px.round_ties_even() as i32 - self.margin_px,
            self.pixmap.as_ref(),
            &paint,
            Transform::identity(),
            None,
        );
    }
}

fn canvas(width_px: f64, height_px: f64) -> Pixmap {
    let side = |length: f64| (length.ceil() as u32).max(1);
    Pixmap::new(side(width_px), side(height_px)).expect("a small picture with no zero side")
}

pub(crate) fn paint([red, green, blue, alpha]: Rgba) -> Paint<'static> {
    let mut paint = Paint::default();
    paint.set_color_rgba8(red, green, blue, alpha);
    paint
}

pub(crate) fn fill(pixmap: &mut Pixmap, path: &Path, colour: Rgba) {
    pixmap.fill_path(
        path,
        &paint(colour),
        FillRule::Winding,
        Transform::identity(),
        None,
    );
}

pub(crate) fn round_stroke(width_px: f64) -> Stroke {
    Stroke {
        width: width_px as f32,
        line_cap: LineCap::Round,
        line_join: LineJoin::Round,
        ..Stroke::default()
    }
}

pub(crate) fn stroke(pixmap: &mut Pixmap, path: &Path, width_px: f64, colour: Rgba) {
    pixmap.stroke_path(
        path,
        &paint(colour),
        &round_stroke(width_px),
        Transform::identity(),
        None,
    );
}

// A disc with its outline inside `radius_px`.
pub(crate) fn disc(
    pixmap: &mut Pixmap,
    (x_px, y_px): (f64, f64),
    radius_px: f64,
    colour: Rgba,
    outline: Option<(f64, Rgba)>,
) {
    let mut full = |radius_px: f64, colour| {
        if let Some(circle) =
            PathBuilder::from_circle(x_px as f32, y_px as f32, radius_px.max(0.0) as f32)
        {
            fill(pixmap, &circle, colour);
        }
    };
    if let Some((width_px, outline)) = outline {
        full(radius_px, outline);
        full(radius_px - width_px, colour);
    } else {
        full(radius_px, colour);
    }
}

// A polygon, with its outline if it has one.
pub(crate) fn polygon(
    pixmap: &mut Pixmap,
    corners_px: &[(f64, f64)],
    colour: Rgba,
    outline: Option<(f64, Rgba)>,
) {
    let Some(path) = line_path(corners_px, true) else {
        return;
    };
    fill(pixmap, &path, colour);
    let Some((width_px, outline)) = outline else {
        return;
    };
    // The outline lies inside the polygon.
    let mut inside = Mask::new(pixmap.width(), pixmap.height()).expect("a pixmap has no zero side");
    inside.fill_path(&path, FillRule::Winding, true, Transform::identity());
    let stroke = Stroke {
        width: (2.0 * width_px) as f32,
        ..Stroke::default()
    };
    let paint = paint(outline);
    pixmap.stroke_path(&path, &paint, &stroke, Transform::identity(), Some(&inside));
}

// A line through the points; none through fewer than two places.
pub(crate) fn line_path(points_px: &[(f64, f64)], closed: bool) -> Option<Path> {
    let mut path = PathBuilder::new();
    for (at, &(x, y)) in points_px.iter().enumerate() {
        if at == 0 {
            path.move_to(x as f32, y as f32);
        } else {
            path.line_to(x as f32, y as f32);
        }
    }
    if closed {
        path.close();
    }
    path.finish()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Align {
    Left,
    Centre,
    Right,
}

// One line of a text.
#[derive(Clone)]
pub(crate) struct Row<'a> {
    pub(crate) text: String,
    pub(crate) font: SizedFont<'a>,
    pub(crate) colour: Rgba,
    pub(crate) height_px: f64,
}

// How the labels of the map look.
#[derive(Clone, Copy)]
pub(crate) struct LabelLook {
    pub(crate) style: LabelStyle,
    pub(crate) scale: f64,
    // Whether the text has its dark glow.
    pub(crate) glow: bool,
}

impl LabelLook {
    // Texts that are not labels.
    pub(crate) const PLAIN: Self = Self {
        style: LabelStyle::Plain,
        scale: 1.0,
        glow: true,
    };
}

// The size of a text as text_sprite would draw it, in pixels.
pub(crate) fn text_size_px(rows: &[Row], pixels_per_unit: f64, look: LabelLook) -> (f64, f64) {
    let layout = Layout::new(rows, pixels_per_unit, look);
    (layout.width_px, layout.height_px)
}

struct Layout<'a> {
    rows: Vec<Row<'a>>,
    widths_px: Vec<f64>,
    // Of the rows, without the margins of a badge.
    text_width_px: f64,
    margin_px: (f64, f64),
    width_px: f64,
    height_px: f64,
}

impl<'a> Layout<'a> {
    fn new(rows: &[Row<'a>], pixels_per_unit: f64, look: LabelLook) -> Self {
        let rows: Vec<Row> = rows
            .iter()
            .map(|row| Row {
                text: row.text.clone(),
                font: row.font.scaled(look.scale),
                colour: if row.colour == MUTED && look.style != LabelStyle::Plain {
                    BRIGHT_MUTED
                } else {
                    row.colour
                },
                height_px: row.height_px * look.scale,
            })
            .collect();
        let margin_px = if look.style == LabelStyle::Badges {
            (
                (BADGE_MARGIN_X * pixels_per_unit).round_ties_even(),
                (BADGE_MARGIN_Y * pixels_per_unit).round_ties_even(),
            )
        } else {
            (0.0, 0.0)
        };
        let widths_px: Vec<f64> = rows
            .iter()
            .map(|row| row.font.width_px(&row.text))
            .collect();
        let text_width_px = widths_px.iter().copied().fold(0.0, f64::max).ceil() + 2.0;
        let text_height_px = rows.iter().map(|row| row.height_px).sum::<f64>().ceil();
        Self {
            rows,
            widths_px,
            text_width_px,
            margin_px,
            width_px: text_width_px + 2.0 * margin_px.0,
            height_px: text_height_px + 2.0 * margin_px.1,
        }
    }
}

// Lines of text on a dark glow, so that they are readable on the map.
pub(crate) fn text_sprite(
    rows: &[Row],
    pixels_per_unit: f64,
    align: Align,
    look: LabelLook,
) -> Sprite {
    let layout = Layout::new(rows, pixels_per_unit, look);
    let glow_px = (GLOW_ROOM * pixels_per_unit).round_ties_even();
    let (width_px, height_px) = (layout.width_px, layout.height_px);
    let mut pixmap = canvas(width_px + 2.0 * glow_px, height_px + 2.0 * glow_px);
    if look.style == LabelStyle::Badges {
        let corner = (BADGE_CORNER * pixels_per_unit).round_ties_even();
        if let Some(badge) = rounded((glow_px, glow_px), (width_px, height_px), corner) {
            fill(&mut pixmap, &badge, BADGE);
        }
    }
    let mut top = glow_px + layout.margin_px.1;
    for (row, width) in layout.rows.iter().zip(&layout.widths_px) {
        let free = layout.text_width_px - width;
        let left = glow_px
            + layout.margin_px.0
            + match align {
                Align::Left => 0.0,
                Align::Centre => free / 2.0,
                Align::Right => free,
            };
        let (above, below) = row.font.line_px();
        let baseline = top + (row.height_px - above - below) / 2.0 + above;
        let mut path = PathBuilder::new();
        row.font.outline(&row.text, (left, baseline), &mut path);
        // A text of spaces has no outlines.
        if let Some(path) = path.finish() {
            if look.style == LabelStyle::Strong {
                let outline = (TEXT_OUTLINE_WIDTH * pixels_per_unit)
                    .round_ties_even()
                    .max(1.0);
                stroke(&mut pixmap, &path, 2.0 * outline, TEXT_OUTLINE);
            }
            fill(&mut pixmap, &path, row.colour);
        }
        top += row.height_px;
    }
    if look.glow {
        add_glow(&mut pixmap, pixels_per_unit, look.style);
    }
    Sprite {
        pixmap,
        margin_px: glow_px as i32,
        width_px,
        height_px,
    }
}

// Darkness around what is on the picture, under it.
fn add_glow(pixmap: &mut Pixmap, pixels_per_unit: f64, style: LabelStyle) {
    let (wide, narrow) = match style {
        LabelStyle::Plain => (1.7, 1.5),
        LabelStyle::Strong => (2.6, 2.2),
        LabelStyle::Badges => (0.8, 0.0),
    };
    let width = pixmap.width() as usize;
    let cover: Vec<f32> = pixmap
        .pixels()
        .iter()
        .map(|pixel| f32::from(pixel.alpha()) / 255.0)
        .collect();
    let far = blur(&cover, width, WIDE_GLOW * pixels_per_unit);
    let near = blur(&cover, width, NARROW_GLOW * pixels_per_unit);
    for (((pixel, cover), far), near) in pixmap
        .pixels_mut()
        .iter_mut()
        .zip(&cover)
        .zip(&far)
        .zip(&near)
    {
        let glow = (far * wide + near * narrow).min(DARKEST_GLOW);
        let alpha = ((cover + glow * (1.0 - cover)) * 255.0).round() as u8;
        // The glow is black, so the colours stay; alpha only grew.
        if let Some(darker) = PremultipliedColorU8::from_rgba(
            pixel.red(),
            pixel.green(),
            pixel.blue(),
            alpha.max(pixel.alpha()),
        ) {
            *pixel = darker;
        }
    }
}

// A rectangle with round corners.
pub(crate) fn rounded(
    (left, top): (f64, f64),
    (width, height): (f64, f64),
    corner: f64,
) -> Option<Path> {
    // How far the handles of a quarter of a circle reach.
    const HANDLE: f32 = 0.552_284_8;
    let rect = Rect::from_xywh(left as f32, top as f32, width as f32, height as f32)?;
    let (left, top, right, bottom) = (rect.left(), rect.top(), rect.right(), rect.bottom());
    let corner = corner as f32;
    let handle = corner * (1.0 - HANDLE);
    let mut path = PathBuilder::new();
    path.move_to(left + corner, top);
    path.line_to(right - corner, top);
    path.cubic_to(
        right - handle,
        top,
        right,
        top + handle,
        right,
        top + corner,
    );
    path.line_to(right, bottom - corner);
    path.cubic_to(
        right,
        bottom - handle,
        right - handle,
        bottom,
        right - corner,
        bottom,
    );
    path.line_to(left + corner, bottom);
    path.cubic_to(
        left + handle,
        bottom,
        left,
        bottom - handle,
        left,
        bottom - corner,
    );
    path.line_to(left, top + corner);
    path.cubic_to(left, top + handle, left + handle, top, left + corner, top);
    path.close();
    path.finish()
}
