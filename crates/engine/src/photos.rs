// SPDX-License-Identifier: GPL-3.0-or-later

// The photos taken on the way: when and where each was taken, as its file
// says, and where on the route that is.

use std::fs::{self, File};
use std::io::BufReader;
use std::path::{Path, PathBuf};

use exif::{Exif, In, Reader, Tag, Value};
use rayon::prelude::*;

use crate::clock::{Clock, LocalTime};
use crate::picture::Picture;
use crate::projection::MapPoint;
use crate::{Error, Job, Notice, Settings, Track};

const COMMON: [&str; 6] = ["jpg", "jpeg", "png", "webp", "tif", "tiff"];
// The format of phones, which needs an ffmpeg that can read it.
const HEIC: [&str; 2] = ["heic", "heif"];
// A photo taken this long before the start or after the end is still one
// of the track.
const AROUND_S: f64 = 120.0;
// A photo without a usable time may lie this far from the line.
const FARTHEST_M: f64 = 300.0;
// Photos nearer to each other than this share of the route are shown one
// after another.
const SAME_PLACE: f64 = 0.004;
// A large photo takes a few hundred megabytes while it is read.
const READ_AT_ONCE: usize = 4;

// A photo on the route.
pub(crate) struct Photo {
    pub(crate) path: PathBuf,
    pub(crate) share: f64,
    pub(crate) along_m: f64,
    // When it was taken, in seconds from the start of the track, as far as
    // its file says.
    pub(crate) taken_s: Option<f64>,
}

pub(crate) struct Photos {
    // Those of one place together, in the order of the route.
    pub(crate) groups: Vec<Vec<Photo>>,
    // The files looked at.
    pub(crate) files: usize,
}

impl Photos {
    pub(crate) fn all(&self) -> impl Iterator<Item = &Photo> {
        self.groups.iter().flatten()
    }

    // The photos of the folder the settings name, or of one file.
    pub(crate) fn find(
        track: &Track,
        settings: &Settings,
        clock: &Clock,
        job: &Job,
    ) -> Result<Self, Error> {
        let Some(folder) = &settings.photos else {
            return Ok(Self {
                groups: Vec::new(),
                files: 0,
            });
        };
        let files = files(folder)?;
        let mut found = Vec::new();
        for path in &files {
            job.check()?;
            match on_route(path, track, settings.photo_offset_s, clock) {
                Some(photo) => found.push(photo),
                None => job.notice(Notice::PhotoOffRoute { name: name(path) }),
            }
        }
        found.sort_by(|a, b| a.share.total_cmp(&b.share));
        let found = readable(thinned(found, settings.photo_limit), job)?;
        let mut groups: Vec<Vec<Photo>> = Vec::new();
        for photo in found {
            let last = groups.last_mut();
            match last.filter(|group| {
                let before = &group[group.len() - 1];
                photo.share - before.share <= SAME_PLACE
            }) {
                Some(group) => group.push(photo),
                None => groups.push(vec![photo]),
            }
        }
        Ok(Self {
            groups,
            files: files.len(),
        })
    }
}

// The photos without those whose picture cannot be read.
fn readable(photos: Vec<Photo>, job: &Job) -> Result<Vec<Photo>, Error> {
    let mut can_read = Vec::new();
    for some in photos.chunks(READ_AT_ONCE) {
        job.check()?;
        can_read.par_extend(
            some.par_iter()
                .map(|photo| Picture::read(&photo.path).is_some()),
        );
    }
    let is_heic = |photo: &Photo| HEIC.contains(&extension(&photo.path).as_str());
    // An ffmpeg that reads one HEIC photo can read the others.
    let reads_heic = photos
        .iter()
        .zip(&can_read)
        .any(|(photo, can_read)| *can_read && is_heic(photo));
    let mut kept = Vec::new();
    for (photo, can_read) in photos.into_iter().zip(can_read) {
        let name = name(&photo.path);
        if can_read {
            kept.push(photo);
        } else if is_heic(&photo) && !reads_heic {
            job.notice(Notice::HeicPhoto { name });
        } else {
            job.notice(Notice::DamagedPhoto { name });
        }
    }
    Ok(kept)
}

fn name(path: &Path) -> String {
    let name = path.file_name().unwrap_or_default();
    name.to_string_lossy().into_owned()
}

// In small letters.
fn extension(path: &Path) -> String {
    let extension = path.extension().unwrap_or_default();
    extension.to_string_lossy().to_lowercase()
}

fn files(folder: &Path) -> Result<Vec<PathBuf>, Error> {
    let unreadable = |source| Error::ReadFile {
        path: folder.to_owned(),
        source,
    };
    if !fs::metadata(folder).map_err(unreadable)?.is_dir() {
        return Ok(vec![folder.to_owned()]);
    }
    let mut files = Vec::new();
    for entry in fs::read_dir(folder).map_err(unreadable)? {
        let path = entry.map_err(unreadable)?.path();
        let extension = extension(&path);
        if COMMON.iter().chain(&HEIC).any(|known| *known == extension) {
            files.push(path);
        }
    }
    files.sort();
    Ok(files)
}

