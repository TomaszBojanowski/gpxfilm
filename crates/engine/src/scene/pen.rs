// SPDX-License-Identifier: GPL-3.0-or-later

use crate::clock::Clock;
use crate::sprite::{Align, LabelLook, Rgba, Row, Sprite, text_sprite};
use crate::text::Fonts;
use crate::texts::Texts;
use crate::view::pixels_per_design_unit;
use crate::{Error, Settings};

#[derive(Debug, Clone, Copy)]
pub(super) enum Face {
    Display,
    Semibold,
    Regular,
}

// What the texts of one film are written with.
pub(super) struct Pen {
    // Pixels for a design unit.
    pub(super) scale: f64,
    pub(super) fonts: Fonts,
    pub(super) texts: &'static Texts,
    pub(super) clock: Clock,
    pub(super) labels: LabelLook,
}

impl Pen {
    pub(super) fn new(settings: &Settings) -> Result<Self, Error> {
        Ok(Self {
            scale: pixels_per_design_unit(settings.size),
            fonts: Fonts::new(settings.font.as_deref())?,
            texts: Texts::of(settings.language),
            clock: Clock::new(settings.time_zone.as_deref())?,
            labels: LabelLook {
                style: settings.label_style,
                scale: settings.label_size,
                glow: true,
            },
        })
    }

    // A line of text; its size and the height of the line are in design
    // units.
    pub(super) fn row(
        &self,
        text: impl Into<String>,
        (face, size): (Face, f64),
        colour: Rgba,
        height: f64,
    ) -> Row<'_> {
        let typeface = match face {
            Face::Display => &self.fonts.display,
            Face::Semibold => &self.fonts.semibold,
            Face::Regular => &self.fonts.regular,
        };
        Row {
            text: text.into(),
            font: typeface.at(size * self.scale),
            colour,
            height_px: height * self.scale,
        }
    }

    // Lines of text that are no label of the map.
    pub(super) fn text(&self, rows: &[Row]) -> Sprite {
        text_sprite(rows, self.scale, Align::Left, LabelLook::PLAIN)
    }

    // The same on a ground dark enough to need no glow.
    pub(super) fn text_alone(&self, rows: &[Row]) -> Sprite {
        let look = LabelLook {
            glow: false,
            ..LabelLook::PLAIN
        };
        text_sprite(rows, self.scale, Align::Left, look)
    }
}
