//! Feeds damaged scenes to the reader and looks for crashes, hangs and scenes
//! that change when saved as JSON.
//!
//! cargo run --profile fuzz -p chitrak-scene --example fuzz -- MINUTES THREADS
//!
//! Damage is random, not guided by which code was reached. On a crash the input
//! is saved as fuzz-crash-N.scene in the current folder and the program stops.
use std::cell::RefCell;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::time::{Duration, Instant};

use chitrak_scene::Scene;

thread_local!(static INPUT: RefCell<String> = const { RefCell::new(String::new()) });
static RUNS: AtomicU64 = AtomicU64::new(0);
static GOOD: AtomicU64 = AtomicU64::new(0);
static SLOWEST: AtomicU64 = AtomicU64::new(0);

struct Random(u64);

impl Random {
    fn below(&mut self, n: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 % n.max(1) as u64) as usize
    }
}

const PIECES: &[&str] = &[
    "group",
    "text",
    "box",
    "circle",
    "path",
    "image",
    "mask",
    "let",
    "a",
    "=",
    ":",
    ",",
    "/",
    "//",
    "\"",
    "\\",
    "\n",
    "\n  ",
    "\n    ",
    "\t",
    " ",
    "#",
    "#FF5A00",
    "#FF5A0080",
    "0s",
    "1.5s",
    "600s",
    "0.0000001s",
    "-1s",
    "ease",
    "in-out",
    "step",
    "linear",
    "radial",
    "to",
    "90deg",
    "50%",
    "150%",
    "-0",
    "0",
    "1",
    "1e9",
    "99999999999999999999",
    "0.1",
    "9x9",
    "0x0",
    "9%x9",
    "-5x-5",
    "9x",
    "px",
    "at",
    "x",
    "y",
    "size",
    "fill",
    "stroke",
    "shadow",
    "dash",
    "opacity",
    "scale",
    "font",
    "fps",
    "length",
    "background",
    "transparent",
    "30000/1001",
    "start",
    "end",
    "anchor",
    "center",
    "\"é😀ক\"",
    "é",
    "\u{202e}",
    "\0",
    "\r",
    "\u{feff}",
    "{",
    "}",
    "[",
    "]",
    "null",
    "world",
    "camera",
    "sky",
    "studio",
    "light",
    "sun",
    "spot",
    "sphere",
    "model",
    "\"a.glb\"",
    "look",
    "focus",
    "clip",
    "none",
    "1,2,3",
    "1x2x3",
    "9x9x",
    "depth",
    "metal",
    "tone",
    "\"kind\"",
    "\"set\":{}",
    "\"objects\":[",
];

fn damage(seeds: &[String], r: &mut Random) -> String {
    let mut s = seeds[r.below(seeds.len())].clone();
    let spot = |s: &str, r: &mut Random| {
        let mut i = r.below(s.len() + 1);
        while !s.is_char_boundary(i) {
            i -= 1;
        }
        i
    };
    for _ in 0..1 + r.below(3) {
        let (a, b) = (spot(&s, r), spot(&s, r));
        let (a, b) = (a.min(b), a.max(b));
        match r.below(7) {
            0 | 1 => s.insert_str(a, PIECES[r.below(PIECES.len())]),
            2 => s.insert_str(a, &format!(" {} ", PIECES[r.below(PIECES.len())])),
            3 if b - a < 40 => s.replace_range(a..b, ""),
            4 if b - a < 200 => {
                let copy = s[a..b].to_owned();
                s.insert_str(b, &copy);
            }
            5 => {
                // Swap one whole word for another.
                let start = s[..a]
                    .rfind(char::is_whitespace)
                    .map_or(0, |i| i + s[i..].chars().next().map_or(1, char::len_utf8));
                let end = s[a..].find(char::is_whitespace).map_or(s.len(), |i| i + a);
                s.replace_range(start..end, PIECES[r.below(PIECES.len())]);
            }
            _ => {
                let other = &seeds[r.below(seeds.len())];
                let i = spot(other, r);
                s.insert_str(a, other[i..].lines().next().unwrap_or(""));
            }
        }
    }
    s
}

fn check(input: &str) {
    let lines = input.lines().count();
    for (scene, json) in [
        (Scene::parse(input, &[("a".into(), "\"1".into())]), false),
        (Scene::parse(input, &[]), false),
        (Scene::from_json(input), true),
    ] {
        match scene {
            Ok(scene) => {
                GOOD.fetch_add(1, Relaxed);
                let saved = scene.to_json();
                let again = Scene::from_json(&saved)
                    .unwrap_or_else(|e| panic!("its own JSON is refused: {e:?}"));
                assert_eq!(saved, again.to_json(), "changed when saved as JSON");
            }
            Err(errors) => {
                assert!(!errors.is_empty(), "refused without a reason");
                for e in errors {
                    assert!(
                        (json || e.line <= lines) && !e.message.is_empty() && !e.fix.is_empty(),
                        "{e:?}"
                    );
                }
            }
        }
    }
}

fn main() {
    let args: Vec<f64> = std::env::args()
        .skip(1)
        .map(|a| a.parse().expect("a number"))
        .collect();
    let (minutes, threads) = (args[0], args[1] as u64);
    let mut seeds: Vec<String> = vec![
        include_str!("../../../docs/language.md").into(),
        include_str!("../../../docs/language-3d.md").into(),
    ];
    let folder = |name| format!("{}/../../suites/{name}/scenes", env!("CARGO_MANIFEST_DIR"));
    let files = ["2d", "3d", "parity"].map(|name| std::fs::read_dir(folder(name)).unwrap());
    for file in files.into_iter().flatten() {
        // The first lines hold every form; whole files of 1,000 lines would only slow this down.
        let text = std::fs::read_to_string(file.unwrap().path()).unwrap();
        let part: String = text.lines().take(24).map(|l| format!("{l}\n")).collect();
        seeds.extend(Scene::parse(&part, &[]).map(|s| s.to_json()));
        seeds.push(part);
    }
    std::panic::set_hook(Box::new(|info| {
        let name = format!("fuzz-crash-{}.scene", std::process::id());
        INPUT.with_borrow(|i| std::fs::write(&name, i)).ok();
        eprintln!("CRASH, input saved as {name}: {info}");
        std::process::exit(1);
    }));
    let end = Instant::now() + Duration::from_secs_f64(minutes * 60.0);
    std::thread::scope(|scope| {
        for t in 0..threads {
            let seeds = &seeds;
            scope.spawn(move || {
                let mut r = Random(0x9E37_79B9_7F4A_7C15 ^ (t + 1) << 32 | (t + 1));
                while Instant::now() < end {
                    let input = damage(seeds, &mut r);
                    INPUT.with_borrow_mut(|i| i.clone_from(&input));
                    let begin = Instant::now();
                    check(&input);
                    let took = begin.elapsed().as_micros() as u64;
                    assert!(took < 5_000_000, "took {took} microseconds");
                    SLOWEST.fetch_max(took, Relaxed);
                    RUNS.fetch_add(1, Relaxed);
                }
            });
        }
    });
    println!(
        "no crash in {minutes} minutes on {threads} threads: {} damaged scenes, {} still readable, slowest {} ms",
        RUNS.load(Relaxed),
        GOOD.load(Relaxed),
        SLOWEST.load(Relaxed) / 1000
    );
}
