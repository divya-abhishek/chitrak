//! `report`: tests this PC and writes one page that can be passed on.
//!
//! Everything is drawn by this program itself, started again for each picture,
//! so that a faulty driver cannot take the report with it.
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

use serde::Serialize;
use serde_json::{Value, json};

use crate::check::{Failure, SCENE_ERROR};
use crate::doctor::{self, Check, Identity, output_within};
use crate::mcp::base64;
use crate::render::{disk, fail, save};
use crate::report::shrink;
use crate::{APP, templates};

/// The templates and the frame of their pictures, as in bench/template_pictures.py.
const FLAT: [(&str, u32); 5] = [
    ("title-card", 75),
    ("name-tag", 75),
    ("logo-reveal", 75),
    ("photo-story", 60),
    ("phone-offer", 100),
];
const WORLD: (&str, u32) = ("product-spin", 50);
/// A picture may differ from the built-in one by this many of 255 levels: on
/// average, and in its worst square of 32 pixels. Two kinds of graphics card
/// and the processor stay far below it; see DECISIONS.md.
const MEAN: f64 = 1.0;
const WORST: f64 = 8.0;
const SQUARE: usize = 32;
/// For one picture, and for one short video. A weak PC needs most of it.
const PICTURE_TIME: Duration = Duration::from_secs(300);
const VIDEO_TIME: Duration = Duration::from_secs(300);
/// The first line of every report. Only a file that starts with it is replaced.
const MARK: &str = "<!doctype html><!-- chitrak report -->";

#[derive(Serialize)]
struct Report {
    passed: bool,
    computer: Computer,
    flat: Vec<Drawn>,
    world: Vec<Device>,
    videos: Vec<Video>,
    doctor: doctor::Report,
}

#[derive(Serialize)]
struct Computer {
    system: String,
    processor: String,
    cores: usize,
}

/// A picture beside the one it should look like.
#[derive(Serialize)]
struct Drawn {
    name: String,
    status: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    error: Option<String>,
    mean_difference: Option<f64>,
    worst_difference: Option<f64>,
    seconds: Option<f64>,
    #[serde(skip)]
    png: Vec<u8>,
}

#[derive(Serialize)]
struct Device {
    name: String,
    kind: String,
    picture: Drawn,
    /// Whether the same picture came out again, byte by byte.
    repeats: bool,
}

#[derive(Serialize)]
struct Video {
    name: String,
    device: Option<String>,
    status: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    error: Option<String>,
    frames: Option<u64>,
    seconds: Option<f64>,
}

/// Makes the report and says whether everything passed. `tell` hears what is being done.
pub fn run(out: &Path, tell: &mut dyn FnMut(&str)) -> Result<bool, Failure> {
    place(out)?;
    let program = std::env::current_exe().map_err(|e| disk(out, e))?;
    let temp = Temp::new().map_err(|e| disk(&std::env::temp_dir(), e))?;
    let run = Run {
        program: &program,
        temp: &temp.0,
    };
    for (name, _) in FLAT.iter().chain([&WORLD]) {
        templates::find(name)?.copy(&temp.0.join(name))?;
    }

    tell("Testing graphics cards and the video encoder");
    let found = doctor::run(&program, &temp.0.join("doctor"))
        .map_err(|e| fail(4, e, "Update your graphics driver, then try again"))?;
    tell("Drawing text, shapes and photos");
    let flat = FLAT.map(|(name, frame)| run.picture(name, frame, None));
    // The same card can be there twice, under Vulkan and Direct3D.
    let mut used: Vec<&Identity> = vec![];
    for id in found.devices.iter().map(|d| &d.id) {
        if id.not_used_because.is_none() && !used.iter().any(|u| u.name == id.name) {
            used.push(id);
        }
    }
    let mut world = vec![];
    let mut videos = vec![run.video("title-card", None, 150)];
    for id in used {
        tell(&format!("Drawing 3D with {}", id.name));
        let software = id.kind.contains("CPU");
        let device = if software { "cpu" } else { &id.name };
        let picture = run.picture(WORLD.0, WORLD.1, Some(device));
        let again = run.picture(WORLD.0, WORLD.1, Some(device));
        world.push(Device {
            name: id.name.clone(),
            kind: id.kind.clone(),
            repeats: !picture.png.is_empty() && picture.png == again.png,
            picture,
        });
        // The processor would need minutes for a 3D video.
        if !software {
            videos.push(run.video(WORLD.0, Some(device), 60));
        }
    }
    let computer = computer();
    let fine = |c: &Check| c.status == "works";
    let report = Report {
        passed: flat.iter().all(|p| p.status == "works")
            && !world.is_empty()
            && world
                .iter()
                .all(|d| d.picture.status == "works" && d.repeats)
            && videos.iter().all(|v| v.status == "works")
            && fine(&found.renderer_2d)
            && fine(&found.h264_encoder)
            && (found.devices.iter())
                .filter(|d| d.id.not_used_because.is_none())
                .all(|d| fine(&d.picture) && d.closes_cleanly),
        computer,
        flat: flat.into(),
        world,
        videos,
        doctor: found,
    };
    let mut facts = json!(report);
    clean(&mut facts, &private());
    let page = page(&report, &facts);
    save(out, |part| {
        std::fs::write(part, &page).map_err(|e| disk(out, e))
    })?;
    Ok(report.passed)
}

