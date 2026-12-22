// SPDX-License-Identifier: GPL-3.0-or-later

// The encoders of ffmpeg the program knows, and the one for a film.

use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

use crate::{Error, FrameSize, Job, Notice};

/// What the picture of a film is encoded in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Codec {
    /// Plays everywhere.
    H264,
    /// A smaller file, for newer devices.
    Hevc,
}

impl std::fmt::Display for Codec {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::H264 => "H.264",
            Self::Hevc => "HEVC",
        })
    }
}

/// How the film is encoded. Nothing here changes a frame.
#[derive(Debug, Clone)]
pub struct Encoding {
    /// The codec; H.264 when neither it nor the encoder is given.
    pub codec: Option<Codec>,
    /// The quality on the scale of x264: 0 is lossless, 51 the worst.
    /// Other encoders get what looks the same.
    pub crf: u8,
    /// Encode on the graphics card (VAAPI).
    pub hardware: bool,
    /// The name of the encoder in ffmpeg, in place of the one the program
    /// chooses. One it does not know gets no setting of the quality.
    pub encoder: Option<String>,
}

impl Default for Encoding {
    fn default() -> Self {
        Self {
            codec: None,
            crf: 16,
            hardware: false,
            encoder: None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    X264,
    OpenH264,
    X265,
    H264Vaapi,
    HevcVaapi,
    SvtAv1,
}

impl Kind {
    // For each codec the preferred one first.
    const ALL: [Self; 6] = [
        Self::X264,
        Self::OpenH264,
        Self::X265,
        Self::H264Vaapi,
        Self::HevcVaapi,
        Self::SvtAv1,
    ];

    fn name(self) -> &'static str {
        match self {
            Self::X264 => "libx264",
            Self::OpenH264 => "libopenh264",
            Self::X265 => "libx265",
            Self::H264Vaapi => "h264_vaapi",
            Self::HevcVaapi => "hevc_vaapi",
            Self::SvtAv1 => "libsvtav1",
        }
    }

    // None for AV1, which is made only with its encoder asked for by name.
    fn codec(self) -> Option<Codec> {
        match self {
            Self::X264 | Self::OpenH264 | Self::H264Vaapi => Some(Codec::H264),
            Self::X265 | Self::HevcVaapi => Some(Codec::Hevc),
            Self::SvtAv1 => None,
        }
    }

    fn is_hardware(self) -> bool {
        matches!(self, Self::H264Vaapi | Self::HevcVaapi)
    }
}

// Added to the quality on the scale of x264, the same look from the others
// (VMAF on a 4K film).
const X265_CRF: u8 = 4;
const H264_VAAPI_QP: u8 = 1;
const HEVC_VAAPI_QP: u8 = 4;
const SVT_AV1_CRF: u8 = 12;
const WORST_QUALITY: u8 = 51;

// OpenH264 has no constant quality: its bits for each pixel of the film at
// OPENH264_CRF, halved with every 6 steps of the quality. On a still map it
// does not use them all, and needs to be told how coarse it may get.
const OPENH264_BITS_PER_PIXEL: f64 = 0.09;
const OPENH264_CRF: f64 = 16.0;
const CRF_STEPS_PER_HALF: f64 = 6.0;
const OPENH264_FINEST_QP: u8 = 12;
const OPENH264_COARSEST_QP: u8 = 2;

/// An encoder that the ffmpeg on this computer has, with its settings.
#[derive(Debug, Clone)]
pub struct Encoder {
    pub(crate) ffmpeg: PathBuf,
    name: String,
    // None for one the program does not know.
    kind: Option<Kind>,
    crf: u8,
}

impl Encoder {
    /// The encoder for `encoding` that `ffmpeg` has. It is looked for before
    /// the work on a film, which is never quietly made in another codec.
    ///
    /// # Errors
    ///
    /// When ffmpeg cannot be started, has no such encoder, or cannot use the
    /// graphics card with it, and when the encoder asked for does not make
    /// the codec asked for.
    pub fn find(encoding: &Encoding, ffmpeg: &Path, job: &Job) -> Result<Self, Error> {
        let listed = run(ffmpeg, &["-hide_banner", "-encoders"])?.stdout;
        let listed = String::from_utf8_lossy(&listed);
        let has = |name: &str| listed.split_whitespace().any(|word| word == name);
        let found = |name: &str, kind| Self {
            ffmpeg: ffmpeg.to_owned(),
            name: name.to_owned(),
            kind,
            crf: encoding.crf,
        };
        let encoder = if let Some(name) = &encoding.encoder {
            let kind = Kind::ALL.into_iter().find(|kind| kind.name() == name);
            if let (Some(kind), Some(codec)) = (kind, encoding.codec)
                && kind.codec() != Some(codec)
            {
                return Err(Error::EncoderOfOtherCodec {
                    encoder: name.clone(),
                    codec,
                });
            }
            if !has(name) {
                return Err(Error::NoSuchEncoder {
                    encoder: name.clone(),
                });
            }
            found(name, kind)
        } else {
            let codec = encoding.codec.unwrap_or(Codec::H264);
            let kind = Kind::ALL
                .into_iter()
                .filter(|kind| {
                    kind.codec() == Some(codec) && kind.is_hardware() == encoding.hardware
                })
                .find(|kind| has(kind.name()))
                .ok_or(Error::NoEncoder { codec })?;
            if kind == Kind::OpenH264 {
                job.notice(Notice::OpenH264);
            }
            found(kind.name(), Some(kind))
        };
        encoder.try_hardware()?;
        Ok(encoder)
    }

