//! Every GPU and software driver on this machine must draw the same picture.
use chitrak::gpu::{TEST_SIZE, adapters, draw_test_picture};

const BLOCK: usize = 32;

fn name(a: &wgpu::Adapter) -> String {
    let i = a.get_info();
    format!("{} ({:?})", i.name, i.backend)
}

/// Mean FLIP, and the mean of the worst 32x32 block, so that a small missing
/// detail cannot hide in a large correct picture.
fn flip(a: &[u8], b: &[u8]) -> (f32, f32) {
    let rgb = |p: &[u8]| -> Vec<u8> {
        p.chunks_exact(4).flat_map(|c| [c[0], c[1], c[2]]).collect()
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
    let adapters = adapters();
    assert!(!adapters.is_empty(), "no GPU or software driver found");
    let pics: Vec<_> = adapters
        .iter()
        .map(|a| (name(a), draw_test_picture(a).unwrap_or_else(|e| panic!("{}: {e}", name(a)))))
        .collect();
    let mut failed = false;
    for i in 0..pics.len() {
        for j in i + 1..pics.len() {
            let (mean, worst) = flip(&pics[i].1, &pics[j].1);
            println!("FLIP mean {mean:.5} worst block {worst:.5}  {} / {}", pics[i].0, pics[j].0);
            failed |= mean > 0.01 || worst > 0.05;
        }
    }
    assert!(!failed, "pictures differ too much, see the table above");
}

#[test]
fn repeat_pictures_are_identical() {
    let adapters = adapters();
    assert!(!adapters.is_empty(), "no GPU or software driver found");
    for a in adapters {
        let first = draw_test_picture(&a).unwrap();
        for _ in 0..3 {
            assert!(first == draw_test_picture(&a).unwrap(), "{} is not repeatable", name(&a));
        }
    }
}

#[test]
fn flat_brand_colour_is_exact() {
    let adapters = adapters();
    assert!(!adapters.is_empty(), "no GPU or software driver found");
    for a in adapters {
        let p = draw_test_picture(&a).unwrap();
        // The bottom-right quarter's lower corner is a flat #FF5A00 patch.
        let at = ((TEST_SIZE - 8) * TEST_SIZE + TEST_SIZE - 8) as usize * 4;
        assert_eq!(p[at..at + 4], [0xFF, 0x5A, 0x00, 0xFF], "{}", name(&a));
    }
}
