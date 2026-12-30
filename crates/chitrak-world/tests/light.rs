//! Light, shadow and camera against answers that can be worked out by hand.
//!
//! Most tests use `tone none` and read the picture before tone mapping: linear
//! light, and in the fourth number how much of the pixel is covered.
use std::f32::consts::PI;
use std::sync::OnceLock;

use chitrak_scene::Scene;
use chitrak_world::{Choice, Gpu, Quality, Tone, World};

const SIDE: usize = 200;

fn gpu() -> &'static Gpu {
    static GPU: OnceLock<Gpu> = OnceLock::new();
    GPU.get_or_init(|| Gpu::open(&Choice::Auto).unwrap())
}

/// A sky with the same light from everywhere.
fn white_sky() -> Vec<u8> {
    let mut hdr = b"#?RADIANCE\nFORMAT=32-bit_rle_rgbe\n\n-Y 4 +X 8\n".to_vec();
    // 128 / 256 x 2^(129 - 128) = 1
    hdr.extend([128, 128, 128, 129].repeat(32));
    hdr
}

/// Red, green, blue and grey quarters from left to right, and nothing above the middle.
fn sides_sky() -> Vec<u8> {
    let mut hdr = b"#?RADIANCE\nFORMAT=32-bit_rle_rgbe\n\n-Y 2 +X 4\n".to_vec();
    hdr.extend([0; 16]);
    hdr.extend([
        128, 0, 0, 129, 0, 128, 0, 129, 0, 0, 128, 129, 64, 64, 64, 129,
    ]);
    hdr
}

/// Dark, with one bright row 11 degrees above the horizon.
fn ring_sky() -> Vec<u8> {
    let mut hdr = b"#?RADIANCE\nFORMAT=32-bit_rle_rgbe\n\n-Y 8 +X 8\n".to_vec();
    for row in 0..8 {
        hdr.extend([if row == 3 { 128 } else { 0 }, 0, 0, 129].repeat(8));
    }
    hdr
}

/// One pixel, (204, 128, 230): a normal that leans 37 degrees towards +X.
const LEANING: [u8; 69] = [
    137, 80, 78, 71, 13, 10, 26, 10, 0, 0, 0, 13, 73, 72, 68, 82, 0, 0, 0, 1, 0, 0, 0, 1, 8, 2, 0,
    0, 0, 144, 119, 83, 222, 0, 0, 0, 12, 73, 68, 65, 84, 120, 156, 99, 56, 211, 240, 12, 0, 4, 78,
    2, 51, 247, 96, 16, 123, 0, 0, 0, 0, 73, 69, 78, 68, 174, 66, 96, 130,
];

/// A model file with one flat square of 8 m that looks up.
fn square(normal: &str, grey: u8, more: &str) -> Vec<u8> {
    let mut data = Vec::new();
    for [x, z] in [
        [-4.0f32, -4.0f32],
        [-4.0, 4.0],
        [4.0, 4.0],
        [-4.0, -4.0],
        [4.0, 4.0],
        [4.0, -4.0],
    ] {
        for v in [x, 0.0, z, 0.0, 1.0, 0.0, 1.0, 0.0, 0.0, 1.0, x, z] {
            data.extend(v.to_le_bytes());
        }
    }
    data.extend(LEANING);
    data.resize(data.len().next_multiple_of(4), 0);
    let mut json = format!(
        r#"{{"asset":{{"version":"2.0"}},"extensionsUsed":["KHR_materials_sheen"],"scenes":[{{"nodes":[0]}}],"scene":0,"nodes":[{{"mesh":0}}],
"meshes":[{{"primitives":[{{"attributes":{{"POSITION":0,"NORMAL":1,"TANGENT":2,"TEXCOORD_0":3}},"material":0}}]}}],
"materials":[{{{normal}"pbrMetallicRoughness":{{"baseColorFactor":[{grey},{grey},{grey},1],"metallicFactor":0,"roughnessFactor":1}}{more}}}],
"textures":[{{"source":0}}],"images":[{{"bufferView":1,"mimeType":"image/png"}}],"buffers":[{{"byteLength":{}}}],
"bufferViews":[{{"buffer":0,"byteLength":288,"byteStride":48}},{{"buffer":0,"byteOffset":288,"byteLength":69}}],
"accessors":[{{"bufferView":0,"componentType":5126,"count":6,"type":"VEC3","min":[-4,0,-4],"max":[4,0,4]}},
{{"bufferView":0,"byteOffset":12,"componentType":5126,"count":6,"type":"VEC3"}},
{{"bufferView":0,"byteOffset":24,"componentType":5126,"count":6,"type":"VEC4"}},
{{"bufferView":0,"byteOffset":40,"componentType":5126,"count":6,"type":"VEC2"}}]}}"#,
        data.len()
    );
    while !json.len().is_multiple_of(4) {
        json.push(' ');
    }
    let mut file = b"glTF".to_vec();
    file.extend(2u32.to_le_bytes());
    file.extend((28 + json.len() as u32 + data.len() as u32).to_le_bytes());
    for (kind, part) in [(b"JSON", json.as_bytes()), (b"BIN\0", &data)] {
        file.extend((part.len() as u32).to_le_bytes());
        file.extend(kind);
        file.extend(part);
    }
    file
}