/// Refuses a place that cannot be written to, before the work of minutes.
fn place(out: &Path) -> Result<(), Failure> {
    let shown = out.display();
    if out
        .extension()
        .is_none_or(|e| !e.eq_ignore_ascii_case("html"))
    {
        let fix = format!("End the name with .html, such as {APP}-report.html");
        return Err(fail(SCENE_ERROR, format!("{shown} is not a page"), fix));
    }
    let parent = out.parent().filter(|p| !p.as_os_str().is_empty());
    if let Some(p) = parent.filter(|p| !p.is_dir()) {
        let message = format!("the folder {} does not exist", p.display());
        let fix = "Create it first, or check its spelling";
        return Err(fail(SCENE_ERROR, message, fix));
    }
    if out.exists() && !std::fs::read(out).is_ok_and(|d| d.starts_with(MARK.as_bytes())) {
        let message = format!("{shown} is there already and is not an earlier report");
        return Err(fail(SCENE_ERROR, message, "Choose another name"));
    }
    Ok(())
}

/// A folder of our own, removed at the end.
struct Temp(PathBuf);

impl Temp {
    fn new() -> std::io::Result<Temp> {
        let now = std::time::SystemTime::now();
        let time = now.duration_since(std::time::UNIX_EPOCH);
        let time = time.map_or(0, |t| t.as_nanos());
        let dir = std::env::temp_dir().join(format!("{APP}-report-{}-{time}", std::process::id()));
        std::fs::create_dir(&dir)?;
        Ok(Temp(dir))
    }
}

impl Drop for Temp {
    fn drop(&mut self) {
        // Windows clears this folder later if a file is still held.
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

struct Run<'a> {
    program: &'a Path,
    temp: &'a Path,
}

impl Run<'_> {
    fn render(
        &self,
        name: &str,
        out: &Path,
        device: Option<&str>,
        more: &[&str],
        time: Duration,
    ) -> Result<Value, String> {
        let mut c = Command::new(self.program);
        c.arg("render")
            .arg(self.temp.join(name).join(templates::SCENE))
            .arg("--out")
            .arg(out)
            .args(["--json", "--device", device.unwrap_or("auto")])
            .args(more);
        let done = output_within(&mut c, time)?;
        let said: Value = serde_json::from_slice(&done.stdout)
            .map_err(|_| format!("the program ended early ({})", done.status))?;
        match said["errors"][0]["message"].as_str() {
            Some(e) => Err(e.into()),
            None if !done.status.success() => Err(format!(
                "the driver crashed while closing ({})",
                done.status
            )),
            None => Ok(said),
        }
    }

    fn picture(&self, name: &str, frame: u32, device: Option<&str>) -> Drawn {
        let mut drawn = Drawn {
            name: name.into(),
            status: "fails",
            error: None,
            mean_difference: None,
            worst_difference: None,
            seconds: None,
            png: vec![],
        };
        let mut draw = || -> Result<(), String> {
            let right = template(name);
            let (wanted, [w, h]) = pixels(right)?;
            let out = self.temp.join("picture.png");
            let _ = std::fs::remove_file(&out);
            let (frame, size) = (frame.to_string(), format!("{w}x{h}"));
            let more = ["--frame", &frame, "--size", &size];
            let said = self.render(name, &out, device, &more, PICTURE_TIME)?;
            drawn.seconds = said["seconds"].as_f64().map(rounded);
            drawn.png = std::fs::read(&out).map_err(|e| e.to_string())?;
            let (got, size) = pixels(&drawn.png)?;
            if size != [w, h] {
                return Err(format!("it is {}x{}, not {w}x{h}", size[0], size[1]));
            }
            let [mean, worst] = difference(&got, &wanted, w as usize);
            drawn.mean_difference = Some(rounded(mean));
            drawn.worst_difference = Some(rounded(worst));
            if mean > MEAN || worst > WORST {
                return Err("it does not look as it should".into());
            }
            Ok(())
        };
        match draw() {
            Ok(()) => drawn.status = "works",
            Err(e) => drawn.error = Some(e),
        }
        drawn
    }

