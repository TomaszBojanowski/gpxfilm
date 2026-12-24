// SPDX-License-Identifier: GPL-3.0-or-later

// Downloads, and the folder where what came is kept.

use std::collections::{HashMap, HashSet};
use std::fs;
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, RecvTimeoutError, Sender};
use std::sync::{Arc, LazyLock, Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use sha2::{Digest, Sha256};
use ureq::Agent;
use ureq::tls::{RootCerts, TlsConfig, TlsProvider};

use crate::{Error, Job};

// How the program introduces itself to every server it asks.
const USER_AGENT: &str = concat!(
    "gpxfilm/",
    env!("CARGO_PKG_VERSION"),
    " (+https://github.com/TomaszBojanowski/gpxfilm)"
);
// No tile, and no answer about the map of a frame, is larger.
const LARGEST_ANSWER_BYTES: u64 = 256 << 20;
// How often a wait looks whether the work was stopped.
const STOP_CHECK: Duration = Duration::from_millis(50);
// The wait before a second try; twice as long before the third.
const RETRY_PAUSE_S: f64 = 1.5;
const NOT_FOUND: u16 = 404;
// How much of an answer is read at a time.
const PART_BYTES: usize = 64 << 10;
// A server that failed is worth asking again after this long.
const FAILURE_KEPT: Duration = Duration::from_mins(10);

/// The services the engine downloads from, and the folder where it keeps
/// what came. The maps have their addresses in the engine.
#[derive(Debug, Clone)]
pub struct Network {
    /// The folder of the cache.
    pub cache: PathBuf,
    /// The tiles of the terrain model, with `{z}`, `{x}` and `{y}` in the address.
    pub terrain: String,
    /// The servers of Overpass, asked in this order until one answers.
    pub overpass: Vec<String>,
    /// The server of Nominatim.
    pub nominatim: String,
    /// The questions no server answered.
    pub unanswered: Unanswered,
}

/// The queries no server of Overpass answered. They are not asked again
/// with the same network or its copies: a film made anew for each change
/// of its settings would wait for them every time.
#[derive(Debug, Clone, Default)]
pub struct Unanswered(Arc<Mutex<HashSet<String>>>);

impl Unanswered {
    pub(crate) fn has(&self, query: &str) -> bool {
        self.queries().contains(query)
    }

    pub(crate) fn add(&self, query: &str) {
        self.queries().insert(query.to_owned());
    }

    fn queries(&self) -> MutexGuard<'_, HashSet<String>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl Network {
    /// The public services, and `cache` as the folder of the cache.
    #[must_use]
    pub fn new(cache: PathBuf) -> Self {
        Self {
            cache,
            terrain: "https://tiles.mapterhorn.com/{z}/{x}/{y}.webp".into(),
            // Public servers that ask for no key. The program sends one
            // query at a time, well within the limits of each. The first
            // knows Europe alone; the last, of a social network, learns where
            // a route is only when no other answers.
            overpass: [
                "https://ovp.dresel.systems/api/interpreter",
                "https://overpass-api.de/api/interpreter",
                "https://maps.vk.com/osm/tools/overpass/api/interpreter",
            ]
            .map(Into::into)
            .into(),
            nominatim: "https://nominatim.openstreetmap.org".into(),
            unanswered: Unanswered::default(),
        }
    }
}

// What to ask a server for.
pub(crate) struct Request<'a> {
    pub(crate) url: &'a str,
    // The field "data" of a form to post; without one the request is a GET.
    pub(crate) query: Option<&'a str>,
    pub(crate) timeout_s: u64,
    // How long the server may send nothing; None is as long as `timeout_s`.
    pub(crate) longest_silence: Option<Duration>,
    pub(crate) tries: u32,
}

// Why there is no answer to use.
#[derive(Debug, Clone, PartialEq, thiserror::Error)]
pub(crate) enum Refusal {
    #[error("the server answered with status {code}")]
    Status { code: u16, retry_after_s: f64 },
    #[error("{reason}")]
    NoAnswer { reason: String },
}

// The servers that failed, each with the moment, until the program ends.
static FAILED: LazyLock<Mutex<HashMap<String, Instant>>> = LazyLock::new(Mutex::default);

pub(crate) fn has_failed(url: &str) -> bool {
    let failed = FAILED.lock().unwrap_or_else(PoisonError::into_inner);
    failed
        .get(server(url))
        .is_some_and(|at| at.elapsed() < FAILURE_KEPT)
}

pub(crate) fn remember_failure(url: &str, at: Instant) {
    let mut failed = FAILED.lock().unwrap_or_else(PoisonError::into_inner);
    failed.insert(server(url).to_owned(), at);
}

fn server(url: &str) -> &str {
    url.split('/').nth(2).unwrap_or(url)
}

static AGENT: LazyLock<Agent> = LazyLock::new(|| {
    let tls = TlsConfig::builder()
        .provider(TlsProvider::NativeTls)
        .root_certs(RootCerts::PlatformVerifier)
        .build();
    Agent::config_builder()
        .user_agent(USER_AGENT)
        .tls_config(tls)
        .http_status_as_error(false)
        .build()
        .into()
});

