//! See-through glass against answers that can be worked out by hand.
use std::sync::OnceLock;

use chitrak_scene::Scene;
use chitrak_world::{Choice, Gpu, Quality, World};

const SIDE: usize = 200;
/// The view is 4 m wide, so a pixel is 2 cm.
const VIEW: &str = "  camera at 0,0,10 look 0,0,0 ortho 4 tone none\n";
const DARK: &str = "  sky \"white.hdr\" power 0\n";
const CLEAR: &str = r#""KHR_materials_transmission":{"transmissionFactor":1}"#;

fn gpu() -> &'static Gpu {
    static GPU: OnceLock<Gpu> = OnceLock::new();
    GPU.get_or_init(|| Gpu::open(&Choice::Auto).unwrap())
}

/// An upright square of 8 m that looks towards the camera.
fn square(color: [f32; 3], rough: f32, more: &str) -> Vec<u8> {
    let mut data = Vec::new();
    for [x, y] in [[-4.0f32, -4.0f32], [4.0, -4.0], [4.0, 4.0], [-4.0, 4.0]] {
        for v in [x, y, 0.0, 0.0, 0.0, 1.0] {
            data.extend(v.to_le_bytes());
        }
    }
    for i in [0u16, 1, 2, 0, 2, 3] {
        data.extend(i.to_le_bytes());
    }
    let [r, g, b] = color;
    let mut json = format!(
        r#"{{"asset":{{"version":"2.0"}},"scenes":[{{"nodes":[0]}}],"scene":0,"nodes":[{{"mesh":0}}],
"extensionsUsed":["KHR_materials_transmission","KHR_materials_volume","KHR_materials_ior"],
"meshes":[{{"primitives":[{{"attributes":{{"POSITION":0,"NORMAL":1}},"indices":2,"material":0}}]}}],
"materials":[{{"doubleSided":true,"pbrMetallicRoughness":{{"baseColorFactor":[{r},{g},{b},1],"metallicFactor":0,"roughnessFactor":{rough}}},{more}}}],
"buffers":[{{"byteLength":108}}],
"bufferViews":[{{"buffer":0,"byteLength":96,"byteStride":24}},{{"buffer":0,"byteOffset":96,"byteLength":12}}],
"accessors":[{{"bufferView":0,"componentType":5126,"count":4,"type":"VEC3","min":[-4,-4,0],"max":[4,4,0]}},
{{"bufferView":0,"byteOffset":12,"componentType":5126,"count":4,"type":"VEC3"}},
{{"bufferView":1,"componentType":5123,"count":6,"type":"SCALAR"}}]}}"#
    );
    while json.len() % 4 != 0 {
        json.push(' ');
    }
    let mut glb = b"glTF".to_vec();
    let total = 12 + 8 + json.len() + 8 + data.len();
    for n in [2, total as u32, json.len() as u32, 0x4E4F_534A] {
        glb.extend(n.to_le_bytes());
    }
    glb.extend(json.as_bytes());
    for n in [data.len() as u32, 0x004E_4942] {
        glb.extend(n.to_le_bytes());
    }
    glb.extend(data);
    glb
}