    /// The first frames in full size, quick quality.
    fn video(&self, name: &str, device: Option<&str>, frames: u32) -> Video {
        let out = self.temp.join("video.mp4");
        let range = format!("0-{}", frames - 1);
        let more = ["--frames", &range, "--quality", "draft"];
        let made = self.render(name, &out, device, &more, VIDEO_TIME);
        let size = std::fs::metadata(&out).map_or(0, |m| m.len());
        let _ = std::fs::remove_file(&out);
        let made = made.and_then(|said| match size {
            0 => Err("the video is empty".into()),
            _ => Ok(said),
        });
        Video {
            name: name.into(),
            device: device.map(Into::into),
            status: if made.is_ok() { "works" } else { "fails" },
            frames: made.as_ref().ok().and_then(|s| s["frames"].as_u64()),
            seconds: (made.as_ref().ok()).and_then(|s| s["seconds"].as_f64().map(rounded)),
            error: made.err(),
        }
    }
}

fn template(name: &str) -> &'static [u8] {
    templates::find(name).map_or(&[], |t| t.picture)
}

fn rounded(n: f64) -> f64 {
    (n * 100.0).round() / 100.0
}

/// A PNG on grey, as red, green, blue and 255.
fn pixels(png: &[u8]) -> Result<(Vec<u8>, [u32; 2]), String> {
    let wrong = |e: png::DecodingError| format!("the picture cannot be read: {e}");
    let mut d = png::Decoder::new(std::io::Cursor::new(png));
    d.set_transformations(png::Transformations::EXPAND | png::Transformations::ALPHA);
    let mut r = d.read_info().map_err(wrong)?;
    let size = [r.info().width, r.info().height];
    let mut all = vec![0; size[0] as usize * size[1] as usize * 4];
    if r.output_buffer_size() != Some(all.len()) {
        return Err("the picture has an unknown format".into());
    }
    r.next_frame(&mut all).map_err(wrong)?;
    Ok((shrink(&all, size, size), size))
}

/// The mean difference in levels, and that of the worst square, so that a
/// small missing part cannot hide in a large correct picture.
fn difference(a: &[u8], b: &[u8], width: usize) -> [f64; 2] {
    let mut squares = std::collections::HashMap::<(usize, usize), (u64, u64)>::new();
    for (i, (a, b)) in a.chunks(4).zip(b.chunks(4)).enumerate() {
        let square = (i % width / SQUARE, i / width / SQUARE);
        let (sum, count) = squares.entry(square).or_default();
        *sum += (a.iter().zip(b))
            .map(|(a, b)| u64::from(a.abs_diff(*b)))
            .sum::<u64>();
        *count += 3;
    }
    let mean = |(sum, count): (u64, u64)| sum as f64 / count.max(1) as f64;
    let all = squares.values().fold((0, 0), |t, s| (t.0 + s.0, t.1 + s.1));
    let worst = squares.values().map(|s| mean(*s)).fold(0.0, f64::max);
    [mean(all), worst]
}

/// What kind of PC it is. Asks Windows only for things that name nobody.
fn computer() -> Computer {
    let ask = |program: &str, args: &[&str]| -> Option<String> {
        let root = std::env::var_os("SystemRoot")?;
        let program = Path::new(&root).join("System32").join(program);
        let out = output_within(Command::new(program).args(args), Duration::from_secs(10)).ok()?;
        Some(String::from_utf8_lossy(&out.stdout).trim().to_string())
    };
    let chip = r"HKLM\HARDWARE\DESCRIPTION\System\CentralProcessor\0";
    let chip = ask("reg.exe", &["query", chip, "/v", "ProcessorNameString"]);
    let chip = chip.and_then(|t| Some(t.split_once("REG_SZ")?.1.trim().to_string()));
    Computer {
        system: ask("cmd.exe", &["/d", "/c", "ver"])
            .filter(|t| !t.is_empty())
            .unwrap_or_else(|| std::env::consts::OS.into()),
        processor: chip.unwrap_or_else(|| std::env::consts::ARCH.into()),
        cores: std::thread::available_parallelism().map_or(1, |n| n.get()),
    }
}

