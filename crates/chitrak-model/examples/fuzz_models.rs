//! Feeds damaged models to the loader and looks for crashes and hangs.
//!
//! cargo run --profile fuzz -p chitrak-model --example fuzz_models -- MINUTES THREADS
use std::cell::RefCell;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::time::{Duration, Instant};

use chitrak_model::Model;

thread_local!(static INPUT: RefCell<Vec<u8>> = const { RefCell::new(vec![]) });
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

const NUMBERS: &[&str] = &[
    "0",
    "1",
    "2",
    "3",
    "4",
    "7",
    "255",
    "5120",
    "5121",
    "5123",
    "5125",
    "5126",
    "65536",
    "4294967295",
    "18446744073709551615",
    "-1",
    "1e300",
    "null",
    "[]",
    "{}",
];

/// Changes one number of the text, or a few bytes anywhere.
fn damage(seed: &[u8], r: &mut Random) -> Vec<u8> {
    let text = u32::from_le_bytes(seed[12..16].try_into().unwrap()) as usize;
    let (mut json, rest) = (seed[20..20 + text].to_vec(), &seed[20 + text..]);
    let mut rest = rest.to_vec();
    for _ in 0..1 + r.below(3) {
        if r.below(4) > 0 {
            let from = r.below(json.len());
            let Some(a) = json[from..].iter().position(u8::is_ascii_digit) else {
                continue;
            };
            let a = from + a;
            let long = json[a..].iter().take_while(|b| b.is_ascii_digit()).count();
            let new = NUMBERS[r.below(NUMBERS.len())].bytes();
            json.splice(a..a + long, new);
        } else if r.below(4) > 0 {
            let i = r.below(rest.len());
            rest[i] = r.below(256) as u8;
        } else {
            let i = r.below(json.len());
            json[i] = r.below(256) as u8;
        }
    }
    json.resize(json.len().next_multiple_of(4), b' ');
    let all = 20 + json.len() + rest.len();
    let mut out = b"glTF\x02\0\0\0".to_vec();
    out.extend((all as u32).to_le_bytes());
    out.extend((json.len() as u32).to_le_bytes());
    out.extend(b"JSON");
    out.extend(json);
    out.extend(rest);
    out
}

fn main() {
    let args: Vec<f64> = std::env::args()
        .skip(1)
        .map(|a| a.parse().expect("a number"))
        .collect();
    let (minutes, threads) = (args[0], args[1] as u64);
    let seeds = ["AnimatedMorphCube", "Fox"].map(|name| {
        let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/../../suites/assets/models");
        std::fs::read(format!("{dir}/{name}.glb")).unwrap()
    });
    std::panic::set_hook(Box::new(|info| {
        let name = format!("fuzz-crash-{}.glb", std::process::id());
        INPUT.with_borrow(|i| std::fs::write(&name, i)).ok();
        let trace = std::backtrace::Backtrace::force_capture().to_string();
        let own: Vec<_> = trace
            .lines()
            .filter(|l| l.contains("gltf") || l.contains("chitrak"))
            .take(12)
            .collect();
        eprintln!("CRASH, input saved as {name}: {info}\n{}", own.join("\n"));
        std::process::exit(1);
    }));
    let end = Instant::now() + Duration::from_secs_f64(minutes * 60.0);
    std::thread::scope(|scope| {
        for t in 0..threads {
            let seeds = &seeds;
            scope.spawn(move || {
                let mut r = Random(0x9E37_79B9_7F4A_7C15 ^ (t + 1) << 32 | (t + 1));
                while Instant::now() < end {
                    let input = damage(&seeds[r.below(4) / 3], &mut r);
                    INPUT.with_borrow_mut(|i| i.clone_from(&input));
                    let begin = Instant::now();
                    // Little room, so that many threads together stay small.
                    match Model::new(&input, &|_| Err("no".into()), &mut (64 << 20)) {
                        Ok(model) => {
                            GOOD.fetch_add(1, Relaxed);
                            for clip in [None, Some(0), Some(1)] {
                                model.bounds(&model.pose(clip, 0.3));
                            }
                        }
                        Err((message, fix)) => assert!(!message.is_empty() && !fix.is_empty()),
                    }
                    let took = begin.elapsed().as_millis() as u64;
                    assert!(took < 5_000, "took {took} ms");
                    SLOWEST.fetch_max(took, Relaxed);
                    RUNS.fetch_add(1, Relaxed);
                }
            });
        }
    });
    println!(
        "no crash in {minutes} minutes on {threads} threads: {} damaged models, {} still usable, slowest {} ms",
        RUNS.load(Relaxed),
        GOOD.load(Relaxed),
        SLOWEST.load(Relaxed)
    );
}