fn load(name: &str) -> Result<Vec<u8>, String> {
    let glass = |color, rough| square(color, rough, &format!(r#""extensions":{{{CLEAR}}}"#));
    let thick = |ior: f32, more: &str| {
        square(
            [1.0; 3],
            0.0,
            &format!(
                r#""extensions":{{{CLEAR},"KHR_materials_ior":{{"ior":{ior}}},"KHR_materials_volume":{{"thicknessFactor":1{more}}}}}"#
            ),
        )
    };
    Ok(match name {
        "white.hdr" => {
            let mut hdr = b"#?RADIANCE\nFORMAT=32-bit_rle_rgbe\n\n-Y 4 +X 8\n".to_vec();
            hdr.extend([128, 128, 128, 129].repeat(32));
            hdr
        }
        "lamp.glb" => square([0.0; 3], 1.0, r#""emissiveFactor":[1,1,1]"#),
        "red lamp.glb" => square([0.0; 3], 1.0, r#""emissiveFactor":[1,0,0]"#),
        "clear.glb" => glass([1.0; 3], 0.0),
        "tinted.glb" => glass([0.5, 1.0, 0.25], 0.0),
        "frosted.glb" => glass([1.0; 3], 0.4),
        "matt.glb" => glass([1.0; 3], 1.0),
        "bent.glb" => thick(1.5, ""),
        "not bent.glb" => thick(1.0, ""),
        "syrup.glb" => thick(
            1.5,
            r#","attenuationDistance":0.5,"attenuationColor":[0.5,1,0.1]"#,
        ),
        _ => return Err("not found".into()),
    })
}

fn world(head: &str, body: &str) -> World {
    let text = format!("size {SIDE}x{SIDE} fps 30 length 1s\n{head}\nworld\n{body}\n");
    let scene = Scene::parse(&text, &[]).unwrap_or_else(|e| panic!("{text}\n{e:?}"));
    World::new(&scene, gpu(), &load, [SIDE as u32; 2], Quality::Final)
        .unwrap_or_else(|e| panic!("{e:?}"))
}

fn light(body: &str) -> Vec<[f32; 4]> {
    world("", &format!("{VIEW}{body}")).linear(0).unwrap()
}

/// The average of a small patch around a place in metres.
fn at(p: &[[f32; 4]], x: f32, y: f32) -> [f32; 3] {
    let [cx, cy] = [100.0 + x * 50.0, 100.0 - y * 50.0].map(|v| v as usize);
    let mut sum = [0.0; 3];
    for dy in 0..9 {
        for dx in 0..3 {
            let q = p[(cy + dy - 4) * SIDE + cx + dx - 1];
            (0..3).for_each(|k| sum[k] += q[k] / 27.0);
        }
    }
    sum
}

fn close(what: &str, got: [f32; 3], want: [f32; 3], by: f32) {
    println!("{what}: {got:.4?}, expected {want:.4?}");
    for (g, w) in got.iter().zip(want) {
        assert!((g - w).abs() <= by, "{what}: {got:?}, not {want:?}");
    }
}

/// White glass in a white surrounding cannot be seen, however rough it is.
#[test]
fn white_glass_in_white_stays_white() {
    for name in ["clear", "frosted", "matt", "bent"] {
        let p = light(&format!(
            "  sky \"white.hdr\" show yes\n  model \"{name}.glb\" scale 0.25"
        ));
        close(name, at(&p, 0.0, 0.0), [1.0; 3], 0.02);
        close(name, at(&p, 0.8, 0.8), [1.0; 3], 0.02);
    }
}

#[test]
fn glass_tints_what_is_behind_it() {
    let lamp = "  model \"lamp.glb\" at 0,0,-2\n";
    // Glass reflects 4% of light that comes straight at it.
    for (n, glasses) in [(1, "0"), (2, "0 1"), (3, "0 1 -1")] {
        let glasses: String = glasses
            .split(' ')
            .map(|z| format!("  model \"tinted.glb\" at 0,0,{z}\n"))
            .collect();
        let p = light(&format!("{DARK}{lamp}{glasses}"));
        let want = [0.5f32, 1.0, 0.25].map(|c| (c * 0.96).powi(n));
        close(&format!("{n} glasses"), at(&p, 0.0, 0.0), want, 0.01);
    }
}

#[test]
fn what_stands_in_front_of_glass_stays_as_it_is() {
    let p = light(&format!(
        "{DARK}  model \"red lamp.glb\" at -4,0,1\n  model \"frosted.glb\"\n  model \"lamp.glb\" at 0,0,-1"
    ));
    close("in front", at(&p, -0.5, 0.0), [1.0, 0.0, 0.0], 1e-3);
    // Close to its edge, too, the glass must not show what is in front of it.
    let beside = at(&p, 0.1, 0.0);
    close("beside", beside, [0.96; 3], 0.03);
}

/// Frosted glass spreads light as the GGX formula says: things near it stay sharp.
#[test]
fn frosted_glass_blurs_what_is_far_from_it() {
    for far in [0.05f32, 1.0] {
        let p = light(&format!(
            "{DARK}  model \"lamp.glb\" at -4,0,-{far}\n  model \"frosted.glb\""
        ));
        for x in [-0.6f32, -0.2, 0.2, 0.6] {
            let lean = ((x / far).atan() / 2.0).tan();
            let part = 0.5 * (1.0 - lean / (lean * lean + 0.16f32.powi(2)).sqrt());
            close(
                &format!("{far} m behind, {x} m aside"),
                at(&p, x, 0.0),
                [part * 0.96; 3],
                0.035,
            );
        }
    }
}

/// Where the edge between dark and light is, in metres.
fn edge(p: &[[f32; 4]]) -> f32 {
    let row = &p[100 * SIDE..101 * SIDE];
    let sum: f32 = row.iter().map(|p| p[0]).sum();
    let most = row.iter().map(|p| p[0]).fold(0.0, f32::max);
    sum / most * 0.02 - 2.0
}

#[test]
fn thick_glass_bends_light() {
    let shown = |name: &str| {
        edge(&light(&format!(
            "{DARK}  model \"lamp.glb\" at -4,0,-6\n  model \"{name}.glb\" turn 45deg"
        )))
    };
    let (bent, straight) = (shown("bent"), shown("not bent"));
    // Snell: a plate of 1 m at 45 degrees moves what is behind it aside.
    let s = std::f32::consts::FRAC_1_SQRT_2;
    let want = s * (1.0 - s / (1.5f32 * 1.5 - 0.5).sqrt());
    println!("moved from {straight:.3} to {bent:.3}, expected {want:.3}");
    assert!(straight.abs() < 0.03);
    assert!(((bent - straight).abs() - want).abs() < 0.03);
}

#[test]
fn thick_glass_takes_light_away_with_its_depth() {
    let p = light(&format!(
        "{DARK}  model \"lamp.glb\" at 0,0,-3\n  model \"syrup.glb\""
    ));
    let want = [0.25 * 0.96, 0.96, 0.01 * 0.96];
    close("1 m of syrup", at(&p, 0.0, 0.0), want, 0.01);
}

#[test]
fn glass_lets_light_through_onto_the_floor() {
    let floor = |thing: &str| {
        let p = world(
            "",
            &format!(
                "  camera at 0,1,0.001 look 0,0,0 ortho 1 tone none\n  light sun elevation 90 power 3.14159\n  ground fill #FFFFFF rough 1\n{thing}"
            ),
        )
        .linear(0)
        .unwrap();
        at(&p, 0.0, 0.0)[1]
    };
    let open = floor("");
    let [clear, tinted, solid] = ["clear", "tinted", "lamp"]
        .map(|n| floor(&format!("  model \"{n}.glb\" at 0,3,0 tilt 90deg")) / open);
    println!("clear {clear:.3}, tinted {tinted:.3}, solid {solid:.3}");
    assert!((clear - 0.96).abs() < 0.03 && solid < 0.01);
    // Shadows have no colour, only the right strength.
    assert!((tinted - 0.96 * 1.75 / 3.0).abs() < 0.03);
}

#[test]
fn the_background_shows_through_glass() {
    let look = |head: &str, thing: &str| {
        let mut world = world(head, &format!("{VIEW}{thing}"));
        let p = world.draw(0).unwrap();
        let i = (100 * SIDE + 100) * 4;
        [0, 1, 2, 3].map(|k| f32::from(p[i + k]) / 255.0)
    };
    let back = [0x40, 0x80, 0xC0].map(|v: u8| f32::from(v) / 255.0);
    let over = |[r, g, b, a]: [f32; 4]| {
        let c = [r, g, b];
        [0, 1, 2].map(|k| c[k] + (1.0 - a) * back[k])
    };
    let empty = look(
        "background #4080C0",
        &format!("{DARK}  model \"clear.glb\" at 9,0,0"),
    );
    assert_eq!(empty, [0.0; 4]);
    let tinted = look(
        "background #4080C0",
        &format!("{DARK}  model \"tinted.glb\""),
    );
    let want = [0, 1, 2].map(|k| back[k] * ([0.5f32, 1.0, 0.25][k] * 0.96).powf(1.0 / 2.2));
    close("tinted, over blue", over(tinted), want, 0.01);
    // A bright reflection stays bright although the glass covers little.
    let shiny = "  sky \"white.hdr\" power 25\n  model \"clear.glb\"";
    let got = over(look("background #4080C0", shiny));
    close("a bright reflection", got, [1.0; 3], 0.01);
    let clear = look(
        "background transparent",
        &format!("{DARK}  model \"clear.glb\""),
    );
    println!("clear, over nothing: {clear:.3?}");
    assert!(clear[3] < 0.03 && clear[..3].iter().all(|c| *c < 0.01));
}

#[test]
fn a_lamp_behind_frosted_glass_makes_it_glow() {
    let lamp = |z: f32| {
        let p = light(&format!(
            "  light point at 0,0,{z} size 0.01 power 100\n  model \"frosted.glb\""
        ));
        at(&p, 0.0, 0.0)[1]
    };
    // Both shine the same way, but 4% of the light is reflected and 96% goes through.
    let (behind, front) = (lamp(-2.0), lamp(2.0));
    println!("behind {behind:.3}, in front {front:.3}");
    assert!((behind / front / 24.0 - 1.0).abs() < 0.05);
}

/// The processor and the graphics card draw the same glass.
#[test]
fn the_processor_draws_the_same_glass() {
    let Ok(cpu) = Gpu::open(&Choice::Cpu) else {
        println!("not tested: no software device here");
        return;
    };
    let text = format!(
        "size 160x90 fps 30 length 1s\nbackground #4080C0\nworld\n{VIEW}  sky \"white.hdr\" power 0.5\n  model \"lamp.glb\" at -4,0,-1\n  model \"frosted.glb\" scale 0.1 at 0.3,0,0\n  model \"bent.glb\" scale 0.1 turn 40deg at -0.4,0.3,0.5\n  model \"tinted.glb\" scale 0.1 at 0,-0.4,1"
    );
    let scene = Scene::parse(&text, &[]).unwrap();
    let [a, b] = [gpu(), &cpu].map(|gpu| {
        let mut world = World::new(&scene, gpu, &load, [160, 90], Quality::Draft).unwrap();
        world.draw(0).unwrap()
    });
    let off = a.iter().zip(&b).filter(|(a, b)| a.abs_diff(**b) > 3);
    let part = off.count() as f32 / a.len() as f32;
    println!("{part:.5} of all numbers differ by more than 3 of 255");
    assert!(part < 0.005);
}
