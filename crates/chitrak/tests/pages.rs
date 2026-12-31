//! The local pages: `preview` and the start page. Everything here talks to the real program.
use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpStream;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

use serde_json::{Value, json};

const FONT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/templates/shared/Inter.ttf");

struct Site {
    child: Child,
    host: String,
    /// The secret part of the address, with a slash on both sides.
    base: String,
}

impl Drop for Site {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

struct Reply {
    status: u16,
    head: String,
    body: Vec<u8>,
}

impl Reply {
    fn json(&self) -> Value {
        serde_json::from_slice(&self.body).unwrap_or_else(|e| {
            panic!(
                "{e}: {} {}",
                self.status,
                String::from_utf8_lossy(&self.body)
            )
        })
    }
}

/// Sends exactly these bytes and reads until the connection closes.
fn raw(host: &str, bytes: &[u8]) -> Reply {
    let mut s = TcpStream::connect(host).unwrap();
    s.set_read_timeout(Some(Duration::from_secs(60))).unwrap();
    // The server may answer and close before it has read everything.
    let _ = s.write_all(bytes);
    let mut all = vec![];
    let _ = s.read_to_end(&mut all);
    let cut = all.windows(4).position(|w| w == b"\r\n\r\n");
    let cut = cut.unwrap_or_else(|| panic!("no answer: {:?}", String::from_utf8_lossy(&all)));
    let head = String::from_utf8(all[..cut].to_vec()).unwrap();
    Reply {
        status: head[9..12].parse().unwrap(),
        body: all[cut + 4..].to_vec(),
        head,
    }
}

impl Site {
    fn start(args: &[&str]) -> Site {
        let mut child = Command::new(env!("CARGO_BIN_EXE_chitrak"))
            .args(args)
            .arg("--no-open")
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let mut lines = BufReader::new(child.stdout.take().unwrap()).lines();
        let address = loop {
            let line = lines.next().expect("the program ended").unwrap();
            if let Some(i) = line.find("http://") {
                break line[i + 7..].trim().to_string();
            }
        };
        let (host, path) = address.split_once('/').unwrap();
        Site {
            child,
            host: host.into(),
            base: format!("/{path}"),
        }
    }

    fn send(&self, method: &str, path: &str, more: &str, body: &[u8]) -> Reply {
        let head = format!(
            "{method} {}{path} HTTP/1.1\r\nHost: {}\r\nContent-Length: {}\r\n{more}\r\n",
            self.base,
            self.host,
            body.len()
        );
        raw(&self.host, &[head.as_bytes(), body].concat())
    }

    fn get(&self, path: &str) -> Reply {
        self.send("GET", path, "", b"")
    }

    fn post(&self, path: &str, body: &Value) -> Reply {
        self.send("POST", path, "", body.to_string().as_bytes())
    }

    fn state(&self) -> Value {
        self.get("state").json()
    }

