// SPDX-License-Identifier: GPL-3.0-or-later

use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::sync::mpsc;
use std::thread;
use std::time::Duration;

use rayon::prelude::{IntoParallelIterator, ParallelIterator};

use crate::{Encoder, Error, Frame, FrameSize, Job, Scene, Stage};

// The film has this extension until it is whole, so that a film cut short
// is never taken for a finished one.
const UNFINISHED_EXTENSION: &str = "part.mp4";
// How often to look whether ffmpeg has ended or the work was stopped.
const END_CHECK: Duration = Duration::from_millis(20);

// How much of a film is copied between two looks whether the work was
// stopped.
const COPIED_BYTES: u64 = 4 << 20;

// Music comes in and goes out gently.
const MUSIC_IN_S: f64 = 1.5;
const MUSIC_OUT_S: f64 = 3.0;

/// Makes the film of `scene` with `encoder` and writes it to `output`. The
/// film appears under that name only when it is whole; a film already there
/// is replaced only then. `music` is played over and over until the film
/// ends.
///
/// # Errors
///
/// When ffmpeg cannot be started or fails, when the film cannot be written,
/// and [`Error::Cancelled`] when `job` was asked to stop. No file is left
/// behind then.
pub fn export(
    scene: &Scene,
    encoder: &Encoder,
    music: Option<&Path>,
    output: &Path,
    job: &Job,
) -> Result<(), Error> {
    let unfinished = output.with_extension(UNFINISHED_EXTENSION);
    let encoded = encode(scene, encoder, music, &unfinished, job).and_then(|()| {
        fs::rename(&unfinished, output).map_err(|source| Error::WriteFile {
            path: output.to_owned(),
            source,
        })
    });
    if encoded.is_err() {
        // The error being returned says what went wrong; that the file is
        // not there to remove, or cannot be removed, adds nothing to it.
        let _ = fs::remove_file(&unfinished);
    }
    encoded
}

/// As [`export`], for an `output` that no other file can be made next to,
/// such as one the user gave to an app in a sandbox: the film is made in
/// `folder` and copied when it is whole.
///
/// # Errors
///
/// As [`export`]. A film that was at `output` before is lost when the copy
/// fails.
pub fn export_through(
    folder: &Path,
    scene: &Scene,
    encoder: &Encoder,
    music: Option<&Path>,
    output: &Path,
    job: &Job,
) -> Result<(), Error> {
    let made = folder.join("film.mp4");
    fs::create_dir_all(folder).map_err(|source| Error::WriteFile {
        path: folder.to_owned(),
        source,
    })?;
    export(scene, encoder, music, &made, job)?;
    let copied = copy(&made, output, job);
    // In the way of nothing: the next film takes its place.
    let _ = fs::remove_file(&made);
    copied
}

fn copy(made: &Path, output: &Path, job: &Job) -> Result<(), Error> {
    let failed = |source| Error::WriteFile {
        path: output.to_owned(),
        source,
    };
    let from = File::open(made).map_err(failed)?;
    let mut to = File::create(output).map_err(failed)?;
    let parts = from
        .metadata()
        .map_err(failed)?
        .len()
        .div_ceil(COPIED_BYTES);
    let copied = (0..parts).try_for_each(|part| {
        job.check()?;
        job.progress(Stage::Saving, part as u32, parts as u32);
        io::copy(&mut (&from).take(COPIED_BYTES), &mut to).map_err(failed)?;
        Ok(())
    });
    let copied = copied.and_then(|()| to.sync_all().map_err(failed));
    if copied.is_err() {
        // The error being returned says what went wrong.
        let _ = fs::remove_file(output);
    }
    copied
}

