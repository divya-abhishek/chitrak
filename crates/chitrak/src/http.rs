//! A small web server for one person on this computer.
//!
//! It listens on 127.0.0.1 only. Every address starts with a random token, and a request
//! that names another host is refused, so that a website cannot reach it through the browser.
use std::hash::{BuildHasher, RandomState};
use std::io::{Read, Seek, SeekFrom, Write};
use std::net::{Ipv4Addr, Shutdown, SocketAddrV4, TcpListener, TcpStream};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

const MAX_HEAD: usize = 16 << 10;
/// Browsers use 6 connections. The rest is room for requests that hang.
const MAX_OPEN: usize = 64;
const PATIENCE: Duration = Duration::from_secs(10);

pub struct Request {
    pub post: bool,
    /// What follows the token, without the part after `?`.
    pub path: String,
    query: String,
    range: Option<String>,
    pub body: Vec<u8>,
}

impl Request {
    /// A value from the part of the address after `?`.
    pub fn query(&self, name: &str) -> Option<String> {
        self.query
            .split('&')
            .filter_map(|p| p.split_once('='))
            .find(|(n, _)| *n == name)
            .and_then(|(_, v)| decode(v))
    }
}

/// Reads `%20` and the like.
fn decode(text: &str) -> Option<String> {
    let (mut out, mut bytes) = (vec![], text.bytes());
    while let Some(b) = bytes.next() {
        out.push(if b == b'%' {
            let digits = [bytes.next()?, bytes.next()?].map(|d| (d as char).to_digit(16));
            (digits[0]? * 16 + digits[1]?) as u8
        } else {
            b
        });
    }
    String::from_utf8(out).ok()
}

pub enum Body {
    Bytes(Vec<u8>),
    File(std::fs::File),
}

pub struct Reply {
    pub status: u16,
    pub kind: &'static str,
    pub body: Body,
}

impl Reply {
    pub fn ok(kind: &'static str, body: impl Into<Vec<u8>>) -> Reply {
        let body = Body::Bytes(body.into());
        Reply {
            status: 200,
            kind,
            body,
        }
    }

    pub fn json(status: u16, value: &serde_json::Value) -> Reply {
        Reply {
            status,
            ..Reply::ok("application/json", value.to_string())
        }
    }

    pub fn error(status: u16, message: &str) -> Reply {
        let errors = serde_json::json!([{ "line": 0, "message": message, "fix": "" }]);
        Reply::json(status, &serde_json::json!({ "errors": errors }))
    }
}

pub struct Server {
    listener: TcpListener,
    host: String,
    /// The start of every path: the token between slashes.
    base: String,
}

/// 128 bits that nobody can guess. The standard library takes the keys of its hashes from the
/// random numbers of the operating system, and a hash gives nothing away about its key.
fn token() -> String {
    let state = RandomState::new();
    format!("{:016x}{:016x}", state.hash_one(1), state.hash_one(2))
}

impl Server {
    pub fn open() -> std::io::Result<Server> {
        // The system chooses a free port.
        let listener = TcpListener::bind(SocketAddrV4::new(Ipv4Addr::LOCALHOST, 0))?;
        Ok(Server {
            host: listener.local_addr()?.to_string(),
            listener,
            base: format!("/{}/", token()),
        })
    }

    pub fn address(&self) -> String {
        format!("http://{}{}", self.host, self.base)
    }

    /// Answers requests for as long as the program runs. `limit` is how much a request may send.
    pub fn run(
        self,
        limit: impl Fn(&str) -> u64 + Send + Sync + 'static,
        answer: impl Fn(&Request) -> Reply + Send + Sync + 'static,
    ) {
        let open = Arc::new(AtomicUsize::new(0));
        let all = Arc::new((self.host, self.base, limit, answer));
        for stream in self.listener.incoming().flatten() {
            let guard = Count(open.clone());
            if open.fetch_add(1, Ordering::Relaxed) >= MAX_OPEN {
                continue;
            }
            let all = all.clone();
            // Without a thread the connection closes, and the page asks again.
            let _ = std::thread::Builder::new().spawn(move || {
                let _guard = guard;
                let (host, base, limit, answer) = &*all;
                talk(stream, host, base, limit, answer);
            });
        }
    }
}

struct Count(Arc<AtomicUsize>);

impl Drop for Count {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::Relaxed);
    }
}

fn talk(
    mut stream: TcpStream,
    host: &str,
    base: &str,
    limit: &dyn Fn(&str) -> u64,
    answer: &dyn Fn(&Request) -> Reply,
) {
    let _ = stream.set_read_timeout(Some(PATIENCE));
    let _ = stream.set_write_timeout(Some(PATIENCE * 6));
    let _ = stream.set_nodelay(true);
    let (reply, range) = match read(&mut stream, host, base, limit) {
        Ok(request) => (answer(&request), request.range),
        Err(Some((status, message))) => (Reply::error(status, message), None),
        Err(None) => return,
    };
    if send(&mut stream, reply, range.as_deref()).is_ok() {
        // Closing with unread data would cut the answer off.
        let _ = stream.shutdown(Shutdown::Write);
        let _ = stream.set_read_timeout(Some(Duration::from_millis(500)));
        let (mut rest, start) = ([0; 8192], Instant::now());
        while start.elapsed().as_secs() < 2 && stream.read(&mut rest).is_ok_and(|n| n > 0) {}
    }
}

