// SPDX-License-Identifier: GPL-3.0-or-later

// The picture in the file of a photo, the way up it was taken, and its
// colours. HEIC, the format of phones, is read by ffmpeg.

use std::fs;
use std::io::Cursor;
use std::path::Path;
use std::process::{Command, Stdio};

use image::{
    DynamicImage, GenericImageView, ImageDecoder, ImageFormat, ImageReader, RgbImage,
    load_from_memory_with_format,
};
use moxcms::{ColorProfile, Layout, TransformOptions};

pub(crate) struct Picture {
    pub(crate) pixels: DynamicImage,
    // The ICC profile that says which colours the numbers of a pixel mean.
    pub(crate) profile: Option<Vec<u8>>,
}

impl Picture {
    pub(crate) fn read(path: &Path) -> Option<Self> {
        let file = fs::read(path).ok()?;
        let reader = ImageReader::new(Cursor::new(&file))
            .with_guessed_format()
            .ok()?;
        match reader.format() {
            None => return Self::read_heic(path, &file),
            // It would be read with grey in place of the rest.
            Some(ImageFormat::Jpeg) if is_cut_short(&file) => return None,
            Some(_) => {}
        }
        let mut decoder = reader.into_decoder().ok()?;
        let orientation = decoder.orientation().ok()?;
        // A photo with a damaged profile is shown as one without it.
        let profile = decoder.icc_profile().ok().flatten();
        let mut pixels = DynamicImage::from_decoder(decoder).ok()?;
        pixels.apply_orientation(orientation);
        Some(Self { pixels, profile })
    }

    // ffmpeg turns the photo the right way up, but drops its profile. An
    // ffmpeg older than 8.1 gives one tile of the many a phone makes a photo
    // of, and no error.
    fn read_heic(path: &Path, file: &[u8]) -> Option<Self> {
        let header = HeicHeader::read(file)?;
        let made = Command::new("ffmpeg")
            .args(["-loglevel", "error", "-i"])
            .arg(path)
            .args(["-frames:v", "1", "-pix_fmt", "rgb24"])
            .args(["-c:v", "ppm", "-f", "image2pipe", "-"])
            .stdin(Stdio::null())
            .output()
            .ok()?;
        let pixels = load_from_memory_with_format(&made.stdout, ImageFormat::Pnm).ok()?;
        let (width, height) = pixels.dimensions();
        (u64::from(width) * u64::from(height) == header.pixel_count).then_some(Self {
            pixels,
            profile: header.profile,
        })
    }

    // The colours of `pixels`, made of this picture, as those of the film:
    // sRGB. They stay as they are without a profile, or with one of another
    // kind than red, green and blue.
    pub(crate) fn in_srgb(&self, pixels: RgbImage) -> RgbImage {
        self.converted(&pixels).unwrap_or(pixels)
    }

    fn converted(&self, pixels: &RgbImage) -> Option<RgbImage> {
        let profile = ColorProfile::new_from_slice(self.profile.as_ref()?).ok()?;
        let to_srgb = profile
            .create_transform_8bit(
                Layout::Rgb,
                &ColorProfile::new_srgb(),
                Layout::Rgb,
                TransformOptions::default(),
            )
            .ok()?;
        let mut converted = RgbImage::new(pixels.width(), pixels.height());
        to_srgb.transform(pixels, &mut converted).ok()?;
        Some(converted)
    }
}

// Whether a JPEG file ends before its picture does. The picture comes after
// segments, each with its marker and its length in 2 bytes each, and has the
// marker of the end behind it.
fn is_cut_short(jpeg: &[u8]) -> bool {
    const PICTURE: [u8; 2] = [0xff, 0xda];
    const END: [u8; 2] = [0xff, 0xd9];
    let mut rest = jpeg.get(2..).unwrap_or_default();
    while let Some((marker, segment)) = rest.split_first_chunk::<2>() {
        if *marker == PICTURE {
            return !segment.windows(2).any(|pair| pair == END);
        }
        let Some(length) = segment.first_chunk::<2>() else {
            break;
        };
        let length = usize::from(u16::from_be_bytes(*length));
        rest = segment.get(length..).unwrap_or_default();
    }
    true
}

struct HeicHeader {
    pixel_count: u64,
    profile: Option<Vec<u8>>,
}

impl HeicHeader {
    // A HEIC file is made of boxes in boxes. The properties of its pictures
    // are in one list: those of the photo first, then those of its smaller
    // pictures, such as the thumbnail; its tiles are smaller too.
    fn read(file: &[u8]) -> Option<Self> {
        // Before its boxes, meta has 4 bytes with its version.
        let meta = find(file, *b"meta")?.get(4..)?;
        let properties = find(find(meta, *b"iprp")?, *b"ipco")?;
        let number = |bytes: &[u8]| Some(u64::from(u32::from_be_bytes(bytes.try_into().ok()?)));
        let pixel_count = boxes(properties)
            .filter(|(kind, _)| kind == b"ispe")
            .filter_map(|(_, size)| Some(number(size.get(4..8)?)? * number(size.get(8..12)?)?))
            .max()?;
        let profile = boxes(properties)
            .filter(|(kind, _)| kind == b"colr")
            .find_map(|(_, colours)| colours.strip_prefix(b"prof"))
            .map(<[u8]>::to_vec);
        Some(Self {
            pixel_count,
            profile,
        })
    }
}

fn find(bytes: &[u8], wanted: [u8; 4]) -> Option<&[u8]> {
    boxes(bytes).find_map(|(kind, content)| (kind == wanted).then_some(content))
}

// Each box is its length, itself included, in 4 bytes, its kind in 4 more,
// and its content.
fn boxes(mut bytes: &[u8]) -> impl Iterator<Item = ([u8; 4], &[u8])> {
    std::iter::from_fn(move || {
        let (length, rest) = bytes.split_first_chunk::<4>()?;
        let kind = *rest.first_chunk::<4>()?;
        let length = usize::try_from(u32::from_be_bytes(*length)).ok()?;
        let content = bytes.get(8..length)?;
        bytes = &bytes[length..];
        Some((kind, content))
    })
}
