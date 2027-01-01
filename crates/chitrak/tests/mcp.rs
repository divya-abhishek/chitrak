//! `chitrak mcp`: speaks the protocol to the program, as an AI assistant does.
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};

use serde_json::{Value, json};

struct Server {
    child: Child,
    to: Option<ChildStdin>,
    from: BufReader<ChildStdout>,
    n: u64,
}

fn folder(name: &str) -> PathBuf {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR"))
        .join("mcp")
        .join(name);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("root")).unwrap();
    let font = concat!(env!("CARGO_MANIFEST_DIR"), "/templates/shared/Inter.ttf");
    std::fs::copy(font, dir.join("root/Inter.ttf")).unwrap();
    dir.join("root")
}

impl Server {
    fn new(root: &Path) -> Server {
        let mut child = Command::new(env!("CARGO_BIN_EXE_chitrak"))
            .args(["mcp", "--device", "cpu", "--root"])
            .arg(root)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let (to, from) = (child.stdin.take(), child.stdout.take().unwrap());
        let mut s = Server {
            child,
            to,
            from: BufReader::new(from),
            n: 0,
        };
        let hello = s.ask(
            "initialize",
            json!({ "protocolVersion": "2025-06-18", "capabilities": {},
                "clientInfo": { "name": "test", "version": "1" } }),
        );
        assert_eq!(hello["serverInfo"]["name"], "chitrak", "{hello}");
        s.send(json!({ "jsonrpc": "2.0", "method": "notifications/initialized" }));
        s
    }

    fn send(&mut self, message: Value) {
        writeln!(self.to.as_mut().unwrap(), "{message}").unwrap();
    }

    fn ask(&mut self, method: &str, params: Value) -> Value {
        self.n += 1;
        self.send(json!({ "jsonrpc": "2.0", "id": self.n, "method": method, "params": params }));
        let mut line = String::new();
        self.from.read_line(&mut line).unwrap();
        // Nothing but the protocol may be on this channel.
        let answer: Value = serde_json::from_str(&line).unwrap_or_else(|e| panic!("{e}: {line}"));
        assert_eq!(answer["id"], self.n, "{answer}");
        answer["result"].clone()
    }

    /// Whether it worked, the text as JSON, and the pictures.
    fn call(&mut self, tool: &str, arguments: Value) -> (bool, Value, Vec<Vec<u8>>) {
        let r = self.ask(
            "tools/call",
            json!({ "name": tool, "arguments": arguments }),
        );
        let content = r["content"].as_array().unwrap_or_else(|| panic!("{r}"));
        let text = content[0]["text"].as_str().unwrap();
        let text = serde_json::from_str(text).unwrap_or(json!(text));
        let pictures = content[1..].iter().map(|c| {
            assert_eq!(c["mimeType"], "image/png");
            decode(c["data"].as_str().unwrap())
        });
        (r["isError"] != true, text, pictures.collect())
    }