/// Folders whose names can hold the name of a person.
fn private() -> Vec<String> {
    let mut all: Vec<String> = [
        Some(std::env::temp_dir().into_os_string()),
        std::env::var_os("USERPROFILE"),
        std::env::var_os("HOME"),
        std::env::current_dir().ok().map(Into::into),
    ]
    .into_iter()
    .flatten()
    .map(|p| {
        p.to_string_lossy()
            .trim_end_matches(['\\', '/'])
            .to_string()
    })
    .filter(|p| p.len() > 3)
    .collect();
    all.sort_by_key(|p| std::cmp::Reverse(p.len()));
    all
}

/// Takes private folders out of every text, however their letters are written.
fn clean(value: &mut Value, private: &[String]) {
    match value {
        Value::String(s) => {
            for p in private {
                // Only ASCII letters change, so that places in both texts stay the same.
                while let Some(i) = s.to_ascii_lowercase().find(&p.to_ascii_lowercase()) {
                    s.replace_range(i..i + p.len(), "...");
                }
            }
        }
        Value::Array(all) => all.iter_mut().for_each(|v| clean(v, private)),
        Value::Object(all) => all.values_mut().for_each(|v| clean(v, private)),
        _ => {}
    }
}

fn escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

/// The page. Its words come from `facts`, which are already clean.
fn page(report: &Report, facts: &Value) -> String {
    let text = |v: &Value| match v {
        Value::String(s) => escape(s),
        Value::Null => "–".into(),
        v => escape(&v.to_string()),
    };
    let mark = |ok: bool, yes: &str, no: &str| {
        let (class, word) = if ok { ("ok", yes) } else { ("bad", no) };
        format!("<b class=\"{class}\">{}</b>", escape(word))
    };
    let works = |v: &Value| {
        let why = v["error"].as_str().unwrap_or("fails");
        mark(v["status"] == "works", "works", why)
    };
    let image = |png: &[u8]| match png {
        [] => "<p>No picture</p>".into(),
        _ => format!(
            "<img alt=\"\" src=\"data:image/png;base64,{}\">",
            base64(png)
        ),
    };
    let list = |v: &Value| v.as_array().cloned().unwrap_or_default();
    let pair = |title: String, drawn: &Drawn, v: &Value| {
        format!(
            "<section><h3>{title}</h3><p>{}. Difference: {} on average, {} in the worst square. {} s</p>\
             <div class=\"pair\"><figure>{}<figcaption>This PC</figcaption></figure>\
             <figure>{}<figcaption>As it should look</figcaption></figure></div></section>\n",
            works(v),
            text(&v["mean_difference"]),
            text(&v["worst_difference"]),
            text(&v["seconds"]),
            image(&drawn.png),
            image(template(&drawn.name)),
        )
    };

    let mut devices = String::new();
    for d in list(&facts["doctor"]["devices"]) {
        let note = match d["not_used_because"].as_str() {
            Some(why) => format!("Not used. {}", escape(why)),
            None => mark(d["closes_cleanly"] == true, "Used", "its driver crashed"),
        };
        devices += &format!(
            "<tr><td>{}<td>{}<td>{}<td>{}<td>{}<td>{note}</tr>\n",
            text(&d["name"]),
            text(&d["kind"]),
            text(&d["backend"]),
            text(&d["driver"]),
            works(&d["picture"]),
        );
    }
    let mut videos = String::new();
    for v in list(&facts["videos"]) {
        let speed = match (v["frames"].as_f64(), v["seconds"].as_f64()) {
            (Some(n), Some(s)) if s > 0.0 => format!("{:.1}", n / s),
            _ => "–".into(),
        };
        videos += &format!(
            "<tr><td>{}<td>{}<td>{}<td>{}<td>{}<td>{speed}</tr>\n",
            text(&v["name"]),
            text(&v["device"]),
            works(&v),
            text(&v["frames"]),
            text(&v["seconds"]),
        );
    }
    let mut pictures = String::from("<h2>3D, drawn by each device</h2>\n");
    for (d, v) in report.world.iter().zip(list(&facts["world"])) {
        let again = mark(d.repeats, "the same again", "different the second time");
        let title = format!("{} ({again})", text(&v["name"]));
        pictures += &pair(title, &d.picture, &v["picture"]);
    }
    pictures += "<h2>Text, shapes and photos, drawn by the processor</h2>\n";
    for (d, v) in report.flat.iter().zip(list(&facts["flat"])) {
        pictures += &pair(text(&v["name"]), d, &v);
    }
    // A driver could be called </script>.
    let data = facts.to_string().replace('<', "\\u003c");
    let computer = &facts["computer"];
    let version = text(&facts["doctor"]["version"]);
    format!(
        "{MARK}\n<html lang=\"en\"><meta charset=\"utf-8\">\
         <meta name=\"viewport\" content=\"width=device-width\"><title>{APP} report</title>\n\
         <style>{STYLE}</style>\n<h1>{APP} {version} on this PC: {}</h1>\n\
         <p>{} · {} · {} threads</p>\n\
         <p class=\"soft\">This page holds what you see here and nothing about you: no names, \
         folders or files of yours. {APP} sends it nowhere. You can pass it on yourself.</p>\n\
         <h2>Graphics cards</h2>\n<div class=\"wide\"><table><tr><th>Name<th>Kind<th>Way<th>Driver\
         <th>Test picture<th>In use</tr>\n{devices}</table></div>\n\
         <h2>Videos in 1920 × 1080</h2>\n<p>Encoder: {}. The times include starting the program’s \
         drawing, and 3D is in draft quality.</p>\n<div class=\"wide\"><table><tr><th>Template\
         <th>3D drawn by<th>Result<th>Frames<th>Seconds<th>Frames per second</tr>\n{videos}</table></div>\n\
         {pictures}<script type=\"application/json\" id=\"data\">{data}</script>\n</html>\n",
        mark(report.passed, "all tests passed", "some tests failed"),
        text(&computer["system"]),
        text(&computer["processor"]),
        text(&computer["cores"]),
        works(&facts["doctor"]["h264_encoder"]),
    )
}