fn encode(
    scene: &Scene,
    encoder: &Encoder,
    music: Option<&Path>,
    unfinished: &Path,
    job: &Job,
) -> Result<(), Error> {
    let mut ffmpeg = command(scene, encoder, music, unfinished)
        .spawn()
        .map_err(|source| Error::StartFfmpeg {
            program: encoder.ffmpeg.clone(),
            source,
        })?;
    let mut frames_in = ffmpeg
        .stdin
        .take()
        .expect("the command is made with a piped stdin");
    let total = scene.frame_count();
    // Frames are drawn on all cores while those before them go to ffmpeg:
    // one batch being drawn and one being written, so that a 4K film takes
    // half a gigabyte.
    let batch = (rayon::current_num_threads() / 2).max(1) as u32;
    let written = thread::scope(|threads| {
        let (batches, drawn) = mpsc::sync_channel::<Vec<Frame>>(0);
        threads.spawn(move || {
            for start in (0..total).step_by(batch as usize) {
                let end = total.min(start + batch);
                let frames = (start..end)
                    .into_par_iter()
                    .map(|index| scene.frame(index))
                    .collect();
                if batches.send(frames).is_err() {
                    // The film was stopped or failed.
                    return;
                }
            }
        });
        let mut done = 0;
        for frame in drawn.into_iter().flatten() {
            job.check().map_err(Unwritten::Stopped)?;
            frames_in
                .write_all(frame.rgba())
                .map_err(Unwritten::BrokenPipe)?;
            done += 1;
            job.progress(Stage::Frames, done, total);
        }
        Ok(())
    });
    match written {
        Ok(()) => {}
        Err(Unwritten::Stopped(error)) => {
            stop(&mut ffmpeg);
            return Err(error);
        }
        Err(Unwritten::BrokenPipe(error)) => {
            drop(frames_in);
            return Err(failure(ffmpeg, &error));
        }
    }
    drop(frames_in);
    job.progress(Stage::Saving, 0, 0);
    // ffmpeg has frames left to encode, and moves the index of the film to
    // its start.
    let failed = |error: &io::Error| Error::Ffmpeg {
        message: error.to_string(),
    };
    while ffmpeg.try_wait().map_err(|error| failed(&error))?.is_none() {
        if job.is_cancelled() {
            stop(&mut ffmpeg);
            return Err(Error::Cancelled);
        }
        thread::sleep(END_CHECK);
    }
    let ended = ffmpeg.wait_with_output().map_err(|error| failed(&error))?;
    if ended.status.success() {
        Ok(())
    } else {
        Err(Error::Ffmpeg {
            message: String::from_utf8_lossy(&ended.stderr).trim().to_owned(),
        })
    }
}

// Why not every frame was written.
enum Unwritten {
    Stopped(Error),
    BrokenPipe(io::Error),
}

// What ffmpeg said when it stopped taking frames; without a word from it,
// the error of writing to it.
fn failure(encoder: Child, broken_pipe: &io::Error) -> Error {
    let message = match encoder.wait_with_output() {
        Ok(ended) if !ended.stderr.is_empty() => {
            String::from_utf8_lossy(&ended.stderr).trim().to_owned()
        }
        _ => broken_pipe.to_string(),
    };
    Error::Ffmpeg { message }
}

fn stop(encoder: &mut Child) {
    // An encoder that has already ended cannot be killed, and that is fine.
    let _ = encoder.kill();
    // Waited for, so that it has let go of the file before it is removed.
    let _ = encoder.wait();
}

// The frames go in as raw RGBA on the standard input. The film is 8-bit
// 4:2:0 in limited range, BT.709, with the index at its start.
fn command(scene: &Scene, encoder: &Encoder, music: Option<&Path>, unfinished: &Path) -> Command {
    let FrameSize { width, height } = scene.size();
    let fps = scene.fps().to_string();
    let mut command = Command::new(&encoder.ffmpeg);
    command.args(["-y", "-loglevel", "error"]);
    command.args(encoder.device_arguments());
    command.args(["-f", "rawvideo", "-pix_fmt", "rgba"]).args([
        "-s",
        &format!("{width}x{height}"),
        "-r",
        &fps,
        "-i",
        "-",
    ]);
    if let Some(music) = music {
        let length_s = scene.duration_s();
        let fade_out_s = (length_s - MUSIC_OUT_S).max(0.0);
        command
            .args(["-stream_loop", "-1", "-i"])
            .arg(music)
            .args(["-map", "0:v", "-map", "1:a", "-c:a", "aac", "-b:a", "192k"])
            .args([
                "-af",
                &format!(
                    "afade=t=in:d={MUSIC_IN_S},afade=t=out:st={fade_out_s:.2}:d={MUSIC_OUT_S}"
                ),
            ])
            .args(["-t", &format!("{length_s:.3}")]);
    }
    command
        .args(["-vf", &encoder.filters()])
        .args(encoder.arguments(scene.size(), scene.fps()))
        .args(["-colorspace", "bt709", "-color_primaries", "bt709"])
        .args(["-color_trc", "bt709", "-color_range", "tv"])
        .args(["-r", &fps, "-movflags", "+faststart", "-f", "mp4"])
        .arg(unfinished)
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        // ffmpeg writes only errors there (-loglevel error): few enough to
        // wait in the pipe until it ends.
        .stderr(Stdio::piped());
    // Ctrl+C in a terminal goes to every program of the group of the
    // command. ffmpeg is stopped by this one, when it is ready.
    #[cfg(unix)]
    std::os::unix::process::CommandExt::process_group(&mut command, 0);
    command
}