type Refusal = Option<(u16, &'static str)>;

/// Reads one request. `None` as an error means that nobody waits for an answer.
fn read(
    stream: &mut TcpStream,
    host: &str,
    base: &str,
    limit: &dyn Fn(&str) -> u64,
) -> Result<Request, Refusal> {
    let bad = |message| Some((400, message));
    let (mut data, mut part, start) = (vec![], [0; 4096], Instant::now());
    let end = loop {
        if let Some(i) = data.windows(4).position(|w| w == b"\r\n\r\n") {
            break i;
        }
        if data.len() > MAX_HEAD {
            return Err(Some((431, "the request is too long")));
        }
        match stream.read(&mut part) {
            Ok(n) if n > 0 && start.elapsed() < PATIENCE => data.extend_from_slice(&part[..n]),
            _ => return Err(None),
        }
    };
    let body = data.split_off(end + 4);
    let head = std::str::from_utf8(&data[..end]).map_err(|_| bad("the request is not text"))?;
    let mut lines = head.split("\r\n");
    let first: Vec<&str> = lines.next().unwrap_or("").split(' ').collect();
    let [method, target, "HTTP/1.1" | "HTTP/1.0"] = first[..] else {
        return Err(bad("this is not a web request"));
    };
    let (mut hosts, mut lengths, mut origin, mut range) = (vec![], vec![], None, None);
    for line in lines {
        let (name, value) = line.split_once(':').ok_or(bad("a header has no colon"))?;
        let value = value.trim();
        match name.to_ascii_lowercase().as_str() {
            "host" => hosts.push(value),
            "content-length" => lengths.push(value),
            "origin" => origin = Some(value),
            "range" => range = Some(value.to_string()),
            "transfer-encoding" => return Err(bad("send a Content-Length instead")),
            _ => {}
        }
    }
    match hosts[..] {
        [h] if h == host => {}
        [_, _, ..] => return Err(bad("the request names two hosts")),
        _ => return Err(Some((403, "this address belongs to another host"))),
    }
    if origin.is_some_and(|o| o.strip_prefix("http://") != Some(host)) {
        return Err(Some((403, "the request comes from another website")));
    }
    let nothing = Some((404, "there is nothing here"));
    let target = target.strip_prefix(base).ok_or(nothing)?;
    let (path, query) = target.split_once('?').unwrap_or((target, ""));
    let post = match method {
        "GET" => false,
        "POST" => true,
        _ => return Err(Some((405, "use GET or POST"))),
    };
    let length = match lengths[..] {
        [] => 0,
        [one] if one.bytes().all(|b| b.is_ascii_digit()) => {
            one.parse::<u64>().map_err(|_| bad("the length is wrong"))?
        }
        _ => return Err(bad("the length is wrong")),
    };
    if length > limit(path) {
        return Err(Some((413, "this is too large")));
    }
    let mut body = body;
    body.truncate(length as usize);
    // Memory grows with what arrives, not with what was promised.
    let left = length - body.len() as u64;
    let got = stream.take(left).read_to_end(&mut body);
    if !got.is_ok_and(|n| n as u64 == left) {
        return Err(None);
    }
    Ok(Request {
        post,
        path: path.into(),
        query: query.into(),
        range,
        body,
    })
}

/// The first and last byte that `Range` asks for, or `Err` when they are past the end.
fn part(range: &str, length: u64) -> Option<Result<(u64, u64), ()>> {
    let (a, b) = range.strip_prefix("bytes=")?.split_once('-')?;
    let last = length.checked_sub(1)?;
    Some(match (a.parse::<u64>().ok(), b.parse::<u64>().ok()) {
        (Some(a), _) if a > last => Err(()),
        (Some(a), Some(b)) if a <= b => Ok((a, b.min(last))),
        (Some(a), None) if b.is_empty() => Ok((a, last)),
        (None, Some(n)) if a.is_empty() && n > 0 => Ok((length.saturating_sub(n), last)),
        _ => return None,
    })
}

fn send(stream: &mut TcpStream, reply: Reply, range: Option<&str>) -> std::io::Result<()> {
    let length = match &reply.body {
        Body::Bytes(b) => b.len() as u64,
        Body::File(f) => f.metadata()?.len(),
    };
    let (mut status, mut more, mut first, mut size) = (reply.status, String::new(), 0, length);
    if let Body::File(_) = reply.body {
        more = "Accept-Ranges: bytes\r\n".into();
        match range.and_then(|r| part(r, length)) {
            Some(Ok((a, b))) => {
                (status, first, size) = (206, a, b - a + 1);
                more += &format!("Content-Range: bytes {a}-{b}/{length}\r\n");
            }
            Some(Err(())) => {
                (status, size) = (416, 0);
                more += &format!("Content-Range: bytes */{length}\r\n");
            }
            None => {}
        }
    }
    let word = if status < 400 { "OK" } else { "Refused" };
    let head = format!(
        "HTTP/1.1 {status} {word}\r\n\
         Content-Type: {}\r\nContent-Length: {size}\r\n{more}\
         Connection: close\r\n\
         Cache-Control: no-store\r\n\
         Content-Security-Policy: default-src 'none'; script-src 'self'; style-src 'self'; \
         img-src 'self' blob:; media-src 'self'; connect-src 'self'; base-uri 'none'; \
         form-action 'none'; frame-ancestors 'none'\r\n\
         Cross-Origin-Resource-Policy: same-origin\r\n\
         Referrer-Policy: no-referrer\r\n\
         X-Content-Type-Options: nosniff\r\n\r\n",
        reply.kind
    );
    stream.write_all(head.as_bytes())?;
    match reply.body {
        Body::Bytes(b) => stream.write_all(&b),
        Body::File(mut f) => {
            f.seek(SeekFrom::Start(first))?;
            std::io::copy(&mut f.take(size), stream).map(|_| ())
        }
    }
}