    /// Its name in ffmpeg.
    #[must_use]
    pub fn name(&self) -> &str {
        &self.name
    }

    fn is_hardware(&self) -> bool {
        self.kind.is_some_and(Kind::is_hardware)
    }

    // That ffmpeg has an encoder does not mean that the graphics card and
    // its driver can do the work: one frame shows it.
    fn try_hardware(&self) -> Result<(), Error> {
        if !self.is_hardware() {
            return Ok(());
        }
        let size = FrameSize {
            width: 640,
            height: 360,
        };
        let source = format!("color=s={}x{}", size.width, size.height);
        let filters = self.filters();
        let settings = self.arguments(size, 1);
        let mut arguments = vec!["-loglevel", "error"];
        arguments.extend(self.device_arguments());
        arguments.extend(["-f", "lavfi", "-i", &source, "-frames:v", "1"]);
        arguments.extend(["-vf", &filters]);
        arguments.extend(settings.iter().map(String::as_str));
        arguments.extend(["-f", "null", "-"]);
        let tried = run(&self.ffmpeg, &arguments)?;
        if tried.status.success() {
            return Ok(());
        }
        Err(Error::NoHardware {
            message: String::from_utf8_lossy(&tried.stderr).trim().to_owned(),
        })
    }

    pub(crate) fn device_arguments(&self) -> &'static [&'static str] {
        if self.is_hardware() {
            &["-init_hw_device", "vaapi=gpu", "-filter_hw_device", "gpu"]
        } else {
            &[]
        }
    }

    // setparams: without it the file names its matrix and range, but not its
    // primaries and transfer function.
    pub(crate) fn filters(&self) -> String {
        let pixels = if self.is_hardware() {
            "nv12"
        } else {
            "yuv420p"
        };
        let upload = if self.is_hardware() { ",hwupload" } else { "" };
        format!(
            "scale=in_range=full:out_range=tv:out_color_matrix=bt709,format={pixels},\
             setparams=color_primaries=bt709:color_trc=bt709{upload}"
        )
    }

    pub(crate) fn arguments(&self, size: FrameSize, fps: u32) -> Vec<String> {
        let quality = |added: u8| (self.crf + added).min(WORST_QUALITY).to_string();
        let settings: Vec<String> = match self.kind {
            None => Vec::new(),
            Some(Kind::X264) => vec!["-preset".into(), "medium".into(), "-crf".into(), quality(0)],
            Some(Kind::X265) => vec![
                "-preset".into(),
                "medium".into(),
                "-crf".into(),
                quality(X265_CRF),
                "-x265-params".into(),
                "log-level=error".into(),
            ],
            // Its scale goes on to 63.
            Some(Kind::SvtAv1) => vec![
                "-preset".into(),
                "7".into(),
                "-crf".into(),
                (self.crf + SVT_AV1_CRF).to_string(),
            ],
            Some(Kind::OpenH264) => {
                let pixels_per_s = f64::from(size.width) * f64::from(size.height) * f64::from(fps);
                let steps = (OPENH264_CRF - f64::from(self.crf)) / CRF_STEPS_PER_HALF;
                let bits_per_s = pixels_per_s * OPENH264_BITS_PER_PIXEL * steps.exp2();
                vec![
                    "-b:v".into(),
                    format!("{bits_per_s:.0}"),
                    "-qmin".into(),
                    self.crf.clamp(1, OPENH264_FINEST_QP).to_string(),
                    "-qmax".into(),
                    quality(OPENH264_COARSEST_QP),
                ]
            }
            Some(kind @ (Kind::H264Vaapi | Kind::HevcVaapi)) => {
                let added = if kind == Kind::H264Vaapi {
                    H264_VAAPI_QP
                } else {
                    HEVC_VAAPI_QP
                };
                vec![
                    "-rc_mode".into(),
                    "CQP".into(),
                    "-qp".into(),
                    quality(added),
                ]
            }
        };
        let mut arguments = vec!["-c:v".into(), self.name.clone()];
        arguments.extend(settings);
        if self.kind.and_then(Kind::codec) == Some(Codec::Hevc) {
            // The tag that Apple devices play.
            arguments.extend(["-tag:v".into(), "hvc1".into()]);
        }
        arguments
    }
}

fn run(ffmpeg: &Path, arguments: &[&str]) -> Result<Output, Error> {
    Command::new(ffmpeg)
        .args(arguments)
        .stdin(Stdio::null())
        .output()
        .map_err(|source| Error::StartFfmpeg {
            program: ffmpeg.to_owned(),
            source,
        })
}