    /// The problems that the report finds in a scene.
    fn problems(&mut self, body: &str) -> Vec<String> {
        let text = format!("size 640x360 fps 10 length 4s\nfont \"Inter.ttf\"\n{body}\n");
        let (ok, said, _) = self.call("check", json!({ "file": "r.scene", "text": text }));
        assert!(ok, "{said}");
        let (ok, said, _) = self.call("render", json!({ "file": "r.scene" }));
        assert!(ok, "{said}");
        let all = said["report"]["problems"].as_array().unwrap();
        all.iter()
            .map(|p| format!("{} {}", p["line"], p["message"].as_str().unwrap()))
            .collect()
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        // The program ends by itself when its input closes.
        self.to = None;
        for _ in 0..100 {
            if self.child.try_wait().unwrap().is_some() {
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        let _ = self.child.kill();
        if !std::thread::panicking() {
            panic!("the server did not end");
        }
    }
}

fn decode(text: &str) -> Vec<u8> {
    let sign = |c: u8| match c {
        b'A'..=b'Z' => c - b'A',
        b'a'..=b'z' => c - b'a' + 26,
        b'0'..=b'9' => c - b'0' + 52,
        b'+' => 62,
        _ => 63,
    };
    let mut out = vec![];
    for four in text.trim_end_matches('=').as_bytes().chunks(4) {
        let bits = four.iter().fold(0u32, |b, c| b << 6 | u32::from(sign(*c)));
        let bits = bits << (6 * (4 - four.len()));
        out.extend(&bits.to_be_bytes()[1..four.len()]);
    }
    out
}

fn size(png: &[u8]) -> (u32, u32) {
    let reader = png::Decoder::new(std::io::Cursor::new(png)).read_info();
    let info = reader.unwrap().info().size();
    (info.0, info.1)
}

const GOOD: &str = "size 640x360 fps 10 length 1s\nfont \"Inter.ttf\"\nlet words = \"Hello\"\nbackground #101418\ntext words size 60 fill #FFFFFF at 40,180\n";

#[test]
fn four_short_tools() {
    let mut s = Server::new(&folder("tools"));
    let list = s.ask("tools/list", json!({}));
    let tools = list["tools"].as_array().unwrap();
    let names: Vec<_> = tools.iter().map(|t| t["name"].as_str().unwrap()).collect();
    assert_eq!(names, ["check", "render", "inspect", "reference"]);
    // The brief allows 1,500 tokens. A token is at least 3 bytes here.
    let bytes = list["tools"].to_string().len();
    println!("tool definitions: {bytes} bytes");
    assert!(bytes <= 4500, "{bytes}");
}

#[test]
fn an_assistant_writes_checks_and_renders_a_scene() {
    let root = folder("whole");
    let mut s = Server::new(&root);
    let (_, page, _) = s.call("reference", json!({}));
    assert!(page.as_str().unwrap().contains("# Scene language"));
    let (_, page, _) = s.call("reference", json!({ "page": "3d" }));
    assert!(page.as_str().unwrap().contains("world"));

    let bad = GOOD.replace("fill", "fil");
    let (ok, said, _) = s.call("check", json!({ "file": "a/b/card.scene", "text": bad }));
    assert!(!ok);
    assert_eq!(said["errors"][0]["line"], 5);
    assert!(said["errors"][0]["fix"].as_str().unwrap().contains("fill"));

    let good = GOOD.replace("Inter.ttf", "../../Inter.ttf");
    let (ok, said, _) = s.call("check", json!({ "file": "a/b/card.scene", "text": good }));
    assert!(ok, "{said}");
    let render =
        json!({ "file": "a/b/card.scene", "out": "made/card.mp4", "set": { "words": "Hej" } });
    let (ok, said, pictures) = s.call("render", render.clone());
    assert!(ok, "{said}");
    assert_eq!(
        (&said["output"], &said["frames"]),
        (&json!("made/card.mp4"), &json!(10))
    );
    assert!(root.join("made/card.mp4").is_file());
    assert_eq!(said["report"]["problems"], json!([]));
    let (w, h) = size(&pictures[0]);
    assert!(pictures.len() == 1 && w <= 800 && h <= 800, "{w}x{h}");
    // Its own output may be made again.
    assert!(s.call("render", render).0);

    let (ok, said, _) = s.call("inspect", json!({ "file": "a/b/card.scene" }));
    assert!(ok, "{said}");
    assert_eq!(said["size"], json!([640, 360]));
    assert_eq!(said["values"][0]["name"], "words");
    assert!(said["text"].as_str().unwrap().contains("let words"));
    let (_, said, _) = s.call("inspect", json!({}));
    let files = said["files"].as_array().unwrap();
    assert!(files.contains(&json!("a/b/card.scene")), "{said}");
}

#[test]
fn nothing_outside_the_folder_is_read_or_written() {
    let root = folder("outside");
    let up = root.parent().unwrap().to_path_buf();
    std::fs::write(up.join("secret.scene"), GOOD).unwrap();
    std::fs::write(up.join("secret.svg"), "<svg/>").unwrap();
    std::fs::write(root.join("own.scene"), GOOD).unwrap();
    std::fs::write(root.join("mine.png"), "mine").unwrap();
    std::fs::write(root.join("notes.txt"), "notes").unwrap();
    let mut s = Server::new(&root);
    let full = up.join("secret.scene");
    let names = [
        "../secret.scene",
        "a/../../secret.scene",
        full.to_str().unwrap(),
    ];
    for name in names {
        for (tool, mut args) in [
            ("check", json!({})),
            ("render", json!({})),
            ("inspect", json!({})),
        ] {
            args["file"] = json!(name);
            let (ok, said, _) = s.call(tool, args);
            assert!(
                !ok && said.to_string().contains("outside"),
                "{tool} {name}: {said}"
            );
        }
        let (ok, _, _) = s.call("check", json!({ "file": name, "text": "x" }));
        assert!(!ok);
    }
    let sneaky = GOOD.to_string() + "image \"../secret.svg\"\n";
    let (ok, said, _) = s.call("check", json!({ "file": "x.scene", "text": sneaky }));
    assert!(!ok && said.to_string().contains("outside"), "{said}");
    // Only scenes are written as text, and only new outputs or its own.
    for name in ["notes.txt", "a.ps1", "x.scene:hidden", "CON.scene"] {
        let (ok, said, _) = s.call("check", json!({ "file": name, "text": GOOD }));
        assert!(!ok, "{name}: {said}");
    }
    for out in [
        "../up.mp4",
        "mine.png",
        "a.exe",
        "notes.txt",
        up.join("up.png").to_str().unwrap(),
    ] {
        let (ok, said, _) = s.call("render", json!({ "file": "own.scene", "out": out }));
        assert!(!ok, "{out}: {said}");
    }
    assert_eq!(std::fs::read(root.join("mine.png")).unwrap(), b"mine");
    assert_eq!(
        std::fs::read(up.join("secret.scene")).unwrap(),
        GOOD.as_bytes()
    );
    assert!(!up.join("up.mp4").exists() && !up.join("up.png").exists());
    // A scene of the user is kept when the assistant changes it.
    let new = GOOD.replace("Hello", "Bye");
    assert!(
        s.call("check", json!({ "file": "own.scene", "text": new }))
            .0
    );
    assert_eq!(
        std::fs::read(root.join("own.before.scene")).unwrap(),
        GOOD.as_bytes()
    );
}

#[test]
fn mistakes_in_a_call_are_explained() {
    let root = folder("calls");
    std::fs::write(root.join("a.scene"), GOOD).unwrap();
    let mut s = Server::new(&root);
    for (tool, args, word) in [
        (
            "render",
            json!({ "file": "a.scene", "outt": "a.mp4" }),
            "outt",
        ),
        ("render", json!({}), "file"),
        ("render", json!({ "file": "a.scene", "frame": 99 }), "99"),
        ("render", json!({ "file": "b.scene" }), "b.scene"),
        (
            "render",
            json!({ "file": "a.scene", "set": { "word": "x" } }),
            "word",
        ),
        ("dance", json!({}), "dance"),
    ] {
        let (ok, said, _) = s.call(tool, args);
        assert!(
            !ok && said["errors"][0]["message"]
                .as_str()
                .unwrap()
                .contains(word),
            "{said}"
        );
    }
    // The server is still there.
    assert!(s.call("check", json!({ "file": "a.scene" })).0);
}

#[test]
fn the_report_finds_what_is_hard_to_see() {
    let mut s = Server::new(&folder("report"));
    let mut found = |body: &str, words: &[&str]| {
        let all = s.problems(body);
        assert_eq!(all.len(), words.len(), "{body}\n{all:?}");
        for (p, w) in all.iter().zip(words) {
            assert!(p.contains(w), "{body}\n{w} is not in {p}");
        }
    };
    found(
        "text \"A headline that is much too long\" size 60 fill #FFFFFF at 40,180",
        &["3 \"A headline"],
    );
    found(
        "text \"Grey\" size 60 fill #404040 at 40,180",
        &["contrast"],
    );
    // Half of the words are over something as light as they are.
    found(
        "box size 140x360 fill #FFFFFF\ntext \"Half and half\" size 40 fill #FFFFFF at 20,180",
        &["4 \"Half"],
    );
    found(
        "text \"One\" size 60 fill #FFFFFF at 40,180\ntext \"Two\" size 60 fill #FFFFFF at 90,190",
        &["overlap"],
    );
    found("circle size 50 fill #FFFFFF at 900,100", &["never"]);
    found(
        "text \"Under\" size 60 fill #FFFFFF at 40,180\nbox size 640x360 fill #203040",
        &["contrast"],
    );
    // What moves in, fades, crosses over or has an outline is as it should be.
    let wipe = "group\n  mask box size 640x360\n    width: 0s 0, 2s 0, 3s 640\n  text \"Wiped\" size 60 fill #FFFFFF at 40,180";
    found(wipe, &[]);
    found(
        "text \"In\" size 60 fill #FFFFFF at 40,180\n  x: 0s -300, 1s 40\n  opacity: 0s 0, 1s 1, 3s 1, 4s 0",
        &[],
    );
    found(
        "text \"First\" size 60 fill #FFFFFF at 40,180 end 2s\ntext \"Then\" size 60 fill #FFFFFF at 40,180 start 2s",
        &[],
    );
    found(
        "text \"Lines\\nof words\" size 60 fill #FFFFFF at 40,100\ntext \"below\" size 30 fill #FFFFFF at 40,300",
        &[],
    );
}

#[test]
fn the_report_looks_into_the_world() {
    let mut s = Server::new(&folder("world"));
    let world = "world\n  camera at 0,1,5 look 0,0,0\n  box size 1x1x1 fill #C04020\n  sphere size 1 at 0,0,30 fill #2040C0";
    let all = s.problems(world);
    assert!(
        all.len() == 1 && all[0].starts_with("6 ") && all[0].contains("never"),
        "{all:?}"
    );
}

#[test]
fn a_broken_scene_can_be_read_and_is_kept() {
    let root = folder("repair");
    let broken = "size 64x64 fps 10 length 1s\nbox sise 9x9 fill #FF5A00\n";
    std::fs::write(root.join("own.scene"), broken).unwrap();
    let mut s = Server::new(&root);
    // To repair a scene, an assistant needs its text as well as its mistakes.
    let (ok, said, _) = s.call("inspect", json!({ "file": "own.scene" }));
    assert!(!ok && said["errors"][0]["line"] == 2, "{said}");
    assert_eq!(said["text"], broken, "{said}");
    // Whoever replaces a file has to hear where the old one is, also when the new one is wrong.
    let worse = "size 64x64 fps 10 length 1s\nbox\n";
    let (ok, said, _) = s.call("check", json!({ "file": "own.scene", "text": worse }));
    assert!(!ok && said["kept"] == "own.before.scene", "{said}");
    // The second time it replaces its own file.
    let good = broken.replace("sise", "size");
    let (ok, said, _) = s.call("check", json!({ "file": "own.scene", "text": good }));
    assert!(ok && said.get("kept").is_none(), "{said}");
    assert_eq!(
        std::fs::read_to_string(root.join("own.before.scene")).unwrap(),
        broken
    );
}