const STYLE: &str = "body{font:16px/1.5 'Segoe UI',system-ui,sans-serif;max-width:1080px;margin:32px auto;\
padding:0 20px;color:#161a1e;background:#fff}h1{font-size:26px}h2{font-size:20px;margin-top:36px}\
h3{font-size:16px;margin-bottom:0}p{margin:6px 0}.soft,figcaption{color:#5b6269;font-size:14px}\
.ok{color:#13693a}.bad{color:#b3261e}.wide{overflow-x:auto}table{border-collapse:collapse;width:100%}\
th,td{text-align:left;vertical-align:top;padding:7px 10px;border-bottom:1px solid #d9d5cb}\
.pair{display:flex;flex-wrap:wrap;gap:16px}figure{margin:6px 0;flex:1 1 300px;max-width:480px}\
img{display:block;max-width:100%;max-height:420px;background:#808080}";

#[cfg(test)]
mod tests {
    use super::*;

    fn wrong(a: &[u8], b: &[u8], width: usize) -> bool {
        let [mean, worst] = difference(a, b, width);
        mean > MEAN || worst > WORST
    }

    #[test]
    fn wrong_pictures_are_noticed() {
        let (right, [w, h]) = pixels(template("product-spin")).unwrap();
        let w = w as usize;
        assert_eq!(difference(&right, &right, w), [0.0, 0.0]);
        // One level everywhere cannot be seen.
        let near: Vec<u8> = right.iter().map(|v| v.saturating_add(1)).collect();
        assert!(!wrong(&near, &right, w));
        // A missing price, a shift by two pixels, a darker picture, and nothing at all.
        let mut less = right.clone();
        for y in 145..168 {
            let row = y * w * 4;
            let plain = right[row..row + 40].repeat(6);
            less[row + 80..row + 320].copy_from_slice(&plain);
        }
        assert!(wrong(&less, &right, w));
        let mut moved = right.clone();
        moved.rotate_right(8);
        assert!(wrong(&moved, &right, w));
        let dark: Vec<u8> = right.iter().map(|v| v / 10 * 9).collect();
        assert!(wrong(&dark, &right, w));
        assert!(wrong(&vec![0; w * h as usize * 4], &right, w));
    }

    #[test]
    fn a_program_that_dies_is_a_failure_and_not_the_end() {
        let (program, temp) = (Path::new("ping"), std::env::temp_dir());
        let run = Run {
            program,
            temp: &temp.join("chitrak-none"),
        };
        let p = run.picture("product-spin", 50, Some("cpu"));
        assert_eq!((p.status, p.png.len()), ("fails", 0));
        assert!(p.error.unwrap().contains("ended early"));
        let v = run.video("product-spin", None, 60);
        assert_eq!((v.status, v.seconds), ("fails", None));
    }

    #[test]
    fn folders_with_names_are_taken_out() {
        let mut v = json!({ "a": ["cannot write c:\\users\\Ana\\x.png: C:\\Users\\ana\\Temp"] });
        clean(
            &mut v,
            &["C:\\Users\\Ana\\Temp".into(), "C:\\Users\\Ana".into()],
        );
        assert_eq!(v["a"][0], "cannot write ...\\x.png: ...");
    }

    #[test]
    fn a_driver_cannot_write_the_page() {
        assert_eq!(escape("<b a=\"&\">"), "&lt;b a=&quot;&amp;&quot;&gt;");
    }
}
