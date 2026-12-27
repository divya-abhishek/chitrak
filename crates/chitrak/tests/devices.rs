//! Every GPU and software driver on this machine must draw the same picture.
//!
//! Devices run through the real program, one process each: Intel's Vulkan
//! driver 31.0.101.2115 (igvk64.dll) often crashes or freezes the process that uses it.
//! The program does not render with that path, so its crashes are printed here
//! but do not fail a test. Its pictures are still compared. See DECISIONS.md.
use chitrak::{
    doctor::{Device, Identity, PATIENCE, output_within},
    gpu::TEST_SIZE,
};
use std::{
    path::PathBuf,
    process::Command,
    sync::atomic::{AtomicU32, Ordering},
};

const BLOCK: usize = 32;

fn probe(device: Option<usize>, dir: &PathBuf) -> (Vec<u8>, bool) {
    let mut c = Command::new(env!("CARGO_BIN_EXE_chitrak"));
    c.arg("probe")
        .arg("--out")
        .arg(dir)
        .args(device.map(|n| n.to_string()));
    match output_within(&mut c, PATIENCE) {
        Ok(o) => (o.stdout, o.status.success()),
        Err(e) => (e.into_bytes(), false),
    }
}

/// The picture from every device that drew one, and what went wrong elsewhere.
struct Round {
    pictures: Vec<(String, Vec<u8>)>,
    broken: Vec<String>,
}

impl Round {
    /// Fails the test if any device failed. Call it last, so that one bad
    /// driver does not hide the results of the others.
    fn all_devices_worked(&self) {
        assert!(
            self.broken.is_empty(),
            "devices with a faulty driver: {:#?}",
            self.broken
        );
    }
}

fn draw_everywhere() -> Round {
    static RUN: AtomicU32 = AtomicU32::new(0);
    let id = RUN.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!("devices-{}-{id}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let list: Vec<Identity> = serde_json::from_slice(&probe(None, &dir).0).unwrap();
    let mut round = Round {
        pictures: vec![],
        broken: vec![],
    };
    for (n, id) in list.iter().enumerate() {
        let name = format!("{} ({})", id.name, id.backend);
        let mut fault = |what: String| match &id.not_used_because {
            Some(_) => println!("not used: {name}: {what}"),
            None => round.broken.push(format!("{name}: {what}")),
        };
        let (json, clean) = probe(Some(n), &dir);
        let Ok(d) = serde_json::from_slice::<Device>(&json) else {
            fault(format!(
                "crashed or froze while drawing. {}",
                String::from_utf8_lossy(&json)
            ));
            continue;
        };
        if !clean {
            fault("crashed while closing".into());
        }
        let Some(file) = d.picture.file else {
            fault(format!("{:?}", d.picture.error));
            continue;
        };
        let file = std::io::BufReader::new(std::fs::File::open(dir.join(file)).unwrap());
        let mut r = png::Decoder::new(file).read_info().unwrap();
        let mut p = vec![0; r.output_buffer_size().unwrap()];
        r.next_frame(&mut p).unwrap();
        assert_eq!(p.len(), (TEST_SIZE * TEST_SIZE * 4) as usize);
        round.pictures.push((name, p));
    }
    std::fs::remove_dir_all(&dir).unwrap();
    assert!(
        !round.pictures.is_empty(),
        "no GPU or software driver could draw"
    );
    round
}

/// Mean FLIP, and the mean of the worst 32x32 block, so that a small missing
/// detail cannot hide in a large correct picture.
fn flip(a: &[u8], b: &[u8]) -> (f32, f32) {
    let rgb = |p: &[u8]| -> Vec<u8> {
        p.as_chunks::<4>()
            .0
            .iter()
            .flat_map(|c| [c[0], c[1], c[2]])
            .collect()
    };
    let n = TEST_SIZE as usize;
    let img = |p| nv_flip::FlipImageRgb8::with_data(TEST_SIZE, TEST_SIZE, &rgb(p));
    let e = nv_flip::flip(&img(a), &img(b), nv_flip::DEFAULT_PIXELS_PER_DEGREE).to_vec();
    let mean = e.iter().sum::<f32>() / e.len() as f32;
    let mut worst = 0f32;
    for by in (0..n).step_by(BLOCK) {
        for bx in (0..n).step_by(BLOCK) {
            let s: f32 = (by..by + BLOCK)
                .map(|y| e[y * n + bx..y * n + bx + BLOCK].iter().sum::<f32>())
                .sum();
            worst = worst.max(s / (BLOCK * BLOCK) as f32);
        }
    }
    (mean, worst)
}

#[test]
fn all_devices_draw_the_same_picture() {
    let round = draw_everywhere();
    let pics = &round.pictures;
    let mut failed = false;
    for i in 0..pics.len() {
        for j in i + 1..pics.len() {
            let (mean, worst) = flip(&pics[i].1, &pics[j].1);
            println!(
                "FLIP mean {mean:.5} worst block {worst:.5}  {} / {}",
                pics[i].0, pics[j].0
            );
            failed |= mean > 0.01 || worst > 0.05;
        }
    }
    assert!(!failed, "pictures differ too much, see the table above");
    round.all_devices_worked();
}

#[test]
fn repeat_pictures_are_identical() {
    let first = draw_everywhere();
    let mut compared = 0;
    for _ in 0..2 {
        let next = draw_everywhere();
        for (name, picture) in &next.pictures {
            if let Some((_, before)) = first.pictures.iter().find(|(n, _)| n == name) {
                assert!(before == picture, "{name} is not repeatable");
                compared += 1;
            }
        }
        next.all_devices_worked();
    }
    println!("{compared} repeats compared");
    first.all_devices_worked();
}

#[test]
fn flat_brand_colour_is_exact() {
    let round = draw_everywhere();
    for (name, p) in &round.pictures {
        // The bottom-right quarter's lower corner is a flat #FF5A00 patch.
        let at = ((TEST_SIZE - 8) * TEST_SIZE + TEST_SIZE - 8) as usize * 4;
        assert_eq!(p[at..at + 4], [0xFF, 0x5A, 0x00, 0xFF], "{name}");
    }
    round.all_devices_worked();
}

#[test]
fn a_frozen_device_test_is_stopped() {
    let mut endless = Command::new("ping");
    endless.args([if cfg!(windows) { "-n" } else { "-c" }, "60", "127.0.0.1"]);
    let begin = std::time::Instant::now();
    let said = output_within(&mut endless, std::time::Duration::from_secs(1)).unwrap_err();
    assert!(said.contains("froze"), "{said}");
    assert!(begin.elapsed().as_secs() < 10);
}