    fn until(&self, what: &str, ready: impl Fn(&Value) -> bool) -> Value {
        let start = Instant::now();
        loop {
            let state = self.state();
            if ready(&state) {
                return state;
            }
            assert!(start.elapsed().as_secs() < 90, "never {what}: {state:#}");
            std::thread::sleep(Duration::from_millis(100));
        }
    }
}

/// An empty folder with one scene in it.
fn scene(name: &str, body: &str) -> PathBuf {
    let dir = folder(name);
    let file = dir.join("shot.scene");
    std::fs::write(&file, body).unwrap();
    file
}

fn folder(name: &str) -> PathBuf {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR"))
        .join("pages")
        .join(name);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn preview(file: &Path) -> Site {
    Site::start(&["preview", file.to_str().unwrap()])
}

fn starter(dir: &Path) -> Site {
    Site::start(&["start", "--folder", dir.to_str().unwrap()])
}

fn picture(data: &[u8]) -> ([u32; 2], Vec<u8>) {
    let mut reader = png::Decoder::new(std::io::Cursor::new(data))
        .read_info()
        .unwrap();
    let mut out = vec![0; reader.output_buffer_size().unwrap()];
    let info = reader.next_frame(&mut out).unwrap();
    ([info.width, info.height], out)
}

const BOX: &str = "size 200x100 fps 30 length 2s\nbox size 200x100 fill #FF5A00\n";

#[test]
fn only_this_computer_with_the_secret_address_gets_in() {
    let site = preview(&scene("secret", BOX));
    assert!(site.host.starts_with("127.0.0.1:"), "{}", site.host);
    // 128 bits, and another one every time.
    let token = site.base.trim_matches('/');
    assert!(token.len() == 32 && token.chars().all(|c| c.is_ascii_hexdigit()));
    assert_ne!(preview(&scene("secret-2", BOX)).base, site.base);

    let page = site.get("");
    assert_eq!(page.status, 200);
    for rule in [
        "Content-Security-Policy: default-src 'none'",
        "Referrer-Policy: no-referrer",
        "X-Content-Type-Options: nosniff",
        "Cache-Control: no-store",
    ] {
        assert!(page.head.contains(rule), "{rule}\n{}", page.head);
    }
    let ask =
        |line: &str, head: &str| raw(&site.host, format!("{line}\r\n{head}\r\n").as_bytes()).status;
    let (host, base) = (&site.host, &site.base);
    let good = format!("Host: {host}\r\n");
    assert_eq!(ask(&format!("GET {base}state HTTP/1.1"), &good), 200);
    let wrong = "/0123456789abcdef0123456789abcdef/state";
    for path in ["/", "/state", wrong, "//state", "/..%2f"] {
        assert_eq!(ask(&format!("GET {path} HTTP/1.1"), &good), 404, "{path}");
    }
    // Another name for this computer is how a website would get around the browser's rules.
    let port = host.split_once(':').unwrap().1;
    for other in [
        "evil.example".to_string(),
        format!("evil.example:{port}"),
        format!("localhost:{port}"),
        "127.0.0.1".into(),
    ] {
        assert_eq!(
            ask(
                &format!("GET {base}state HTTP/1.1"),
                &format!("Host: {other}\r\n")
            ),
            403,
            "{other}"
        );
    }
    assert_eq!(ask(&format!("GET {base}state HTTP/1.1"), ""), 403);
    assert_eq!(
        ask(
            &format!("GET {base}state HTTP/1.1"),
            &format!("{good}{good}")
        ),
        400
    );
    let from = |o: &str| format!("{good}Origin: {o}\r\nContent-Length: 2\r\n");
    assert_eq!(
        ask(
            &format!("POST {base}set HTTP/1.1"),
            &from("https://evil.example")
        ),
        403
    );
}

#[test]
fn broken_and_slow_requests_do_no_harm() {
    let site = preview(&scene("broken", BOX));
    let good = format!("Host: {}\r\n", site.host);
    let base = &site.base;
    // Connections that never finish.
    let slow: Vec<_> = (0..20)
        .map(|_| {
            let mut s = TcpStream::connect(&site.host).unwrap();
            s.write_all(b"GET / HT").unwrap();
            s
        })
        .collect();
    assert_eq!(raw(&site.host, b"\r\n\r\n").status, 400);
    assert_eq!(raw(&site.host, b"\xff\xfe\r\n\r\n").status, 400);
    let long = format!(
        "GET {base} HTTP/1.1\r\n{good}X: {}\r\n\r\n",
        "a".repeat(100_000)
    );
    assert_eq!(raw(&site.host, long.as_bytes()).status, 431);
    for length in ["99999999999999999999", "-1", "abc", "9999999"] {
        let r = format!("POST {base}set HTTP/1.1\r\n{good}Content-Length: {length}\r\n\r\n");
        let status = raw(&site.host, r.as_bytes()).status;
        assert!([400, 413].contains(&status), "{length}: {status}");
    }
    let r = format!("POST {base}set HTTP/1.1\r\n{good}Transfer-Encoding: chunked\r\n\r\n0\r\n\r\n");
    assert_eq!(raw(&site.host, r.as_bytes()).status, 400);
    assert_eq!(site.send("DELETE", "state", "", b"").status, 405);
    assert_eq!(site.send("POST", "set", "", b"{not json").status, 400);
    for q in ["frame", "frame?n=60", "frame?n=-1", "frame?n=x"] {
        assert_eq!(site.get(q).status, 400, "{q}");
    }
    assert_eq!(site.state()["project"]["frames"], 60);
    drop(slow);
}

#[test]
fn a_frame_is_what_render_draws() {
    let text = "size 1920x1080 fps 30 length 2s\nbackground #102030\nbox size 300x300 fill #FF5A00\n  x: 0s 0, 2s 1600\n";
    let file = scene("frame", text);
    let site = preview(&file);
    let state = site.state();
    let p = &state["project"];
    assert_eq!(
        (&p["frames"], &p["size"]),
        (&json!(60), &json!([1920, 1080]))
    );
    let seen = picture(&site.get("frame?n=31").body);
    let out = file.with_file_name("out.png");
    let done = Command::new(env!("CARGO_BIN_EXE_chitrak"))
        .args([
            "render",
            file.to_str().unwrap(),
            "--frame",
            "31",
            "--size",
            "960x540",
            "-o",
        ])
        .arg(&out)
        .output()
        .unwrap();
    assert!(done.status.success());
    let drawn = picture(&std::fs::read(out).unwrap());
    assert_eq!(seen.0, [960, 540]);
    assert!(seen.1 == drawn.1);
}

#[test]
fn saving_the_scene_shows_the_change() {
    let file = scene("reload", BOX);
    let site = preview(&file);
    let first = site.state();
    let old = site.get("frame?n=0").body;
    std::fs::write(&file, BOX.replace("#FF5A00", "#00FF00")).unwrap();
    let second = site.until("changed", |s| {
        s["project"]["version"] != first["project"]["version"]
    });
    let (_, pixels) = picture(&site.get("frame?n=0").body);
    assert_eq!(pixels[..3], [0, 255, 0]);
    assert_ne!(old, site.get("frame?n=0").body);

    // A mistake is explained, and the last good picture stays.
    std::fs::write(&file, BOX.replace("fill", "fil")).unwrap();
    let broken = site.until("broken", |s| s["project"]["errors"][0].is_object());
    let e = &broken["project"]["errors"][0];
    assert_eq!(e["line"], 2, "{e}");
    assert!(e["fix"].as_str().unwrap().contains("fill"), "{e}");
    let (_, pixels) = picture(&site.get("frame?n=0").body);
    assert_eq!(pixels[..3], [0, 255, 0]);

    std::fs::write(&file, BOX).unwrap();
    let good = site.until("repaired", |s| {
        s["project"]["errors"].as_array().unwrap().is_empty()
    });
    assert_ne!(good["project"]["version"], second["project"]["version"]);
}

#[test]
fn preview_never_changes_the_scene() {
    let text = "size 200x100 fps 30 length 1s\nlet paint = #FF5A00\nbox size 200x100 fill paint\n";
    let file = scene("untouched", text);
    let site = preview(&file);
    assert_eq!(site.post("set", &json!({ "paint": "#0000FF" })).status, 200);
    assert_eq!(picture(&site.get("frame?n=0").body).1[..3], [0, 0, 255]);
    assert_eq!(std::fs::read_to_string(&file).unwrap(), text);
    let up = site.send("POST", "file?field=paint&name=a.png", "", b"x");
    assert_eq!(up.status, 400);
}

#[test]
fn a_scene_that_cannot_be_opened_is_explained_on_the_page() {
    let site = preview(&scene(
        "missing",
        "size 9x9 fps 30 length 1s\nimage \"a.png\"\n",
    ));
    let state = site.state();
    let e = state["project"]["errors"][0]["message"].as_str().unwrap();
    assert!(e.contains("a.png"), "{e}");
    assert_eq!(site.get("frame?n=0").status, 400);
}

#[test]
fn a_template_becomes_a_video_with_new_words() {
    let dir = folder("start");
    let site = starter(&dir);
    let state = site.state();
    assert!(state["project"].is_null());
    let names: Vec<_> = state["templates"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| t["name"].clone())
        .collect();
    assert_eq!(names.len(), 6);
    for t in &names {
        let r = site.get(&format!("template/{}.png", t.as_str().unwrap()));
        assert_eq!((r.status, picture(&r.body).0[0]), (200, 480));
    }
    assert_eq!(
        site.post("new", &json!({ "template": "title-card" }))
            .status,
        200
    );
    let state = site.state();
    let field = |s: &Value, name: &str| {
        let all = s["project"]["fields"].as_array().unwrap().clone();
        all.into_iter().find(|f| f["name"] == name).unwrap()["value"].clone()
    };
    let words = "Priya \"the\" baker\\";
    assert_ne!(field(&state, "headline"), words);
    assert_eq!(site.post("set", &json!({ "headline": words })).status, 200);
    assert_eq!(field(&site.state(), "headline"), words);
    // It is saved in the project, not only shown.
    let project = dir.join("Title card 1/project.scene");
    let text = std::fs::read_to_string(&project).unwrap();
    assert!(
        text.contains(r#"let headline = "Priya \"the\" baker\\""#),
        "{text}"
    );

    assert_eq!(
        site.post("render", &json!({ "quality": "draft" })).status,
        200
    );
    let done = site.until("rendered", |s| s["render"]["status"] == "done");
    let file = done["render"]["file"].as_str().unwrap();
    assert_eq!(file, "Title card 1.mp4");
    let made = std::fs::read(dir.join("Title card 1").join(file)).unwrap();
    let all = site.get("result");
    assert!((all.status, &all.body) == (200, &made));
    // Players ask for parts of a video.
    let part = site.send("GET", "result", "Range: bytes=4-7\r\n", b"");
    assert_eq!((part.status, &part.body[..]), (206, &b"ftyp"[..]));
    assert!(
        part.head
            .contains(&format!("Content-Range: bytes 4-7/{}", made.len()))
    );
    let past = format!("Range: bytes={}-\r\n", made.len());
    assert_eq!(site.send("GET", "result", &past, b"").status, 416);

    // A second video does not replace the first.
    assert_eq!(
        site.post("render", &json!({ "quality": "draft" })).status,
        200
    );
    let done = site.until("rendered again", |s| s["render"]["status"] == "done");
    assert_eq!(done["render"]["file"], "Title card 1 (2).mp4");
}

#[test]
fn a_dropped_file_stays_inside_the_project() {
    let dir = folder("drop");
    let site = starter(&dir);
    site.post("new", &json!({ "template": "logo-reveal" }));
    let svg = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 9 9"><rect width="9" height="9" fill="#0f0"/></svg>"##;
    let drop = |name: &str, data: &[u8]| {
        site.send("POST", &format!("file?field=logo&name={name}"), "", data)
    };
    let r = drop("..%2F..%5C..%2Fevil%00.svg", svg);
    assert_eq!(r.status, 200, "{}", r.json());
    let home = dir.join("Logo reveal 1");
    let fields = site.state()["project"]["fields"].clone();
    let logo = fields
        .as_array()
        .unwrap()
        .iter()
        .find(|f| f["name"] == "logo")
        .unwrap()["value"]
        .clone();
    assert!(home.join(logo.as_str().unwrap()).is_file(), "{logo}");
    assert!(!logo.as_str().unwrap().contains(['/', '\\', ':']));
    let outside: Vec<_> = std::fs::read_dir(&dir)
        .unwrap()
        .flatten()
        .map(|f| f.file_name())
        .collect();
    assert_eq!(outside, ["Logo reveal 1"]);

    // The project's own files are never replaced, and wrong kinds are refused.
    let scene = std::fs::read(home.join("project.scene")).unwrap();
    assert_eq!(drop("project.scene", b"x").status, 400);
    assert_eq!(drop("a.exe", b"x").status, 400);
    assert_eq!(
        site.send("POST", "file?field=headline&name=a.svg", "", svg)
            .status,
        400
    );
    assert_eq!(std::fs::read(home.join("project.scene")).unwrap(), scene);
    // Names that Windows keeps for devices.
    assert_eq!(drop("con.svg", svg).status, 200);
    // A damaged file is explained and not kept.
    let before = site.state()["project"]["fields"].clone();
    assert_eq!(drop("bad.png", b"not a picture").status, 400);
    assert_eq!(site.state()["project"]["fields"], before);
    assert!(!home.join("bad.png").exists());
}

#[test]
fn projects_are_found_again_and_names_cannot_leave_the_folder() {
    let dir = folder("again");
    std::fs::write(dir.join("secret.scene"), BOX).unwrap();
    starter(&dir).post("new", &json!({ "template": "name-tag" }));
    let site = starter(&dir);
    assert_eq!(site.state()["projects"], json!(["Name tag 1"]));
    for bad in [
        "../again/Name tag 1",
        "..",
        "",
        "C:\\",
        "Name tag 1/.",
        "nothing",
    ] {
        assert_eq!(
            site.post("open", &json!({ "project": bad })).status,
            400,
            "{bad}"
        );
    }
    assert_eq!(site.post("new", &json!({ "template": "../x" })).status, 400);
    assert_eq!(
        site.post("open", &json!({ "project": "Name tag 1" }))
            .status,
        200
    );
    assert_eq!(site.state()["project"]["name"], "Name tag 1");
    // Transparent scenes become a folder of pictures, because MP4 cannot be transparent.
    assert_eq!(site.state()["project"]["makes"], "pictures");
    site.post("close", &json!({}));
    assert!(site.state()["project"].is_null());
}

#[test]
fn a_render_can_be_stopped() {
    let body = "size 1920x1080 fps 60 length 600s\nbox size 9x9 blur 20 fill #FFFFFF\n  x: 0s 0, 600s 900\n";
    let file = scene("stop", body);
    let site = preview(&file);
    assert_eq!(site.post("render", &json!({})).status, 200);
    // One at a time.
    assert_eq!(site.post("render", &json!({})).status, 400);
    site.until("started", |s| s["render"]["done"].as_u64() > Some(0));
    assert_eq!(site.post("stop", &json!({})).status, 200);
    let state = site.until("stopped", |s| s["render"]["status"] != "working");
    assert_eq!(state["render"]["status"], "stopped");
    let left: Vec<_> = std::fs::read_dir(file.parent().unwrap())
        .unwrap()
        .flatten()
        .map(|f| f.file_name())
        .collect();
    assert_eq!(left, ["shot.scene"]);
}

#[test]
fn every_template_is_ready_to_use() {
    let dir = folder("templates");
    let names = [
        "title-card",
        "name-tag",
        "logo-reveal",
        "photo-story",
        "product-spin",
        "phone-offer",
    ];
    for name in names {
        let to = dir.join(name);
        let run = |args: &[&str]| {
            let done = Command::new(env!("CARGO_BIN_EXE_chitrak"))
                .args(args)
                .output()
                .unwrap();
            let said = String::from_utf8_lossy(&done.stderr).into_owned();
            assert!(done.status.success(), "{name}: {said}");
        };
        let to = to.to_str().unwrap();
        run(&["new", name, to]);
        run(&["check", &format!("{to}/project.scene")]);
        let text = std::fs::read_to_string(format!("{to}/project.scene")).unwrap();
        let fields = chitrak_scene::fields(&text);
        assert!((3..=12).contains(&fields.len()), "{name}: {}", fields.len());
        // Every field is used: another value changes the scene.
        let plain = chitrak_scene::Scene::parse(&text, &[]).unwrap().to_json();
        for f in fields {
            let other = match f.kind {
                "color" => "#123456".to_string(),
                "value" => format!("9{}", f.value),
                _ => format!("other-{}", f.value),
            };
            let set = [(f.name.clone(), other)];
            let new = chitrak_scene::Scene::parse(&text, &set).unwrap().to_json();
            assert_ne!(new, plain, "{name}: {} is not used", f.name);
        }
        // An existing folder is left alone.
        let again = Command::new(env!("CARGO_BIN_EXE_chitrak"))
            .args(["new", name, to])
            .output()
            .unwrap();
        assert_eq!(again.status.code(), Some(2));
    }
    assert!(Path::new(FONT).is_file());
}

#[test]
fn refused_words_are_kept_until_they_fit() {
    let dir = folder("refused");
    let site = starter(&dir);
    site.post("new", &json!({ "template": "title-card" }));
    let words = "नमस्ते";
    let value = |name: &str| {
        let state = site.state();
        let all = state["project"]["fields"].as_array().unwrap().clone();
        let field = all.into_iter().find(|f| f["name"] == name).unwrap();
        field["value"].clone()
    };
    // Inter has no Hindi letters.
    let no = site.post("set", &json!({ "headline": words }));
    assert_eq!(no.status, 400);
    assert_eq!(value("headline"), "Fresh Press");
    assert_eq!(site.state()["project"]["refused"], json!(["headline"]));
    // The video would not say what the page says.
    assert_eq!(site.post("render", &json!({})).status, 400);
    // Another change is saved without them.
    assert_eq!(site.post("set", &json!({ "subtitle": "New" })).status, 200);
    assert_eq!(
        (value("subtitle"), value("headline")),
        (json!("New"), json!("Fresh Press"))
    );
    assert_eq!(site.state()["project"]["refused"], json!(["headline"]));
    // With letters that fit they are used.
    let font = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../suites/assets/fonts/NotoSansDevanagari.ttf"
    );
    let font = std::fs::read(font).unwrap();
    let up = site.send("POST", "file?field=letters&name=Hindi.ttf", "", &font);
    assert_eq!(up.status, 200, "{}", up.json());
    assert_eq!(
        (value("letters"), value("headline")),
        (json!("Hindi.ttf"), json!(words))
    );
    assert_eq!(site.state()["project"]["refused"], json!([]));
}

#[test]
fn a_change_from_another_project_is_refused() {
    let dir = folder("tabs");
    let site = starter(&dir);
    site.post("new", &json!({ "template": "title-card" }));
    site.post("new", &json!({ "template": "logo-reveal" }));
    // A page that still shows the first project sends what was typed there.
    let blue = json!({ "background-colour": "#0000FF" });
    let scene = |name: &str| std::fs::read(dir.join(name).join("project.scene")).unwrap();
    let before = (scene("Title card 1"), scene("Logo reveal 1"));
    for path in [
        "set?project=Title%20card%201",
        "render?project=Title%20card%201",
    ] {
        let late = site.post(path, &blue);
        assert_eq!(late.status, 400, "{path}");
        let e = late.json()["errors"][0]["message"].to_string();
        assert!(e.contains("Logo reveal 1"), "{e}");
    }
    let font = std::fs::read(FONT).unwrap();
    let late = "file?project=Title%20card%201&field=letters&name=b.ttf";
    assert_eq!(site.send("POST", late, "", &font).status, 400);
    assert!(before == (scene("Title card 1"), scene("Logo reveal 1")));
    assert_eq!(
        site.post("set?project=Logo%20reveal%201", &blue).status,
        200
    );
}

#[test]
fn an_empty_field_is_explained_without_code() {
    let dir = folder("empty");
    let site = starter(&dir);
    site.post("new", &json!({ "template": "title-card" }));
    let no = site.post("set", &json!({ "subtitle": " " }));
    let e = no.json()["errors"][0].clone();
    assert_eq!(no.status, 400);
    assert!(!e["fix"].as_str().unwrap().contains("fill"), "{e}");
}

#[test]
fn a_value_typed_in_preview_gives_way_to_the_file() {
    let text = "size 200x100 fps 30 length 1s\nlet paint = #FF5A00\nlet back = #000000\nbackground back\nbox size 200x100 fill paint\n";
    let file = scene("gives-way", text);
    let site = preview(&file);
    let paint = |s: &Value| s["project"]["fields"][0]["value"].clone();
    assert_eq!(site.post("set", &json!({ "paint": "#0000FF" })).status, 200);
    let version = |s: &Value| s["project"]["version"].clone();
    let first = version(&site.state());
    // Another line changed: what was typed stays.
    std::fs::write(&file, text.replace("back = #000000", "back = #111111")).unwrap();
    let state = site.until("changed", |s| version(s) != first);
    assert_eq!(paint(&state), "#0000FF");
    // Its own line changed: the file counts.
    std::fs::write(&file, text.replace("#FF5A00", "#00FF00")).unwrap();
    let second = version(&state);
    let state = site.until("changed", |s| version(s) != second);
    assert_eq!(paint(&state), "#00FF00");
}

#[test]
fn a_name_with_a_space_at_its_end_works() {
    let dir = folder("space");
    let to = dir.join("trail ");
    let done = Command::new(env!("CARGO_BIN_EXE_chitrak"))
        .args(["new", "title-card"])
        .arg(&to)
        .output()
        .unwrap();
    assert!(
        done.status.success(),
        "{}",
        String::from_utf8_lossy(&done.stderr)
    );
    assert!(dir.join("trail/project.scene").is_file());
}
