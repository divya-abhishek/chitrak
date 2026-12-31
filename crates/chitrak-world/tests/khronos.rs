//! Sample models of Khronos that carry their own right answers.
use std::sync::OnceLock;

use chitrak_scene::Scene;
use chitrak_world::{Choice, Gpu, Quality, Stage, World};

fn gpu() -> &'static Gpu {
    static GPU: OnceLock<Gpu> = OnceLock::new();
    GPU.get_or_init(|| Gpu::open(&Choice::Auto).unwrap())
}

const ASSETS: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../suites/assets");

fn draw(body: &str, size: [u32; 2]) -> Vec<[f32; 4]> {
    let text = format!(
        "size {}x{} fps 30 length 1s\nworld\n{body}\n",
        size[0], size[1]
    );
    let scene = Scene::parse(&text, &[]).unwrap_or_else(|e| panic!("{text}\n{e:?}"));
    let load = |name: &str| std::fs::read(format!("{ASSETS}/{name}")).map_err(|e| e.to_string());
    let mut world =
        World::new(&scene, gpu(), &load, size, Quality::Final).unwrap_or_else(|e| panic!("{e:?}"));
    world.linear(0).unwrap()
}

/// Every row has two tiles with moved pictures, and one with the right answer.
#[test]
fn moved_pictures_look_like_the_sample_beside_them() {
    // 200 pixels are a metre. The top row lies at 0.75, the bottom row at -1.25.
    let p = draw(
        "  camera at 0,-0.2,9 look 0,-0.2,0 ortho 3 tone none\n  sky studio\n  light sun azimuth 60 elevation 40 power 3 size 1\n  model \"models/TextureTransformMultiTest.glb\" clip none",
        [600, 600],
    );
    let rows = [
        "color",
        "glow",
        "normal",
        "metal and rough",
        "occlusion",
        "unlit",
        "coat",
        "coat rough",
        "coat normal",
    ];
    let mut wrong = vec![];
    for (i, row) in rows.iter().enumerate() {
        let y = (300.0 - (0.75 - 0.25 * i as f32 + 0.2) * 200.0) as usize;
        let tile = |x: f32, [right, down]: [i32; 2]| -> Vec<f32> {
            let x = 300 + (x * 200.0) as i32 + right;
            let y = y as i32 + down;
            // The edge is left out: there other things reflect and shade.
            let at = (0..32 * 32).map(|i| (y - 16 + i / 32) * 600 + x - 16 + i % 32);
            at.map(|i| p[i as usize][1]).collect()
        };
        let sample = tile(0.6, [0, 0]);
        let mean = sample.iter().sum::<f32>() / 1024.0;
        let spread = sample.iter().map(|p| (p - mean).abs()).sum::<f32>() / 1024.0;
        for x in [0.1, 0.35] {
            // The pictures do not lie in exactly the same place on their tiles.
            let off = |by| {
                let pairs = tile(x, by).into_iter().zip(&sample);
                pairs.map(|(a, b)| (a - b).abs()).sum::<f32>() / 1024.0
            };
            let off = (0..25)
                .map(|i| off([i % 5 - 2, i / 5 - 2]))
                .fold(f32::MAX, f32::min);
            println!("{row} at {x}: off {off:.4}, contrast of the sample {spread:.4}");
            if off > spread * 0.3 {
                wrong.push(*row);
            }
        }
    }
    assert!(wrong.is_empty(), "{wrong:?}");
}

/// The 20 models: each can be drawn, shows something, and names what is left out.
#[test]
fn twenty_sample_models_are_drawn() {
    const GLASS: &str = "KHR_materials_transmission";
    let models = [
        (
            "ABeautifulGame",
            "KHR_materials_transmission, KHR_materials_volume",
        ),
        ("AlphaBlendModeTest", ""),
        ("AnimatedMorphCube", ""),
        ("Avocado", ""),
        ("BoomBox", ""),
        ("Fox", ""),
        ("InterpolationTest", ""),
        ("Lantern", ""),
        ("MetalRoughSpheresNoTextures", ""),
        ("MorphStressTest", ""),
        ("NegativeScaleTest", ""),
        ("NormalTangentMirrorTest", ""),
        ("RecursiveSkeletons", ""),
        ("SheenChair", "KHR_materials_variants"),
        ("TextureSettingsTest", ""),
        ("TextureTransformMultiTest", ""),
        ("ToyCar", GLASS),
        ("TransmissionTest", "KHR_materials_transmission, KHR_xmp"),
        ("VertexColorTest", ""),
        ("WaterBottle", ""),
    ];
    assert_eq!(models.len(), 20);
    for (name, missing) in models {
        let text = format!(
            "size 160x90 fps 30 length 1s\nworld\n  sky studio\n  model \"models/{name}.glb\" fit 1\n"
        );
        let scene = Scene::parse(&text, &[]).unwrap();
        let load =
            |name: &str| std::fs::read(format!("{ASSETS}/{name}")).map_err(|e| e.to_string());
        let stage = Stage::load(&scene, &load).unwrap_or_else(|e| panic!("{name}: {e:?}"));
        let stage = stage.unwrap();
        let said = stage.notes().join(" ");
        assert_eq!(said.is_empty(), missing.is_empty(), "{name}: {said}");
        assert!(said.contains(missing), "{name}: {said}");
        let mut world = World::from_stage(stage, gpu(), [160, 90], Quality::Draft).unwrap();
        for frame in [0, 15] {
            let p = world.linear(frame).unwrap();
            assert!(p.iter().flatten().all(|v| v.is_finite()), "{name}");
            let cover = p.iter().map(|p| p[3]).sum::<f32>() / p.len() as f32;
            let light = p.iter().map(|p| p[1]).sum::<f32>() / p.len() as f32;
            println!("{name} frame {frame}: covers {cover:.3}, light {light:.3}");
            assert!(cover > 0.02 && light > 0.002, "{name}");
        }
    }
}
