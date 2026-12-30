//! Flat and solid titles and flat pictures inside the world.
use std::sync::OnceLock;

use chitrak_scene::Scene;
use chitrak_world::{Choice, Gpu, Quality, World};

const SIDE: usize = 200;

fn gpu() -> &'static Gpu {
    static GPU: OnceLock<Gpu> = OnceLock::new();
    GPU.get_or_init(|| Gpu::open(&Choice::Auto).unwrap())
}

fn load(name: &str) -> Result<Vec<u8>, String> {
    let assets = concat!(env!("CARGO_MANIFEST_DIR"), "/../../suites/assets");
    match name {
        "inter.ttf" => std::fs::read(format!("{assets}/fonts/Inter.ttf")),
        // Left half #808080, right half red with half its opacity.
        "card.svg" => Ok(br##"<svg xmlns="http://www.w3.org/2000/svg" width="200" height="100"><rect width="100" height="100" fill="#808080"/><rect x="100" width="100" height="100" fill="#FF0000" fill-opacity="0.5"/></svg>"##.to_vec()),
        _ => return Err("not found".into()),
    }
    .map_err(|e| e.to_string())
}

fn scene(body: &str) -> Scene {
    let text = format!("size {SIDE}x{SIDE} fps 30 length 10s\nfont \"inter.ttf\"\nworld\n{body}\n");
    Scene::parse(&text, &[]).unwrap_or_else(|e| panic!("{text}\n{e:?}"))
}

/// 100 pixels are a metre, and the middle of the picture is the zero point.
const CAMERA: &str = "  camera at 0,0,5 look 0,0,0 ortho 2 tone none\n";

/// Linear light and cover, premultiplied.
fn frame(body: &str, n: u32) -> Vec<[f32; 4]> {
    let mut world = World::new(
        &scene(&format!("{CAMERA}{body}")),
        gpu(),
        &load,
        [SIDE as u32; 2],
        Quality::Final,
    )
    .unwrap_or_else(|e| panic!("{e:?}"));
    world.linear(n).unwrap()
}

fn cover(picture: &[[f32; 4]]) -> f32 {
    picture.iter().map(|p| p[3]).sum()
}

fn close(what: &str, got: [f32; 4], want: [f32; 4], by: f32) {
    let off = (0..4).map(|i| (got[i] - want[i]).abs()).fold(0.0, f32::max);
    assert!(off <= by, "{what}: {got:?}, not {want:?}");
}

/// The same text drawn by the 2D part, as cover from 0 to 1. It places letters only
/// to a part of a pixel, so it is drawn 8 times finer and averaged.
fn flat_2d(text: &str) -> Vec<f32> {
    let text = format!(
        "size {SIDE}x{SIDE} fps 30 length 10s\nbackground transparent\nfont \"inter.ttf\"\n{text}"
    );
    let scene = Scene::parse(&text, &[]).unwrap_or_else(|e| panic!("{e:?}"));
    let artist = chitrak_draw::Artist::new(scene, &load).unwrap();
    let fine = SIDE * 8;
    let picture = artist.draw(0, &mut artist.canvas_at([fine as u32; 2]), None);
    let mut cover = vec![0.0; SIDE * SIDE];
    for (i, p) in picture.chunks(4).enumerate() {
        cover[i / fine / 8 * SIDE + i % fine / 8] += f32::from(p[3]) / 255.0 / 64.0;
    }
    cover
}

#[test]
fn flat_pictures_keep_their_colour_and_size() {
    let p = frame(
        "  light sun power 9\n  image \"card.svg\" size 1x0.5 at 0.2,0.3,0",
        0,
    );
    let at = |x: usize, y: usize| p[y * SIDE + x];
    // It goes from -0.3 to 0.7 m across and from 0.05 to 0.55 m up.
    close(
        "left half",
        at(90, 70),
        [0.2159, 0.2159, 0.2159, 1.0],
        0.004,
    );
    close("right half", at(150, 70), [0.5, 0.0, 0.0, 0.5], 0.02);
    for (x, y) in [(68, 70), (171, 70), (100, 43), (100, 96)] {
        close("outside", at(x, y), [0.0; 4], 0.001);
    }
    let all = cover(&p);
    println!("cover {all}");
    assert!((all - 3750.0).abs() < 20.0, "{all}");
}

#[test]
fn flat_text_looks_as_in_2d() {
    for (three, two) in [
        (
            "text \"Ágil 8%\" size 0.45 weight 700 fill #FFFFFF at 0,0.1,0",
            "text \"Ágil 8%\" size 45 weight 700 fill #FFFFFF at 100,90 anchor center",
        ),
        (
            "text \"One two three\" size 0.3 wrap 1.2 align center spacing 0.02 line 1.1 fill #FFFFFF stroke #FFFFFF 0.03 at 0,0,0",
            "text \"One two three\" size 30 wrap 120 align center spacing 2 line 1.1 fill #FFFFFF stroke #FFFFFF 3 at 100,100 anchor center",
        ),
        (
            "text \"Glow\" size 0.5 fill linear 0deg #FFFFFF, #FFFFFF00 shadow 0.05,0.1 0.1 #FFFFFF80 opacity 0.8 at 0,0,0",
            "text \"Glow\" size 50 fill linear 0deg #FFFFFF, #FFFFFF00 shadow 5,10 10 #FFFFFF80 opacity 0.8 at 100,100 anchor center",
        ),
        (
            "text \"Soft\" size 0.5 fill #FFFFFF blur 0.04 at 0,0,0",
            "text \"Soft\" size 50 fill #FFFFFF blur 4 at 100,100 anchor center",
        ),
    ] {
        let (a, b) = (frame(&format!("  {three}"), 0), flat_2d(two));
        // 64 points in a pixel tell a see-through part to 1/64, and an edge less exactly.
        let off = |a: &[f32; 4], b: &f32| (a[3] - b).abs();
        let seen = b.iter().filter(|b| **b > 0.0).count() as f32;
        let mean = a.iter().zip(&b).map(|(a, b)| off(a, b)).sum::<f32>() / seen;
        let worst = a.iter().zip(&b).map(|(a, b)| off(a, b)).fold(0.0, f32::max);
        let all = cover(&a) / b.iter().sum::<f32>();
        println!("{two}: mean {mean:.4}, worst {worst:.3}, all {all:.4}");
        assert!(mean < 0.02 && worst < 0.16, "{two}: {mean} {worst}");
        assert!((all - 1.0).abs() < 0.01, "{two}: {all}");
    }
}

#[test]
fn titles_pass_behind_and_in_front() {
    let ball = "  light sun\n  sphere size 0.3 fill #000000 rough 1\n";
    let word = |z: &str| {
        let text = format!("{ball}  text \"III\" size 1 weight 900 fill #00FF00 at 0,0,{z}");
        let p = frame(&text, 0);
        // The middle letter crosses the middle of the ball, the others are beside it.
        let green = |x: usize| (90..110).map(|y| p[y * SIDE + x][1]).sum::<f32>() / 20.0;
        (green(100), (0..80).map(green).fold(0.0, f32::max))
    };
    let (front, back) = (word("1"), word("-1"));
    println!("in front {front:?}, behind {back:?}");
    assert!(front.0 > 0.99 && back.0 < 0.1);
    assert!(front.1 > 0.99 && back.1 > 0.99);
    // It moves through: behind first, in front later.
    let moving = format!("{ball}  text \"III\" size 1 weight 900 fill #00FF00\n    z: 0s -1, 1s 1");
    let middle = |n| frame(&moving, n)[100 * SIDE + 100][1];
    assert!(middle(0) < 0.1 && middle(60) > 0.99);
}

#[test]
fn flat_things_are_seen_from_both_sides_and_not_from_the_edge() {
    let turned = |deg: u32| frame(&format!("  image \"card.svg\" size 1x0.5 turn {deg}"), 0);
    let (front, edge, back) = (turned(0), turned(90), turned(180));
    let at = 100 * SIDE + 80;
    close("front", front[at], [0.2159, 0.2159, 0.2159, 1.0], 0.004);
    close("back", back[at], [0.5, 0.0, 0.0, 0.5], 0.02);
    assert!(cover(&edge) < 50.0, "{}", cover(&edge));
}

#[test]
fn animated_looks_change_from_frame_to_frame() {
    let body = "  text \"I\" size 1 weight 900\n    fill: 0s #FF0000, 1s #0000FF ease linear\n    size: 0s 1, 1s 1.5 ease linear\n    opacity: 1s 1, 2s 0 ease linear";
    let mut world = World::new(
        &scene(&format!("{CAMERA}{body}")),
        gpu(),
        &load,
        [SIDE as u32; 2],
        Quality::Final,
    )
    .unwrap_or_else(|e| panic!("{e:?}"));
    let mut shot = |n| world.linear(n).unwrap();
    let (first, second, third) = (shot(0), shot(30), shot(45));
    close("start", first[100 * SIDE + 100], [1.0, 0.0, 0.0, 1.0], 0.01);
    close(
        "later",
        second[100 * SIDE + 100],
        [0.0, 0.0, 1.0, 1.0],
        0.01,
    );
    close(
        "fading",
        third[100 * SIDE + 100],
        [0.0, 0.0, 0.5, 0.5],
        0.03,
    );
    let ratio = cover(&second) / cover(&first);
    assert!((ratio - 2.25).abs() < 0.05, "{ratio}");
    // Frames do not depend on each other.
    assert_eq!(first, shot(0));
}

#[test]
fn missing_letters_and_files_are_named() {
    for (body, want) in [
        ("  text \"漢\" size 1 fill #FFFFFF", "漢"),
        ("  image \"gone.png\" size 1x1", "gone.png"),
    ] {
        let errors = World::new(&scene(body), gpu(), &load, [9, 9], Quality::Draft).err();
        let errors = errors.unwrap();
        assert!(
            errors[0].line == 4 && errors[0].message.contains(want),
            "{errors:?}"
        );
    }
}

#[test]
fn solid_text_has_the_shape_of_flat_text_and_its_depth() {
    let look = "size 0.8 weight 700 fill #FFFFFF";
    let flat = frame(&format!("  text \"Bág&\" {look}"), 0);
    let solid = |more: &str| {
        let text = format!("  text \"Bág&\" {look} depth 0.3 {more}");
        frame(&text, 0)
    };
    let front = solid("");
    let off = flat.iter().zip(&front).map(|(a, b)| (a[3] - b[3]).abs());
    let off = off.sum::<f32>() / cover(&flat);
    println!("flat and solid differ in {:.2}% of the cover", off * 100.0);
    assert!(off < 0.02, "{off}");
    // From the side it is a bar as wide as the text is deep.
    let side = solid("turn 90");
    let row = |y: usize| (0..SIDE).map(|x| side[y * SIDE + x][3]).sum::<f32>();
    let wide = (60..130).map(row).fold(0.0, f32::max);
    assert!((wide - 30.0).abs() < 0.3, "{wide} pixels deep");
    // From no side can one look through a gap between its triangles.
    for (turn, tilt) in [(0, 0), (40, 30), (140, -30), (180, 0), (270, 45)] {
        let p = solid(&format!("turn {turn} tilt {tilt}"));
        let full = |i: usize| p[i][3] > 0.9999;
        let inside: Vec<usize> = (SIDE + 1..SIDE * (SIDE - 1) - 1)
            .filter(|i| [i - 1, i + 1, i - SIDE, i + SIDE].into_iter().all(full))
            .collect();
        let gaps = inside.iter().filter(|i| !full(**i)).count();
        println!(
            "turn {turn} tilt {tilt}: {} pixels, {gaps} gaps",
            inside.len()
        );
        assert!(
            inside.len() > 1000 && gaps == 0,
            "{gaps} of {}",
            inside.len()
        );
    }
}

#[test]
fn letters_stand_on_the_floor() {
    for (what, body) in [
        (
            "solid",
            "text \"Hjg\" size 0.5 weight 700 depth 0.1 fill #FFFFFF anchor bottom",
        ),
        (
            "flat",
            "text \"Hjg\" size 0.5 weight 700 fill #FFFFFF anchor bottom",
        ),
        ("image", "image \"card.svg\" size 1x0.5 anchor bottom"),
    ] {
        let p = frame(&format!("  {body}"), 0);
        let row = |y: usize| (0..SIDE).map(|x| p[y * SIDE + x][3]).sum::<f32>();
        println!("{what}: above {}, below {}", row(98), row(101));
        assert!(row(98) > 3.0 && row(101) < 0.2, "{what}");
    }
}

#[test]
fn solid_letters_throw_shadows_and_change() {
    let text = "  light sun elevation 45 azimuth 0 power 3\n  box size 4x4x0.1 at 0,0,-0.6 fill #FFFFFF rough 1\n  text \"I\" weight 900 depth 0.1 fill #FF0000\n    size: 0s 0.5, 1s 1 ease linear";
    let light = |n: u32| {
        let p = frame(text, n);
        // The sun stands 45 degrees high in front, so the shadow lies half a metre lower.
        p[(100 + 53) * SIDE + 100][1]
    };
    let (small, open) = (light(0), frame(text, 0)[190 * SIDE + 20][1]);
    println!("in the shadow {small}, beside it {open}");
    assert!(small < 0.02 && open > 0.5);
    let red = |n: u32| {
        frame(text, n)
            .iter()
            .filter(|p| p[0] > 3.0 * p[1] + 0.05)
            .count() as f32
    };
    let grown = red(30) / red(0);
    assert!((grown - 4.0).abs() < 0.4, "{grown}");
}