// The body of the answer, after up to `tries` tries; a page that does not
// exist is asked for once. The download runs on a thread of its own, so
// that a stopped job ends at once: the abandoned download ends by itself
// and nothing of it is kept.
pub(crate) fn fetch(request: &Request, job: &Job) -> Result<Result<Vec<u8>, Refusal>, Error> {
    let mut tried = 0;
    loop {
        let (url, query) = (request.url.to_owned(), request.query.map(str::to_owned));
        let timeout = Duration::from_secs(request.timeout_s);
        let (answer, answered) = mpsc::channel();
        thread::spawn(move || {
            let got = ask(&url, query.as_deref(), timeout, &answer);
            // Nobody waits any more when the job was stopped.
            let _ = answer.send(Heard::All(got));
        });
        let mut heard_at = Instant::now();
        let got = loop {
            job.check()?;
            match answered.recv_timeout(STOP_CHECK) {
                Ok(Heard::Part) => heard_at = Instant::now(),
                Ok(Heard::All(got)) => break got,
                Err(RecvTimeoutError::Timeout) => {
                    if request
                        .longest_silence
                        .is_some_and(|longest| heard_at.elapsed() >= longest)
                    {
                        break Err(Refusal::NoAnswer {
                            reason: "the server is silent".into(),
                        });
                    }
                }
                Err(RecvTimeoutError::Disconnected) => {
                    break Err(Refusal::NoAnswer {
                        reason: "the download broke off".into(),
                    });
                }
            }
        };
        tried += 1;
        let gone = matches!(
            got,
            Err(Refusal::Status {
                code: NOT_FOUND,
                ..
            })
        );
        if got.is_ok() || gone || tried == request.tries {
            return Ok(got);
        }
        rest(RETRY_PAUSE_S * f64::from(tried), job)?;
    }
}

// What comes from the thread of a download.
enum Heard {
    // The server sent something: it is slow, not silent.
    Part,
    All(Result<Vec<u8>, Refusal>),
}

fn ask(
    url: &str,
    query: Option<&str>,
    timeout: Duration,
    heard: &Sender<Heard>,
) -> Result<Vec<u8>, Refusal> {
    let no_answer = |error: ureq::Error| Refusal::NoAnswer {
        reason: error.to_string(),
    };
    let mut answer = match query {
        None => AGENT
            .get(url)
            .config()
            .timeout_global(Some(timeout))
            .build()
            .call(),
        Some(query) => AGENT
            .post(url)
            .config()
            .timeout_global(Some(timeout))
            .build()
            .send_form([("data", query)]),
    }
    .map_err(no_answer)?;
    if !answer.status().is_success() {
        let retry_after_s = answer
            .headers()
            .get("Retry-After")
            .and_then(|wait| wait.to_str().ok()?.trim().parse::<u32>().ok())
            .map_or(0.0, f64::from);
        return Err(Refusal::Status {
            code: answer.status().as_u16(),
            retry_after_s,
        });
    }
    let mut body = answer
        .body_mut()
        .with_config()
        .limit(LARGEST_ANSWER_BYTES)
        .reader();
    let (mut bytes, mut part) = (Vec::new(), vec![0; PART_BYTES]);
    loop {
        // Nobody listens any more when the job was stopped.
        let _ = heard.send(Heard::Part);
        match body.read(&mut part) {
            Ok(0) => return Ok(bytes),
            Ok(length) => bytes.extend_from_slice(&part[..length]),
            Err(error) => return Err(no_answer(error.into())),
        }
    }
}

// Waits, unless the job is stopped first. Every pause between questions
// to a server is taken here.
pub(crate) fn rest(seconds: f64, job: &Job) -> Result<(), Error> {
    let mut left = Duration::from_secs_f64(seconds);
    while !left.is_zero() {
        job.check()?;
        let step = left.min(STOP_CHECK);
        thread::sleep(step);
        left -= step;
    }
    job.check()
}

// The name of a file in the cache for an address or a query.
pub(crate) fn hash(text: &str) -> String {
    Sha256::digest(text)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

// What the cache keeps under `path`, unless it is older than `longest`.
pub(crate) fn kept(path: &Path, longest: Option<Duration>) -> Option<Vec<u8>> {
    if let Some(longest) = longest {
        let changed = fs::metadata(path).and_then(|about| about.modified()).ok()?;
        // A file from the future has no age, and counts as new.
        if changed.elapsed().is_ok_and(|age| age > longest) {
            return None;
        }
    }
    // A file that is not there is simply not kept; one that cannot be read
    // is downloaded again.
    fs::read(path).ok()
}

// Puts `bytes` in the cache under `path`, whole or not at all: the program
// may be ended at any moment, and a file cut short must never stay there.
pub(crate) fn keep(path: &Path, bytes: &[u8]) -> Result<(), Error> {
    let part = path.with_added_extension(format!("{}.part", std::process::id()));
    let write = || -> io::Result<()> {
        if let Some(folder) = path.parent() {
            fs::create_dir_all(folder)?;
        }
        fs::write(&part, bytes)?;
        fs::rename(&part, path)
    };
    write().map_err(|source| {
        // The first error is the one to tell; the part may not exist.
        let _ = fs::remove_file(&part);
        Error::WriteFile {
            path: path.to_owned(),
            source,
        }
    })
}