// Where a photo lies on the route: by the time it was taken, or else by
// the position its file has.
fn on_route(path: &Path, track: &Track, offset_s: f64, clock: &Clock) -> Option<Photo> {
    let mut file = BufReader::new(File::open(path).ok()?);
    let exif = Reader::new().read_from_container(&mut file).ok()?;
    let taken_s = track
        .times
        .as_ref()
        .and_then(|times| Some(taken_unix_s(&exif, clock)? + offset_s - times.start_s));
    let by_time = track.times.as_ref().zip(taken_s).and_then(|(times, at_s)| {
        let around = -AROUND_S..=times.total_s() + AROUND_S;
        around.contains(&at_s).then(|| {
            (
                times.place(at_s, &track.along_m),
                at_s.clamp(0.0, times.total_s()),
            )
        })
    });
    let (along_m, taken_s) = match by_time {
        Some((along_m, taken_s)) => (along_m, Some(taken_s)),
        None => {
            let (latitude, longitude) = position_deg(&exif)?;
            let point = track.projection.point(latitude, longitude);
            (near_line(track, point)?, taken_s)
        }
    };
    Some(Photo {
        path: path.to_owned(),
        share: along_m / track.length_m(),
        along_m,
        taken_s,
    })
}

// How far along the line the vertex nearest to a place is.
fn near_line(track: &Track, place: MapPoint) -> Option<f64> {
    let (off_m, along_m) = track
        .line
        .iter()
        .zip(&track.along_m)
        .map(|(point, along_m)| (point.distance_m(place), *along_m))
        .min_by(|(a, _), (b, _)| a.total_cmp(b))?;
    (off_m < FARTHEST_M).then_some(along_m)
}

// At most `limit` photos, evenly spread; all of them for 0.
fn thinned(photos: Vec<Photo>, limit: usize) -> Vec<Photo> {
    if limit == 0 || photos.len() <= limit {
        return photos;
    }
    let last = (photos.len() - 1) as f64;
    let kept: Vec<usize> = (0..limit)
        .map(|at| (last * at as f64 / (limit - 1).max(1) as f64).round_ties_even() as usize)
        .collect();
    photos
        .into_iter()
        .enumerate()
        .filter(|(at, _)| kept.contains(at))
        .map(|(_, photo)| photo)
        .collect()
}

fn text(exif: &Exif, tag: Tag) -> Option<String> {
    match &exif.get_field(tag, In::PRIMARY)?.value {
        Value::Ascii(lines) => Some(String::from_utf8_lossy(lines.first()?).trim().to_owned()),
        _ => None,
    }
}

// "2025:07:14 07:40:00", in the zone the camera stored or in that of the
// film.
fn taken_unix_s(exif: &Exif, clock: &Clock) -> Option<f64> {
    let taken = [Tag::DateTimeOriginal, Tag::DateTimeDigitized, Tag::DateTime]
        .into_iter()
        .find_map(|tag| text(exif, tag).filter(|taken| !taken.is_empty()))?;
    let number = |from: usize, to: usize| taken.get(from..to)?.parse::<i16>().ok();
    let taken = LocalTime {
        year: number(0, 4)?,
        month: number(5, 7)?,
        day: number(8, 10)?,
        hour: number(11, 13)?,
        minute: number(14, 16)?,
        second: number(17, 19)?,
    };
    let offset_s = text(exif, Tag::OffsetTimeOriginal).and_then(|offset| offset_s(&offset));
    clock.unix_s(&taken, offset_s)
}

// "+02:00"
fn offset_s(text: &str) -> Option<i32> {
    let (sign, rest) = match text.split_at_checked(1)? {
        ("+", rest) => (1, rest),
        ("-", rest) => (-1, rest),
        _ => return None,
    };
    let (hours, minutes) = rest.split_once(':')?;
    let seconds = hours.parse::<i32>().ok()? * 3600 + minutes.parse::<i32>().ok()? * 60;
    Some(sign * seconds)
}

fn position_deg(exif: &Exif) -> Option<(f64, f64)> {
    let degrees = |tag, side_tag, negative: &str| {
        let Value::Rational(parts) = &exif.get_field(tag, In::PRIMARY)?.value else {
            return None;
        };
        let [degrees, minutes, seconds] = parts.get(..3)? else {
            return None;
        };
        let size = degrees.to_f64() + minutes.to_f64() / 60.0 + seconds.to_f64() / 3600.0;
        let is_negative = text(exif, side_tag).as_deref() == Some(negative);
        let value = if is_negative { -size } else { size };
        Some(value).filter(|value| value.is_finite())
    };
    let latitude = degrees(Tag::GPSLatitude, Tag::GPSLatitudeRef, "S")?;
    let longitude = degrees(Tag::GPSLongitude, Tag::GPSLongitudeRef, "W")?;
    Some((latitude, longitude))
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::{Photo, offset_s, thinned};

    #[test]
    fn the_photos_kept_are_spread_evenly() {
        let kept = |count: u32, limit: usize| -> Vec<u32> {
            let photos = (0..count).map(|at| Photo {
                path: PathBuf::new(),
                share: 0.0,
                along_m: f64::from(at),
                taken_s: None,
            });
            let kept = thinned(photos.collect(), limit);
            kept.iter().map(|photo| photo.along_m as u32).collect()
        };
        assert_eq!(kept(9, 3), [0, 4, 8]);
        assert_eq!(kept(9, 1), [0]);
        assert_eq!(kept(3, 3), [0, 1, 2]);
        assert_eq!(kept(3, 0), [0, 1, 2]);
    }

    #[test]
    fn the_offset_of_a_zone_has_hours_and_minutes_either_way() {
        assert_eq!(offset_s("+02:00"), Some(7200));
        assert_eq!(offset_s("-03:30"), Some(-12_600));
        assert_eq!(offset_s("02:00"), None);
        assert_eq!(offset_s(""), None);
    }
}
