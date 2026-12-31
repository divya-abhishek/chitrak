//! Every check of milestone M2 that a PC can do without Rust or Python: the first picture,
//! the devices, the 20 sample models, a video, and the parity scenes on every device.
//!
//! ROOT holds `suites`, and `results` with one folder per PC. The pictures of this PC are
//! compared with each other and with those of all PCs that are already in `results`.
use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use serde_json::{Value, json};

/// The limits of targets G2 and G6.
const FIRST: f64 = 5.0;
const ALIKE: f64 = 0.02;
/// A driver that hangs must not stop the other checks.
const PATIENCE: Duration = Duration::from_secs(300);

struct Check<'a> {
    root: &'a Path,
    chitrak: &'a Path,
    out: PathBuf,
    report: String,
    failed: usize,
}

pub fn run(name: &str, root: &Path, chitrak: &Path) -> Result<(), String> {
    if name.is_empty() || !name.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') {
        return Err("the name may only have letters, digits and -".into());
    }
    let out = root.join("results").join(name);
    // Drivers keep translated shaders, so only the first run ever can show a cold start.
    let cold = !out.exists();
    for folder in ["parity", "models"] {
        std::fs::create_dir_all(out.join(folder)).map_err(|e| format!("{out:?}: {e}"))?;
    }
    let mut c = Check {
        root,
        chitrak,
        out,
        report: String::new(),
        failed: 0,
    };
    let start = Instant::now();
    c.say(&format!("Checking PC {name}"));
    let first = c.first(cold);
    let devices = c.devices()?;
    let models = c.models()?;
    let videos = c.videos();
    let scenes = c.parity(&devices)?;
    let pairs = c.compare(name, &scenes)?;
    let end = match c.failed {
        0 => "ALL CHECKS PASSED".into(),
        n => format!("{n} CHECKS FAILED"),
    };
    c.say(&format!("{end} in {:.0} s", start.elapsed().as_secs_f64()));
    let all = json!({
        "pc": name, "first_picture": first, "devices": devices, "models": models,
        "videos": videos, "pairs": pairs, "failed": c.failed,
    });
    let text = serde_json::to_string_pretty(&all).map_err(|e| e.to_string())?;
    for (file, text) in [("report.json", &text), ("report.txt", &c.report)] {
        std::fs::write(c.out.join(file), text).map_err(|e| format!("{file}: {e}"))?;
    }
    match c.failed {
        0 => Ok(()),
        n => Err(format!("{n} checks failed")),
    }
}