fn world(body: &str) -> World {
    let text = format!("size {SIDE}x{SIDE} fps 30 length 10s\nworld\n{body}\n");
    let scene = Scene::parse(&text, &[]).unwrap_or_else(|e| panic!("{text}\n{e:?}"));
    let load = |name: &str| match name {
        "white.hdr" => Ok(white_sky()),
        "sides.hdr" => Ok(sides_sky()),
        "ring.hdr" => Ok(ring_sky()),
        "bumpy white.glb" => Ok(square(r#""normalTexture":{"index":0},"#, 1, "")),
        "bumpy black.glb" => Ok(square(r#""normalTexture":{"index":0},"#, 0, "")),
        "plain.glb" => Ok(square("", 0, "")),
        "cloth.glb" => Ok(square(
            "",
            0,
            r#","extensions":{"KHR_materials_sheen":{"sheenColorFactor":[1,1,1],"sheenRoughnessFactor":0.5}}"#,
        )),
        _ => Err("not found".into()),
    };
    let size = [SIDE as u32; 2];
    World::new(&scene, gpu(), &load, size, Quality::Final).unwrap_or_else(|e| panic!("{e:?}"))
}

fn frame(body: &str, n: u32) -> Vec<[f32; 4]> {
    world(body).linear(n).unwrap()
}

fn at(picture: &[[f32; 4]], x: usize, y: usize) -> [f32; 4] {
    picture[y * SIDE + x]
}

fn near(what: &str, got: f32, want: f32, percent: f32) {
    println!("{what}: {got:.4}, expected {want:.4}");
    assert!(
        (got - want).abs() <= want.abs() * percent / 100.0,
        "{what}: {got}, not {want}"
    );
}

/// The brief: a white object in a white surrounding stays within 2% of white.
#[test]
fn white_in_white_stays_white() {
    let mut worst = 0.0f32;
    for metal in [0, 1] {
        for rough in [0.0, 0.05, 0.1, 0.25, 0.5, 0.75, 1.0] {
            let picture = frame(
                &format!(
                    "  camera at 0,0,4 look 0,0,0 lens 100 tone none\n  sky \"white.hdr\"\n  sphere size 1 fill #FFFFFF rough {rough} metal {metal}"
                ),
                0,
            );
            let mut seen = 0;
            for p in picture.iter().filter(|p| p[3] > 0.999) {
                seen += 1;
                for c in &p[..3] {
                    worst = worst.max((c - 1.0).abs());
                }
            }
            println!(
                "rough {rough} metal {metal}: {:?}, {seen} pixels, worst so far {worst:.4}",
                at(&picture, 100, 100)
            );
            assert!(seen > 3000);
        }
    }
    assert!(worst < 0.02, "{worst} away from white");
}

const ABOVE: &str =
    "  camera at 0,20,0 look 0,0,0 ortho 4 tone none\n  ground fill #FFFFFF rough 1\n";

#[test]
fn light_gets_weaker_with_distance_as_the_formula_says() {
    // A small lamp of 100 W, 2 m above the middle: I = P / 4 pi, E = I cos / d2, L = E / pi.
    let picture = frame(
        &format!("{ABOVE}  light point at 0,2,0 size 0.02 power 100"),
        0,
    );
    let light = |x: f32| {
        let d2 = 4.0 + x * x;
        100.0 / (4.0 * PI) / d2 * (2.0 / d2.sqrt()) / PI
    };
    for (x, pixel) in [(0.01, 100), (1.01, 150), (1.79, 189)] {
        near(
            &format!("lamp, {x} m away"),
            at(&picture, pixel, 100)[0],
            light(x),
            4.0,
        );
    }
    let sun = frame(&format!("{ABOVE}  light sun elevation 90 power 3"), 0);
    near("sun from above", at(&sun, 30, 60)[0], 3.0 / PI, 4.0);
    let low = frame(&format!("{ABOVE}  light sun elevation 30 power 3"), 0);
    near(
        "sun at 30 degrees",
        at(&low, 30, 60)[1],
        3.0 * 0.5 / PI,
        5.0,
    );
}

#[test]
fn a_square_light_gives_the_light_of_its_whole_surface() {
    let picture = frame(
        &format!("{ABOVE}  light area at 0,1,0 look 0,0,0 size 2 power 100 fill #FF0000"),
        0,
    );
    // Add up small pieces of the square, each shining with P / (pi A).
    let expected = |x: f32| {
        let (n, radiance) = (200, 100.0 / (PI * 4.0));
        let piece = 2.0 / n as f32;
        let mut sum = 0.0;
        for i in 0..n * n {
            let p = |k: i32| (k as f32 + 0.5) * piece - 1.0;
            let d2 = (p(i % n) - x).powi(2) + p(i / n).powi(2) + 1.0;
            sum += piece * piece / (d2 * d2);
        }
        radiance * sum / PI
    };
    for (x, pixel) in [(0.01, 100), (1.01, 150)] {
        let p = at(&picture, pixel, 100);
        near(&format!("square light at {x} m"), p[0], expected(x), 4.0);
        assert!(p[1] < 1e-3 && p[2] < 1e-3, "a red light gave {p:?}");
    }
}

/// The part of the sky that a square roof hides from the floor under its middle.
fn hidden_by_roof(half: f32, height: f32) -> f32 {
    let x = half / height;
    let root = (1.0 + x * x).sqrt();
    4.0 / PI * (x / root) * (x / root).atan()
}

/// A black roof under a white sky: the floor loses what the roof hides, and no more.
#[test]
fn a_roof_keeps_the_light_of_the_sky_out() {
    let floor = |color: &str, more: &str| {
        let body = format!(
            "  camera at 0,0.2,9 look 0,0,0 ortho 0.2 tone none\n  sky \"white.hdr\"\n  ground fill {color} rough 1\n{more}"
        );
        at(&frame(&body, 0), 100, 100)[0]
    };
    // White less black leaves the matt part, which the formula is for.
    let matt = |more: &str| floor("#FFFFFF", more) - floor("#000000", more);
    let open = matt("");
    let mut worst = 0.0f32;
    for height in [0.25f32, 0.5, 1.0, 3.0] {
        let roof =
            format!("  box size 2x0.02x2 anchor bottom at 0,{height},0 fill #000000 rough 1");
        let got = matt(&roof) / open;
        let want = 1.0 - hidden_by_roof(1.0, height);
        println!("roof {height} m up: {got:.4} of the light, expected {want:.4}");
        worst = worst.max((got - want).abs());
    }
    assert!(worst < 0.03, "{worst} of the light too much or too little");
}

/// Undersides see the floor, which sends back its own share of the sky.
#[test]
fn undersides_are_lit_by_the_floor_and_not_by_the_sky_under_it() {
    // White less black leaves the matt part.
    let matt = |ground: &str| {
        let ball = |color: &str| {
            let body = format!(
                "  camera at 0,1,9 look 0,1,0 ortho 1.2 tone none\n  sky \"white.hdr\"\n{ground}  sphere size 1 at 0,1,0 fill {color} rough 1"
            );
            frame(&body, 0)
        };
        let (white, black) = (ball("#FFFFFF"), ball("#000000"));
        // Just under the highest point of the ball, and just above the lowest.
        [22, 177].map(|y| at(&white, 100, y)[0] - at(&black, 100, y)[0])
    };
    let (alone, above) = (matt(""), matt("  ground fill #808080 rough 1\n"));
    // The surface leans 21 degrees there, so 3.5% of what it sees is on the other side.
    // #808080 sends back 0.216 of the light.
    let (few, floor) = (0.035, 0.216);
    near("top", above[0] / alone[0], 1.0 - few + few * floor, 2.0);
    near(
        "underside",
        above[1] / alone[1],
        few + (1.0 - few) * floor,
        5.0,
    );
}

/// A painted-on bump does not stand out into light that only grazes the surface
/// (Estevez, Lecocq and Stein 2019, as in Cycles).
#[test]
fn bumps_stay_dark_when_light_grazes_the_surface() {
    let light = |model: &str, height: f32| {
        let body = format!(
            "  camera at 0,20,0 look 0,0,0 ortho 4 tone none\n  model \"{model}.glb\"\n  light sun azimuth 90 elevation {height} power 3 size 0"
        );
        at(&frame(&body, 0), 100, 100)[0]
    };
    // White less black leaves the matt part alone.
    let matt = |height| light("bumpy white", height) - light("bumpy black", height);
    let n = [204.0f32, 128.0, 230.0].map(|v| v / 255.0 * 2.0 - 1.0);
    let size = n.iter().map(|v| v * v).sum::<f32>().sqrt();
    let n = n.map(|v| v / size);
    let above = matt(90.0);
    for height in [60.0f32, 20.0, 5.0, 1.0] {
        let (sin, cos) = height.to_radians().sin_cos();
        let bump = (0.125 * (1.0 / (n[2] * n[2]) - 1.0)).min(1.0);
        let kept = 2.0 / (1.0 + (1.0 + bump * (1.0 / (sin * sin) - 1.0)).sqrt());
        let want = (n[0] * cos + n[2] * sin) / n[2] * kept;
        near(
            &format!("bump, sun {height} degrees high"),
            matt(height) / above,
            want,
            2.0,
        );
    }
}

/// How much light cloth sends back, by the formula of KHR_materials_sheen.
#[test]
fn cloth_shines_as_the_gltf_standard_says() {
    let cloth = |l: [f32; 3], v: [f32; 3]| {
        let h = [l[0] + v[0], l[1] + v[1], l[2] + v[2]];
        let nh = h[1] / h.iter().map(|x| x * x).sum::<f32>().sqrt();
        let narrow = 1.0 / (0.5f32 * 0.5);
        let d = (2.0 + narrow) * (1.0 - nh * nh).max(0.0).powf(narrow / 2.0) / (2.0 * PI);
        d / (4.0 * (l[1] + v[1] - l[1] * v[1])) * l[1]
    };
    for up in [0.3f32, 0.6, 0.9] {
        let v = [0.0, up, (1.0 - up * up).sqrt()];
        let mut all = 0.0;
        let k = 300;
        for i in 0..k * k {
            let y = ((i % k) as f32 + 0.5) / k as f32;
            let (sin, cos) = (((i / k) as f32 + 0.5) / k as f32 * 2.0 * PI).sin_cos();
            let r = (1.0 - y * y).sqrt();
            all += cloth([r * cos, y, r * sin], v) * 2.0 * PI / (k * k) as f32;
        }
        let seen = |model: &str, light: &str| {
            let body = format!(
                "  camera at 0,{},{} look 0,0,0 ortho 1 tone none\n  model \"{model}.glb\"\n{light}",
                v[1] * 9.0,
                v[2] * 9.0
            );
            at(&frame(&body, 0), 100, 100)[0]
        };
        let sky = "  sky \"white.hdr\"";
        let want = seen("plain", sky) * (1.0 - all) + all;
        near(
            &format!("cloth under a white sky, {up}"),
            seen("cloth", sky),
            want,
            2.0,
        );
        let sun = "  light sun azimuth 90 elevation 40 power 3 size 0";
        let (sin, cos) = 40.0f32.to_radians().sin_cos();
        let want = seen("plain", sun) * (1.0 - all) + 3.0 * cloth([cos, sin, 0.0], v);
        near(
            &format!("cloth in the sun, {up}"),
            seen("cloth", sun),
            want,
            2.0,
        );
    }
}

/// Rough surfaces gather the sky from all sides, also from near the horizon.
#[test]
fn rough_floors_reflect_the_whole_sky() {
    for rough in [1.0f32, 0.8, 0.5, 0.3] {
        // GGX seen from straight above, added up over the half sphere.
        let a = rough * rough;
        let mut want = 0.0;
        let k = 20_000;
        for i in 0..k {
            let nl = (i as f32 + 0.5) / k as f32;
            let row = nl.acos() / PI * 8.0 - 0.5;
            let sky = (1.0 - (row - 3.0).abs()).max(0.0);
            let nh = ((1.0 + nl) / 2.0).sqrt();
            let d = a * a / (PI * (nh * nh * (a * a - 1.0) + 1.0).powi(2));
            let g = 0.5 / (nl + (nl * nl * (1.0 - a * a) + a * a).sqrt());
            let f = 0.04 + 0.96 * (1.0 - nh).powi(5);
            want += sky * d * g * f * nl * 2.0 * PI / k as f32;
        }
        let body = format!(
            "  camera at 0,20,0 look 0,0,0 ortho 1 tone none\n  sky \"ring.hdr\" power 100\n  ground fill #000000 rough {rough}"
        );
        let got = at(&frame(&body, 0), 100, 100)[0];
        println!(
            "floor of roughness {rough}: {got:.4}, expected {:.4}",
            want * 100.0
        );
        // Each roughness is mixed from two of 8 blurred skies. Where the sky is nearly black that is
        // relatively coarse, so 0.25% of what a white sky gives (4.0) is allowed there.
        let off = (got - want * 100.0).abs();
        assert!(off <= (want * 6.0).max(0.01), "roughness {rough}: {got}");
    }
}

#[test]
fn a_spot_light_stays_in_its_cone() {
    let picture = frame(
        &format!("{ABOVE}  light spot at 0,2,0 look 0,0,0 cone 53.13 soft 0 size 0.02 power 100"),
        0,
    );
    // Half of 53.13 degrees reaches 1 m to the side at 2 m distance.
    near(
        "inside",
        at(&picture, 100, 100)[0],
        100.0 / (4.0 * PI) / 4.0 / PI,
        4.0,
    );
    assert!(
        at(&picture, 145, 100)[0] > 0.1,
        "{:?}",
        at(&picture, 145, 100)
    );
    assert!(
        at(&picture, 155, 100)[0] < 1e-4,
        "{:?}",
        at(&picture, 155, 100)
    );
}

#[test]
fn shadows_end_where_the_formula_says_and_are_soft() {
    // The sun comes from the right at 45 degrees and is 10 degrees wide.
    let picture = frame(
        "  camera at 0,20,0 look 0,0,0 ortho 4 tone none\n  ground fill #FFFFFF rough 1\n  box size 1 anchor bottom fill #FFFFFF\n  light sun azimuth 90 elevation 45 power 3 size 10",
        0,
    );
    let lit = at(&picture, 5, 100)[0];
    let row: Vec<f32> = (0..75).map(|x| at(&picture, x, 100)[0] / lit).collect();
    let place = |level: f32| {
        let i = row.iter().position(|v| *v < level).unwrap();
        let part = (row[i - 1] - level) / (row[i - 1] - row[i]);
        // Pixel 100 is the middle, 50 pixels are a metre, and i - 1 has its middle at i - 0.5.
        (i as f32 - 0.5 + part - 100.0) / 50.0
    };
    let (soft, half, dark) = (place(0.95), place(0.5), place(0.05));
    println!("shadow from {soft:.3} over {half:.3} to {dark:.3} m");
    // The edge of the box is at -0.5 and 1 m high.
    let reach = |degrees: f32| -0.5 - 1.0 / degrees.to_radians().tan();
    assert!((half - reach(45.0)).abs() < 0.03, "{half}");
    // 5% and 95% of a disc's area lie at 0.806 of its radius from the middle.
    assert!((soft - reach(45.0 - 4.03)).abs() < 0.04, "{soft}");
    assert!((dark - reach(45.0 + 4.03)).abs() < 0.04, "{dark}");
    assert!(
        row[72] < 0.01,
        "light leaks in at the foot of the box: {}",
        row[72]
    );
}

#[test]
fn lamps_inside_the_scene_throw_shadows_to_every_side() {
    let picture = frame(
        "  camera at 0,20,0 look 0,0,0 ortho 8 tone none\n  ground fill #FFFFFF rough 1\n  light point at 0,1,0 size 0.02 power 100\n  box size 0.4 at 1.5,0.2,0 fill #FFFFFF\n  box size 0.4 at -1.5,0.2,0 fill #FFFFFF\n  box size 0.4 at 0,0.2,1.5 fill #FFFFFF\n  box size 0.4 at 0,0.2,-1.5 fill #FFFFFF",
        0,
    );
    // 25 pixels are a metre. Shadows reach from 1.7 m to 1.7 / 0.6 = 2.83 m.
    for (x, y) in [
        (100 + 56, 100),
        (100 - 56, 100),
        (100, 100 + 56),
        (100, 100 - 56),
    ] {
        assert!(
            at(&picture, x, y)[0] < 1e-3,
            "no shadow at {x},{y}: {:?}",
            at(&picture, x, y)
        );
    }
    for (x, y) in [(140, 140), (60, 60), (100 + 80, 100), (100, 100 - 80)] {
        assert!(
            at(&picture, x, y)[0] > 0.01,
            "no light at {x},{y}: {:?}",
            at(&picture, x, y)
        );
    }
}

/// The middle and the half width of everything that covers a pixel.
fn blob(picture: &[[f32; 4]]) -> ([f32; 2], [f32; 2]) {
    let (mut sum, mut middle) = (0.0, [0.0; 2]);
    let (mut low, mut high) = ([f32::MAX; 2], [f32::MIN; 2]);
    for (i, p) in picture.iter().enumerate().filter(|(_, p)| p[3] > 0.0) {
        let place = [(i % SIDE) as f32 + 0.5, (i / SIDE) as f32 + 0.5];
        sum += p[3];
        for k in 0..2 {
            middle[k] += place[k] * p[3];
            low[k] = low[k].min(place[k] - 0.5);
            high[k] = high[k].max(place[k] + 0.5);
        }
    }
    let half = [0, 1].map(|k| (high[k] - low[k]) / 2.0);
    (middle.map(|m| m / sum), half)
}

#[test]
fn the_camera_puts_things_where_a_real_lens_would() {
    // A 36 mm lens sees 1 m at 1 m, so 5 m at 5 m.
    let ball = "  sky studio\n  sphere size 0.1 at 1,0.5,0 fill #FFFFFF\n";
    let (middle, _) = blob(&frame(
        &format!("{ball}  camera at 0,0,5 look 0,0,0 lens 36"),
        0,
    ));
    assert!(
        (middle[0] - 140.0).abs() < 0.2 && (middle[1] - 80.0).abs() < 0.2,
        "{middle:?}"
    );
    let (middle, _) = blob(&frame(
        &format!("{ball}  camera at 0,0,5 look 0,0,0 ortho 4"),
        0,
    ));
    assert!(
        (middle[0] - 150.0).abs() < 0.2 && (middle[1] - 75.0).abs() < 0.2,
        "{middle:?}"
    );
    // From the right side, +Z is on the left.
    let (middle, _) = blob(&frame(
        "  sky studio\n  sphere size 0.1 at 0,0,1 fill #FFFFFF\n  camera at 5,0,0 look 0,0,0 lens 36",
        0,
    ));
    assert!((middle[0] - 60.0).abs() < 0.2, "{middle:?}");
}

#[test]
fn things_out_of_focus_blur_as_wide_as_the_lens_says() {
    // Lens 50 mm at f/1: 50 mm wide. Focus at half a metre, ball at 4 m.
    let picture = frame(
        "  sky studio\n  sphere size 0.1 at 0,0,-2 fill #FFFFFF\n  camera at 0,0,2 look 0,0,0 lens 50 fstop 1 focus 0.5",
        0,
    );
    let (middle, half) = blob(&picture);
    // At the ball the cone of the lens is 0.05 x (4 - 0.5) / 0.5 wide. The spread of an
    // even disc is a quarter of its width, and the ball adds its own.
    let pixels = |metres: f32| metres / (4.0 * 36.0 / 50.0) * SIDE as f32;
    let expected = pixels(0.35).hypot(pixels(0.1)) / 4.0;
    assert!(
        (middle[0] - 100.0).abs() < 0.3 && (middle[1] - 100.0).abs() < 0.3,
        "{middle:?}"
    );
    assert!(half[0] < pixels(0.45) / 2.0 + 1.0, "{half:?}");
    for k in 0..2 {
        let (mut sum, mut all) = (0.0, 0.0);
        for (i, p) in picture.iter().enumerate() {
            let place = [i % SIDE, i / SIDE][k] as f32 + 0.5;
            sum += p[3] * (place - middle[k]).powi(2);
            all += p[3];
        }
        near(
            "spread of the blur in pixels",
            (sum / all).sqrt(),
            expected,
            4.0,
        );
    }
}

#[test]
fn movement_blurs_over_the_time_the_shutter_is_open() {
    let ball = "  sky studio\n  camera at 0,0,5 look 0,0,0 ortho 4 shutter 0.5\n  sphere size 0.1 fill #FFFFFF\n";
    // 30 m/s is 1 m a frame, and half of it with the shutter: 25 pixels, plus the ball's 5.
    let moving = format!("{ball}    x: 0s -30, 2s 30 ease linear");
    let (middle, half) = blob(&frame(&moving, 30));
    println!("middle {middle:?}, half width {half:?}");
    assert!((middle[0] - 100.0).abs() < 0.5 && (half[0] - 15.0).abs() < 1.5 && half[1] < 4.0);
    // A jump is not a movement: nothing shows between the two places.
    let jump = format!("{ball}    x: 0s 0, 1s 1 ease step");
    for n in [29, 30] {
        let (_, half) = blob(&frame(&jump, n));
        assert!(half[0] < 4.0, "frame {n}: {half:?}");
    }
}

#[test]
fn turn_tilt_and_roll_go_the_way_the_reference_says() {
    let look = "  sky studio\n  camera at 0,0,9 look 0,0,0 ortho 4\n";
    let place = |body: &str| blob(&frame(&format!("{look}{body}"), 0)).0;
    let ball =
        |at: &str, turn: &str| format!("  group {turn}\n    sphere size 0.1 at {at} fill #FFFFFF");
    // Turning moves the front to the right, tilting the front down, rolling the top to the right.
    assert!(place(&ball("0,0,1", "turn 90"))[0] > 145.0);
    assert!(place(&ball("0,0,1", "tilt 90"))[1] > 145.0);
    assert!(place(&ball("0,1,0", "roll 90"))[0] > 145.0);
}

/// Blender puts the middle of a sky picture towards +X, and its left edge towards -X.
#[test]
fn skies_lie_where_blender_puts_them() {
    let see = |look: &str, turn: u32| {
        let body = format!(
            "  camera at 0,0,0 look {look} lens 200 tone none\n  sky \"sides.hdr\" show yes power 2 turn {turn}"
        );
        let [r, g, b, a] = at(&frame(&body, 0), 100, 100);
        assert!((a - 1.0).abs() < 1e-3);
        [r, g, b].map(|v| (v * 10.0).round() / 10.0)
    };
    let (red, green, blue, grey) = ([2.0, 0.0, 0.0], [0.0, 2.0, 0.0], [0.0, 0.0, 2.0], [1.0; 3]);
    // The middles of the quarters, looking down at 45 degrees.
    assert_eq!(see("-1,-1.41,-1", 0), red);
    assert_eq!(see("1,-1.41,-1", 0), green);
    assert_eq!(see("1,-1.41,1", 0), blue);
    assert_eq!(see("-1,-1.41,1", 0), grey);
    assert_eq!(see("1,1.41,1", 0), [0.0; 3]);
    // Turning moves what is in front to the right.
    assert_eq!(see("1,-1.41,1", 90), grey);
}

#[test]
fn frames_do_not_depend_on_each_other() {
    let body = "  camera at 0,1,4 look 0,0.4,0 fstop 1.4\n  light area at 2,3,2 look 0,0,0 size 1 power 100\n  sky studio\n  ground fill #B8B8B8\n  box size 0.8 anchor bottom fill #FF5A00\n    turn: 0s 0, 10s 360 ease linear";
    let mut one = world(body);
    let (a, b) = (one.draw(3).unwrap(), one.draw(90).unwrap());
    assert!(a != b);
    let mut two = world(body);
    assert!(two.draw(90).unwrap() == b && two.draw(3).unwrap() == a);
}

/// The same picture from the graphics card and from the processor, which use different drivers.
#[test]
fn the_processor_draws_the_same_picture() {
    let Ok(cpu) = Gpu::open(&Choice::Cpu) else {
        println!("not tested: no software device here");
        return;
    };
    let text = "size 160x90 fps 30 length 1s\nworld\n  camera at 1,1.2,4 look 0,0.4,0 fstop 2\n  sky studio\n  light area at 2,3,2 look 0,0,0 size 1 power 150\n  light point at -1,1,1 power 30 fill #FF8A3D\n  ground fill #B8B8B8\n  box size 0.8 anchor bottom at -0.7,0,0 fill #FF5A00\n  sphere size 0.8 anchor bottom at 0.5,0,0 fill #1FB5A880 rough 0.2 metal 1";
    let scene = Scene::parse(text, &[]).unwrap();
    let draw = |gpu| {
        let none = |_: &str| Err("none".into());
        World::new(&scene, gpu, &none, [160, 90], Quality::Draft)
            .unwrap()
            .draw(3)
            .unwrap()
    };
    let (a, b) = (draw(gpu()), draw(&cpu));
    let off: Vec<u8> = a.iter().zip(&b).map(|(a, b)| a.abs_diff(*b)).collect();
    let mean = off.iter().map(|v| f64::from(*v)).sum::<f64>() / off.len() as f64;
    let far = off.iter().filter(|v| **v > 8).count() as f64 / off.len() as f64;
    println!(
        "{} and {}: mean {mean:.3} of 255, {:.2}% further than 8",
        gpu().name(),
        cpu.name(),
        far * 100.0
    );
    assert!(mean < 0.5 && far < 0.01, "mean {mean}, far {far}");
}

#[test]
fn without_a_camera_everything_is_in_view() {
    let picture = frame(
        "  sphere size 3 at 50,0,0 fill #FFFFFF\n  sphere size 3 at 56,2,0 fill #FFFFFF",
        0,
    );
    let (middle, half) = blob(&picture);
    println!("middle {middle:?}, half width {half:?}");
    assert!(half[0] > 60.0 && half[0] < 99.0, "{half:?}");
    // The standard sky lights a white ball without burning it out.
    let light = at(&picture, 60, 110)[0];
    assert!(light > 0.2 && light < 3.0, "{light}");
}

#[test]
fn agx_matches_blender() {
    let file = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../suites/tone/reference.json"
    );
    let reference: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(file).unwrap()).unwrap();
    let three = |v: &serde_json::Value| [0, 1, 2].map(|i| v[i].as_f64().unwrap() as f32);
    let pairs = reference["agx"].as_array().unwrap();
    let light: Vec<[f32; 4]> = pairs
        .iter()
        .map(|p| three(&p[0]))
        .map(|[r, g, b]| [r, g, b, 1.0])
        .collect();
    let ours = gpu()
        .tone([light.len() as u32, 1], &light, 1.0, Tone::Agx)
        .unwrap();
    let (mut sum, mut grey) = (0.0, 0.0f32);
    for (i, (p, ours)) in pairs.iter().zip(ours.as_chunks::<4>().0).enumerate() {
        for (want, got) in three(&p[1]).into_iter().zip(ours) {
            let off = (want * 255.0 - f32::from(*got)).abs();
            sum += off;
            if i < 128 {
                grey = grey.max(off);
            }
        }
    }
    let mean = sum / (pairs.len() * 3) as f32;
    println!("mean {mean:.2} of 255, greys at most {grey:.2}");
    assert!(mean < 1.0 && grey < 2.5);
}

#[test]
fn the_other_tones_are_exact() {
    // 0.2158605 is 128 of 255 in sRGB, and 0.6 of cover is 153.
    let light = [
        [0.0, 0.2158605, 1.0, 1.0],
        [0.6; 4],
        [9.0, 0.0, 0.0, 1.0],
        [0.0; 4],
    ];
    let plain = gpu().tone([4, 1], &light, 1.0, Tone::None).unwrap();
    // Not covered pixels stay empty, and half covered ones are premultiplied.
    assert_eq!(
        plain,
        [
            0, 128, 255, 255, 153, 153, 153, 153, 255, 0, 0, 255, 0, 0, 0, 0
        ]
    );
    // Khronos PBR Neutral keeps a base colour as it is, apart from the 4% that glass reflects.
    let neutral = gpu()
        .tone([1, 1], &[[0.34, 0.24, 0.14, 1.0]], 1.0, Tone::Neutral)
        .unwrap();
    let srgb = |v: f32| ((1.055 * v.powf(1.0 / 2.4) - 0.055) * 255.0).round() as i32;
    for (got, want) in neutral.iter().zip([0.30, 0.20, 0.10]) {
        assert!((i32::from(*got) - srgb(want)).abs() <= 1, "{neutral:?}");
    }
}

#[test]
fn what_cannot_be_drawn_yet_is_named() {
    let text = "size 9x9 fps 30 length 1s\nfont \"a.ttf\"\nworld\n  text \"Hi\" size 1 fill #FFFFFF\n  model \"gone.glb\"\n  sky \"broken.hdr\"";
    let scene = Scene::parse(text, &[]).unwrap();
    let load = |name: &str| {
        if name == "broken.hdr" {
            Ok(b"#?RADIANCE\n\n-Y 9 +X 9\nab".to_vec())
        } else {
            Err("not found".into())
        }
    };
    let errors = World::new(&scene, gpu(), &load, [9, 9], Quality::Draft)
        .err()
        .unwrap();
    let said = format!("{errors:?}");
    println!("{said}");
    assert_eq!(errors.iter().map(|e| e.line).collect::<Vec<_>>(), [4, 5, 6]);
    assert!(said.contains("text") && said.contains("gone.glb") && said.contains("broken.hdr"));
}
