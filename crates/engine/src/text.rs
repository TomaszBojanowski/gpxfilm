// SPDX-License-Identifier: GPL-3.0-or-later

// The typefaces of the film, and texts as outlines.

use std::fs;
use std::path::Path;

use harfrust::{Buffer, Font, ShapeOptions, ShaperFont, shape};
use skrifa::font::glyph::outline::PathSink;
use skrifa::{DrawMemory, ScalerFont};
use tiny_skia::{PathBuilder, Pixmap};

use crate::Error;
use crate::sprite::{Rgba, fill};

// crates/engine/data/SOURCES.md says where they come from.
const DISPLAY: &[u8] = include_bytes!("../data/fonts/BigShouldersDisplay-800.ttf");
const SEMIBOLD: &[u8] = include_bytes!("../data/fonts/Figtree-600.ttf");
const REGULAR: &[u8] = include_bytes!("../data/fonts/Figtree-400.ttf");

pub(crate) struct Typeface {
    font: Font,
    // Draws the glyphs in units of the font.
    outlines: ScalerFont,
}

pub(crate) struct Fonts {
    // The title and the numbers.
    pub(crate) display: Typeface,
    pub(crate) semibold: Typeface,
    pub(crate) regular: Typeface,
}

impl Fonts {
    // The typefaces of the program, with the one of the file `own` for the
    // title and the numbers.
    pub(crate) fn new(own: Option<&Path>) -> Result<Self, Error> {
        let built_in = |bytes: &'static [u8]| {
            Typeface::new(Font::new(bytes, 0)).expect("the typefaces are a part of the program")
        };
        let display = match own {
            None => built_in(DISPLAY),
            Some(path) => {
                let bytes = fs::read(path).map_err(|source| Error::ReadFile {
                    path: path.to_owned(),
                    source,
                })?;
                Typeface::new(Font::new(bytes, 0)).ok_or_else(|| Error::Typeface {
                    path: path.to_owned(),
                })?
            }
        };
        Ok(Self {
            display,
            semibold: built_in(SEMIBOLD),
            regular: built_in(REGULAR),
        })
    }
}

impl Typeface {
    // None for a font that does not say how high its lines are.
    fn new(font: Option<Font>) -> Option<Self> {
        let font = font?;
        font.metrics().hhea_line.as_ref()?;
        Some(Self {
            outlines: ScalerFont::unhinted(font.clone(), None),
            font,
        })
    }

    // The typeface at the nearest whole size in pixels.
    pub(crate) fn at(&self, size_px: f64) -> SizedFont<'_> {
        SizedFont {
            typeface: self,
            size_px: size_px.round_ties_even(),
        }
    }
}

#[derive(Clone, Copy)]
pub(crate) struct SizedFont<'a> {
    typeface: &'a Typeface,
    pub(crate) size_px: f64,
}

impl<'a> SizedFont<'a> {
    pub(crate) fn scaled(self, scale: f64) -> SizedFont<'a> {
        const LEAST_PX: f64 = 6.0;
        self.typeface.at((self.size_px * scale).max(LEAST_PX))
    }

    fn pixels_per_unit(self) -> f64 {
        self.size_px / f64::from(self.typeface.font.units_per_em())
    }

    // How far a line of text reaches above and below its baseline, in
    // whole pixels.
    pub(crate) fn line_px(self) -> (f64, f64) {
        let line = self.typeface.font.metrics().hhea_line.as_ref();
        let (above, below) = line.map_or((0.0, 0.0), |line| {
            (line.ascender.to_f64(), line.descender.to_f64())
        });
        let scale = self.pixels_per_unit();
        ((above * scale).ceil(), (below.abs() * scale).ceil())
    }

    pub(crate) fn width_px(self, text: &str) -> f64 {
        let advances = self.shaped(text);
        let units: i32 = advances
            .glyph_positions()
            .iter()
            .map(|glyph| glyph.x_advance)
            .sum();
        f64::from(units) * self.pixels_per_unit()
    }

    // Adds the outlines of a text that starts at `x_px` on the baseline
    // `y_px`.
    pub(crate) fn outline(self, text: &str, (x_px, y_px): (f64, f64), path: &mut PathBuilder) {
        let scale = self.pixels_per_unit();
        let shaped = self.shaped(text);
        let mut pen_units = 0;
        for (glyph, position) in shaped.glyph_infos().iter().zip(shaped.glyph_positions()) {
            let mut sink = Outline {
                path,
                scale: scale as f32,
                x_px: (x_px + f64::from(pen_units + position.x_offset) * scale) as f32,
                y_px: (y_px - f64::from(position.y_offset) * scale) as f32,
            };
            if let Some(outline) = self.typeface.outlines.outline(glyph.glyph_id.into()) {
                // A glyph whose outline is damaged leaves its place empty.
                let _ = outline.draw(DrawMemory::Scratch, &mut sink);
            }
            pen_units += position.x_advance;
        }
    }

    // Draws a text with its middle at a point.
    pub(crate) fn draw_middle(
        self,
        pixmap: &mut Pixmap,
        text: &str,
        (x_px, y_px): (f64, f64),
        colour: Rgba,
    ) {
        let (above, below) = self.line_px();
        let start = (
            x_px - self.width_px(text) / 2.0,
            y_px + (above - below) / 2.0,
        );
        let mut path = PathBuilder::new();
        self.outline(text, start, &mut path);
        if let Some(path) = path.finish() {
            fill(pixmap, &path, colour);
        }
    }

    fn shaped(self, text: &str) -> Buffer {
        let mut buffer = Buffer::new();
        buffer.push_str(text);
        buffer.guess_segment_properties();
        shape(
            &ShaperFont::new(&self.typeface.font),
            &mut buffer,
            ShapeOptions::default(),
        )
        .expect("a buffer with a direction and characters can be shaped");
        buffer
    }
}

// The outline of a glyph, whose units go up, as a path in pixels, which go
// down.
struct Outline<'a> {
    path: &'a mut PathBuilder,
    scale: f32,
    x_px: f32,
    y_px: f32,
}

impl Outline<'_> {
    fn at(&self, x: f32, y: f32) -> (f32, f32) {
        (self.x_px + x * self.scale, self.y_px - y * self.scale)
    }
}

impl PathSink for Outline<'_> {
    fn move_to(&mut self, x: f32, y: f32) {
        let (x, y) = self.at(x, y);
        self.path.move_to(x, y);
    }

    fn line_to(&mut self, x: f32, y: f32) {
        let (x, y) = self.at(x, y);
        self.path.line_to(x, y);
    }

    fn quad_to(&mut self, cx0: f32, cy0: f32, x: f32, y: f32) {
        let ((cx0, cy0), (x, y)) = (self.at(cx0, cy0), self.at(x, y));
        self.path.quad_to(cx0, cy0, x, y);
    }

    fn curve_to(&mut self, cx0: f32, cy0: f32, cx1: f32, cy1: f32, x: f32, y: f32) {
        let ((cx0, cy0), (cx1, cy1)) = (self.at(cx0, cy0), self.at(cx1, cy1));
        let (x, y) = self.at(x, y);
        self.path.cubic_to(cx0, cy0, cx1, cy1, x, y);
    }

    fn close(&mut self) {
        self.path.close();
    }
}
