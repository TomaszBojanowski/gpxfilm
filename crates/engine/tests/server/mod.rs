// SPDX-License-Identifier: GPL-3.0-or-later

//! A server of tiles and map data on this computer, for the tests.

use std::io::{BufRead, BufReader, Cursor, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

pub(crate) struct Server {
    pub(crate) address: String,
    asked: Arc<Mutex<Vec<Asked>>>,
}

#[derive(Clone)]
pub(crate) struct Asked {
    pub(crate) path: String,
    pub(crate) user_agent: String,
    pub(crate) body: String,
}

pub(crate) struct Reply {
    status: u16,
    body: Vec<u8>,
    delay: Duration,
    // Before each part of the body.
    part_delay: Duration,
}

impl Reply {
    pub(crate) fn with(body: impl Into<Vec<u8>>) -> Self {
        Self {
            status: 200,
            body: body.into(),
            delay: Duration::ZERO,
            part_delay: Duration::ZERO,
        }
    }

    pub(crate) fn error(status: u16) -> Self {
        Self {
            status,
            ..Self::with("")
        }
    }

    // An answer that comes in eight parts, each after a pause.
    pub(crate) fn slow(body: impl Into<Vec<u8>>, part_delay: Duration) -> Self {
        Self {
            part_delay,
            ..Self::with(body)
        }
    }

    // An answer that comes later than any test waits.
    pub(crate) fn silence() -> Self {
        Self {
            delay: Duration::from_secs(30),
            ..Self::with("")
        }
    }
}

impl Server {
    // A server that answers each question with what `reply` makes of it.
    pub(crate) fn start(reply: impl Fn(&Asked) -> Reply + Send + Sync + 'static) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = format!("http://{}", listener.local_addr().unwrap());
        let asked = Arc::new(Mutex::new(Vec::new()));
        let (heard, reply) = (Arc::clone(&asked), Arc::new(reply));
        thread::spawn(move || {
            for stream in listener.incoming() {
                let (heard, reply) = (Arc::clone(&heard), Arc::clone(&reply));
                thread::spawn(move || {
                    let stream = stream.unwrap();
                    let question = read(&stream);
                    heard.lock().unwrap().push(question.clone());
                    write(stream, &reply(&question));
                });
            }
        });
        Self { address, asked }
    }

    pub(crate) fn asked(&self) -> Vec<Asked> {
        self.asked.lock().unwrap().clone()
    }
}

// A tile of the terrain model around the tracks of the fixtures; none
// elsewhere.
pub(crate) fn terrain(asked: &Asked) -> Reply {
    let cache = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../tests/fixtures/cache/dem"
    );
    std::fs::read(format!("{cache}{}", asked.path)).map_or_else(|_| Reply::error(404), Reply::with)
}

// A tile of the terrain model for a plain 1000 m high, the same everywhere.
pub(crate) fn plain(_: &Asked) -> Reply {
    // Red counts 256 m, green 1 m, from -32768 m.
    let tile = image::RgbImage::from_pixel(512, 512, image::Rgb([131, 232, 0]));
    let mut webp = Cursor::new(Vec::new());
    tile.write_to(&mut webp, image::ImageFormat::WebP).unwrap();
    Reply::with(webp.into_inner())
}

fn read(stream: &TcpStream) -> Asked {
    let mut lines = BufReader::new(stream);
    let mut line = || {
        let mut text = String::new();
        lines.read_line(&mut text).unwrap();
        text.trim_end().to_owned()
    };
    let path = line().split(' ').nth(1).unwrap().to_owned();
    let (mut user_agent, mut length) = (String::new(), 0);
    loop {
        let header = line();
        let Some((name, value)) = header.split_once(": ") else {
            break;
        };
        match name.to_lowercase().as_str() {
            "user-agent" => value.clone_into(&mut user_agent),
            "content-length" => length = value.parse().unwrap(),
            _ => {}
        }
    }
    let mut body = vec![0; length];
    lines.read_exact(&mut body).unwrap();
    Asked {
        path,
        user_agent,
        body: String::from_utf8(body).unwrap(),
    }
}

fn write(mut stream: TcpStream, reply: &Reply) {
    thread::sleep(reply.delay);
    let head = format!(
        "HTTP/1.1 {} \r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        reply.status,
        reply.body.len()
    );
    // A client that was stopped does not read its answer.
    if reply.part_delay.is_zero() {
        let _ = stream.write_all(&[head.as_bytes(), &reply.body].concat());
        return;
    }
    let _ = stream.write_all(head.as_bytes());
    for part in reply.body.chunks(reply.body.len().div_ceil(8).max(1)) {
        thread::sleep(reply.part_delay);
        let _ = stream.write_all(part);
    }
}