impl Check<'_> {
    fn say(&mut self, line: &str) {
        println!("{line}");
        let _ = writeln!(self.report, "{line}");
    }

    fn result(&mut self, good: bool, line: &str) {
        self.failed += usize::from(!good);
        self.say(&format!("  {} {line}", if good { "pass" } else { "FAIL" }));
    }

    /// Runs chitrak and gives the seconds it took.
    fn chitrak(&self, args: &[&str]) -> Result<f64, String> {
        // Its words go to a file, because a full pipe would make it wait forever.
        let log = self.out.join("last-run.txt");
        let file = std::fs::File::create(&log).map_err(|e| e.to_string())?;
        let start = Instant::now();
        let mut child = Command::new(self.chitrak)
            .args(args)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(file)
            .spawn()
            .map_err(|e| format!("chitrak does not start: {e}"))?;
        let status = loop {
            match child.try_wait().map_err(|e| e.to_string())? {
                Some(status) => break status,
                None if start.elapsed() > PATIENCE => {
                    let _ = child.kill();
                    let _ = child.wait();
                    return Err(format!("no answer in {} s", PATIENCE.as_secs()));
                }
                None => std::thread::sleep(Duration::from_millis(5)),
            }
        };
        let seconds = start.elapsed().as_secs_f64();
        if status.success() {
            return Ok(seconds);
        }
        let said = std::fs::read_to_string(&log).unwrap_or_default();
        // Folders can hold somebody's name.
        let said = said.replace(&self.root.display().to_string(), "");
        Err(format!("{status}: {}", said.trim()))
    }

    fn render(&self, scene: &str, more: &[&str], out: &str) -> Result<f64, String> {
        let [scene, out] = [self.root.join("suites").join(scene), self.out.join(out)]
            .map(|p| p.display().to_string());
        let suites = self.root.join("suites").display().to_string();
        let mut args = vec!["render", &scene, "--allow-dir", &suites, "-o", &out];
        args.extend(more);
        self.chitrak(&args)
    }

    fn first(&mut self, cold: bool) -> Value {
        self.say("First 1080p picture of a 3D model");
        let one = |c: &Self| c.render("assets/models/WaterBottle.glb", &[], "bottle.png");
        let times: Result<Vec<f64>, String> = (0..5).map(|_| one(self)).collect();
        match times {
            Err(e) => {
                self.result(false, &e);
                json!({ "error": e })
            }
            Ok(times) => {
                let mut warm = times[2..].to_vec();
                warm.sort_by(f64::total_cmp);
                let kind = if cold {
                    "first run"
                } else {
                    "not the first run"
                };
                let line = format!(
                    "{:.2} s ({kind}, limit {FIRST} s), {:.2} s from the third run on",
                    times[0], warm[1]
                );
                self.result(times[0] <= FIRST, &line);
                json!({ "cold": cold, "seconds": times })
            }
        }
    }

    /// The devices that chitrak would use, as `--device` takes them.
    fn devices(&mut self) -> Result<Vec<String>, String> {
        self.say("Devices");
        let folder = self.out.join("doctor").display().to_string();
        if let Err(e) = self.chitrak(&["doctor", "--out", &folder]) {
            self.result(false, &format!("doctor: {e}"));
        }
        let report = read(&self.out.join("doctor/doctor.json"))?;
        let mut names = vec![];
        for d in list(&report["devices"]) {
            if !d["not_used_because"].is_null() {
                continue;
            }
            let [name, kind, backend, driver] =
                ["name", "kind", "backend", "driver"].map(|k| d[k].as_str().unwrap_or("?"));
            let good = d["picture"]["status"] == "works";
            self.result(good, &format!("{name}, {backend}, driver {driver}"));
            let name = if kind.starts_with("software") {
                "cpu"
            } else {
                name
            };
            if !names.iter().any(|n| n == name) {
                names.push(name.to_string());
            }
        }
        let video = report["h264_encoder"]["status"] == "works";
        self.result(video, "H.264 video encoder");
        Ok(names)
    }

    fn models(&mut self) -> Result<Value, String> {
        self.say("Sample models");
        let folder = self.root.join("suites/assets/models");
        let mut names: Vec<String> = std::fs::read_dir(&folder)
            .map_err(|e| format!("{folder:?}: {e}"))?
            .filter_map(|f| f.ok()?.file_name().into_string().ok())
            .filter(|n| n.ends_with(".glb") && n != "hall.glb")
            .collect();
        names.sort();
        let mut wrong = vec![];
        for name in &names {
            let picture = format!("models/{}.png", name.trim_end_matches(".glb"));
            let model = format!("assets/models/{name}");
            if let Err(e) = self.render(&model, &["--size", "640x360"], &picture) {
                wrong.push(format!("{name}: {e}"));
            }
        }
        let count = names.len() - wrong.len();
        let good = wrong.is_empty() && names.len() == 20;
        self.result(good, &format!("{count} of 20 drawn"));
        for w in &wrong {
            self.say(&format!("       {w}"));
        }
        Ok(json!({ "drawn": count, "wrong": wrong }))
    }

    fn videos(&mut self) -> Value {
        self.say("Videos (one run each, not a benchmark)");
        let mut all = BTreeMap::new();
        for (scene, size, out) in [
            ("2d/scenes/01-title-card.scene", "1920x1080", "title.mp4"),
            (
                "3d/scenes/1-product-turntable.scene",
                "1280x720",
                "bottle.mp4",
            ),
        ] {
            let done = self.render(scene, &["--size", size], out);
            match &done {
                Ok(s) => self.result(true, &format!("{out} {size}: {s:.1} s")),
                Err(e) => self.result(false, &format!("{out}: {e}")),
            }
            all.insert(out, done.map_or_else(|e| json!(e), |s| json!(s)));
        }
        json!(all)
    }

    /// Draws every parity scene on every device and gives the names of the scenes.
    fn parity(&mut self, devices: &[String]) -> Result<Vec<String>, String> {
        self.say("Comparison pictures");
        let list_ = read(&self.root.join("suites/parity/scenes.json"))?;
        let mut names = vec![];
        for s in list(&list_["scenes"]) {
            let name = s["name"].as_str().ok_or("a scene has no name")?;
            let quality = s["quality"].as_str().ok_or("a scene has no quality")?;
            let frame = frame(&s["time"]).ok_or("a scene has no time")?.to_string();
            names.push(name.to_string());
            for d in devices {
                let more = ["--device", d, "--quality", quality, "--frame", &frame];
                let scene = format!("parity/scenes/{name}.scene");
                let out = format!("parity/{name}@{}.png", plain(d));
                // A picture of an earlier run must not stand in for a failed one.
                let _ = std::fs::remove_file(self.out.join(&out));
                if let Err(e) = self.render(&scene, &more, &out) {
                    self.result(false, &format!("{name} on {d}: {e}"));
                }
            }
        }
        let all = names.len();
        self.result(
            all == 14,
            &format!("{all} scenes on {} devices", devices.len()),
        );
        Ok(names)
    }

    fn compare(&mut self, me: &str, scenes: &[String]) -> Result<Value, String> {
        self.say(&format!("Differences (FLIP, limit {ALIKE})"));
        let mut pictures: Vec<(String, String)> = vec![]; // "PC, device" and file, per scene
        let mut worst: BTreeMap<(String, String), (f64, String, usize)> = BTreeMap::new();
        let results = self.root.join("results");
        let mut pcs: Vec<String> = std::fs::read_dir(&results)
            .map_err(|e| e.to_string())?
            .filter_map(|f| f.ok()?.file_name().into_string().ok())
            .collect();
        pcs.sort();
        for scene in scenes {
            pictures.clear();
            for pc in &pcs {
                let folder = results.join(pc).join("parity");
                for file in std::fs::read_dir(folder).into_iter().flatten().flatten() {
                    let name = file.file_name().to_string_lossy().into_owned();
                    let device = name.strip_suffix(".png").and_then(|n| n.split_once('@'));
                    if let Some((_, d)) = device.filter(|(s, _)| s == scene) {
                        let path = file.path().display().to_string();
                        pictures.push((format!("{pc}, {d}"), path));
                    }
                }
            }
            pictures.sort();
            for (i, a) in pictures.iter().enumerate() {
                for b in &pictures[i + 1..] {
                    let mine = format!("{me}, ");
                    if !a.0.starts_with(&mine) && !b.0.starts_with(&mine) {
                        continue;
                    }
                    let flip = crate::flip(&a.1, &b.1)?;
                    let pair = (a.0.clone(), b.0.clone());
                    let w = worst.entry(pair).or_insert((-1.0, String::new(), 0));
                    w.2 += 1;
                    if flip > w.0 {
                        (w.0, w.1) = (flip, scene.clone());
                    }
                }
            }
        }
        let mut all = vec![];
        for ((a, b), (flip, scene, count)) in worst {
            let good = flip <= ALIKE && count == scenes.len();
            let line = format!("{a} - {b}: worst {flip:.4} ({scene}), {count} scenes");
            self.result(good, &line);
            all.push(json!({ "a": a, "b": b, "worst": flip, "scene": scene, "scenes": count }));
        }
        self.say(&format!("  {} pairs of devices", all.len()));
        Ok(json!(all))
    }
}

fn read(path: &Path) -> Result<Value, String> {
    let text = std::fs::read_to_string(path).map_err(|e| format!("{path:?}: {e}"))?;
    serde_json::from_str(&text).map_err(|e| format!("{path:?}: {e}"))
}

fn list(v: &Value) -> &[Value] {
    v.as_array().map_or(&[], |v| v)
}

/// The frame at 30 fps of a time such as 0.5 or "19/30".
fn frame(time: &Value) -> Option<u32> {
    let seconds = match time {
        Value::String(s) => match s.split_once('/') {
            Some((a, b)) => a.parse::<f64>().ok()? / b.parse::<f64>().ok()?,
            None => s.parse().ok()?,
        },
        v => v.as_f64()?,
    };
    (seconds.is_finite() && seconds >= 0.0).then(|| (seconds * 30.0).round() as u32)
}

/// A device's name as part of a file name.
fn plain(name: &str) -> String {
    let words = name.split(|c: char| !c.is_ascii_alphanumeric());
    words
        .filter(|w| !w.is_empty())
        .collect::<Vec<_>>()
        .join("-")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn times_become_frames() {
        assert_eq!(frame(&json!("19/30")), Some(19));
        assert_eq!(frame(&json!(1.5)), Some(45));
        assert_eq!(frame(&json!(0)), Some(0));
        assert_eq!(frame(&json!("1/0")), None);
        assert_eq!(frame(&json!(null)), None);
    }

    #[test]
    fn device_names_fit_in_file_names() {
        assert_eq!(plain("Intel(R) UHD Graphics"), "Intel-R-UHD-Graphics");
        assert_eq!(plain("AMD Radeon RX 9070 XT"), "AMD-Radeon-RX-9070-XT");
    }
}
