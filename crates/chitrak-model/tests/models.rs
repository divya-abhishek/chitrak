//! Real models, positions from Blender, and files made to break the loader.
use chitrak_model::{Model, Problem};
use serde_json::{Value, json};

const SUITES: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../suites");

fn none(name: &str) -> Result<Vec<u8>, String> {
    Err(format!("{name} was not found"))
}

fn open(data: &[u8]) -> Result<Model, Problem> {
    Model::new(data, &none, &mut (2 << 30))
}

fn sample(name: &str) -> Model {
    let data = std::fs::read(format!("{SUITES}/assets/models/{name}.glb")).unwrap();
    open(&data).unwrap_or_else(|e| panic!("{name}: {e:?}"))
}

#[test]
fn the_approved_models_load_and_name_what_is_missing() {
    for (name, meshes, clips, missing) in [
        ("ABeautifulGame", 15, 0, &[][..]),
        ("AnimatedMorphCube", 1, 1, &[]),
        ("Fox", 1, 3, &[]),
        ("SheenChair", 4, 0, &["KHR_materials_variants"]),
        ("ToyCar", 3, 0, &[]),
        ("WaterBottle", 1, 0, &[]),
        ("hall", 9, 0, &[]),
    ] {
        let model = sample(name);
        assert_eq!(model.meshes.len(), meshes, "{name}");
        assert_eq!(model.clips.len(), clips, "{name}");
        assert_eq!(model.missing, missing, "{name}");
        let [low, high] = model.bounds(&model.pose(None, 0.0)).unwrap();
        println!(
            "{name}: {} triangles, {low:?} to {high:?}",
            model.triangles()
        );
        assert!(model.triangles() > 0 && (0..3).all(|i| low[i] < high[i]));
        for part in model.meshes.iter().flat_map(|m| &m.parts) {
            assert_eq!(part.normals.len(), part.positions.len(), "{name}");
        }
    }
}

#[test]
fn clips_repeat_and_unknown_ones_are_named() {
    let fox = sample("Fox");
    let run = fox.clip("Run").unwrap();
    let long = fox.clips[run].seconds;
    let height = |t: f64| fox.placed(&fox.pose(Some(run), t))[0].positions[0];
    let (a, b) = (height(0.25), height(0.25 + long * 3.0));
    assert!((0..3).all(|i| (a[i] - b[i]).abs() < 1e-3), "{a:?} {b:?}");
    let (message, fix) = fox.clip("Jump").unwrap_err();
    assert!(
        message.contains("Jump") && fix.contains("Survey, Walk, Run"),
        "{message} {fix}"
    );
    assert!(
        sample("WaterBottle")
            .clip("Run")
            .unwrap_err()
            .1
            .contains("no animation")
    );
}

/// One triangle with everything it needs, as text with its numbers inside.
fn triangle() -> Value {
    let mut bytes = vec![];
    for n in [0.0f32, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0] {
        bytes.extend(n.to_le_bytes());
    }
    // Times 0, 1, 2 and places x = 0, 10, 30.
    for n in [
        0.0f32, 1.0, 2.0, 0.0, 0.0, 0.0, 10.0, 0.0, 0.0, 30.0, 0.0, 0.0,
    ] {
        bytes.extend(n.to_le_bytes());
    }
    bytes.extend([0u8, 1, 2, 0]);
    json!({
        "asset": {"version": "2.0"},
        "scenes": [{"nodes": [0]}],
        "nodes": [{"mesh": 0, "name": "leaf"}],
        "meshes": [{"primitives": [{"attributes": {"POSITION": 0}, "indices": 1}]}],
        "buffers": [{"byteLength": bytes.len(), "uri": format!("data:application/octet-stream;base64,{}", base64(&bytes))}],
        "bufferViews": [
            {"buffer": 0, "byteOffset": 0, "byteLength": 36},
            {"buffer": 0, "byteOffset": 84, "byteLength": 3},
            {"buffer": 0, "byteOffset": 36, "byteLength": 48}
        ],
        "accessors": [
            {"bufferView": 0, "componentType": 5126, "count": 3, "type": "VEC3", "min": [0, 0, 0], "max": [1, 1, 0]},
            {"bufferView": 1, "componentType": 5121, "count": 3, "type": "SCALAR"},
            {"bufferView": 2, "componentType": 5126, "count": 3, "type": "SCALAR", "min": [0], "max": [2]},
            {"bufferView": 2, "byteOffset": 12, "componentType": 5126, "count": 3, "type": "VEC3"}
        ],
        "animations": [{
            "name": "slide",
            "channels": [{"sampler": 0, "target": {"node": 0, "path": "translation"}}],
            "samplers": [{"input": 2, "output": 3, "interpolation": "LINEAR"}]
        }]
    })
}

fn base64(bytes: &[u8]) -> String {
    const SIGNS: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new();
    for three in bytes.chunks(3) {
        let n = three.iter().fold(0u32, |n, b| n << 8 | u32::from(*b)) << (8 * (3 - three.len()));
        for i in 0..4 {
            out.push(if i <= three.len() {
                SIGNS[(n >> (18 - 6 * i) & 63) as usize] as char
            } else {
                '='
            });
        }
    }
    out
}

#[test]
fn text_files_with_data_inside_or_beside_them_load() {
    let mut json = triangle();
    let model = open(json.to_string().as_bytes()).unwrap();
    assert_eq!(model.triangles(), 1);
    // Without normals in the file, the flat side of the triangle faces +Z.
    assert_eq!(model.meshes[0].parts[0].normals, [[0.0, 0.0, 1.0]; 3]);

    let data = model_bytes(&json);
    json["buffers"][0]["uri"] = "my%20data.bin".into();
    let read = |name: &str| {
        if name == "my data.bin" {
            Ok(data.clone())
        } else {
            none(name)
        }
    };
    let text = json.to_string();
    assert_eq!(
        Model::new(text.as_bytes(), &read, &mut (2 << 30))
            .unwrap()
            .triangles(),
        1
    );
    let (message, _) = open(text.as_bytes()).err().unwrap();
    assert!(message.contains("my data.bin"), "{message}");
}

fn model_bytes(json: &Value) -> Vec<u8> {
    const SIGNS: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let uri = json["buffers"][0]["uri"].as_str().unwrap();
    let text = uri.split(',').nth(1).unwrap().trim_end_matches('=');
    let bits = text
        .bytes()
        .map(|b| SIGNS.iter().position(|s| *s == b).unwrap() as u32);
    let (mut out, mut hold, mut have) = (vec![], 0u32, 0);
    for six in bits {
        hold = hold << 6 | six;
        have += 6;
        if have >= 8 {
            have -= 8;
            out.push((hold >> have) as u8);
        }
    }
    out
}

#[test]
fn moves_follow_their_interpolation() {
    let x = |kind: &str, t: f64| {
        let mut json = triangle();
        json["animations"][0]["samplers"][0]["interpolation"] = kind.into();
        let model = open(json.to_string().as_bytes()).unwrap();
        model.placed(&model.pose(Some(0), t))[0].positions[0][0]
    };
    assert!((x("LINEAR", 0.5) - 5.0).abs() < 1e-6 && (x("LINEAR", 1.5) - 20.0).abs() < 1e-6);
    assert!(x("STEP", 0.9).abs() < 1e-6 && (x("STEP", 1.5) - 10.0).abs() < 1e-6);
}

/// What is wrong, how to break the triangle, and words that the message or the fix must have.
type Damage = (&'static str, fn(&mut Value), &'static str);

#[test]
fn broken_files_say_what_is_wrong() {
    let broken: &[Damage] = &[
        (
            "needs Draco",
            |j| j["extensionsRequired"] = json!(["KHR_draco_mesh_compression"]),
            "Draco",
        ),
        (
            "needs an unknown extension",
            |j| j["extensionsRequired"] = json!(["ACME_magic"]),
            "ACME_magic",
        ),
        (
            "web address",
            |j| j["buffers"][0]["uri"] = "https://example.com/a.bin".into(),
            "example.com",
        ),
        (
            "short data",
            |j| j["buffers"][0]["byteLength"] = 9999.into(),
            "incomplete",
        ),
        (
            "numbers outside the data",
            |j| j["accessors"][0]["count"] = 4000.into(),
            "incomplete",
        ),
        (
            "huge empty numbers",
            |j| {
                j["accessors"][0]["count"] = 4_000_000_000u64.into();
                j["accessors"][0]
                    .as_object_mut()
                    .unwrap()
                    .remove("bufferView");
                j["accessors"][0]["sparse"] = json!({"count": 1, "indices": {"bufferView": 1, "componentType": 5121}, "values": {"bufferView": 0}});
            },
            "2 GB",
        ),
        (
            "triangle without a corner",
            |j| j["accessors"][0]["count"] = 2.into(),
            "corner",
        ),
        (
            "node inside itself",
            |j| j["nodes"][0]["children"] = json!([0]),
            "itself",
        ),
        (
            "node with two parents",
            |j| {
                j["nodes"] = json!([{"children": [1, 2]}, {"mesh": 0}, {"children": [1]}]);
            },
            "two",
        ),
        (
            "mesh that does not exist",
            |j| j["nodes"][0]["mesh"] = 7.into(),
            "out of bounds",
        ),
        (
            "corners that do not exist",
            |j| j["meshes"][0]["primitives"][0]["attributes"]["POSITION"] = 99.into(),
            "does not exist",
        ),
        (
            "animation of nothing",
            |j| j["animations"][0]["channels"][0]["target"]["node"] = 99.into(),
            "does not exist",
        ),
        (
            "picture without a file",
            |j| j["images"] = json!([{"name": "gone"}]),
            "picture",
        ),
        ("nothing to see", |j| j["nodes"][0] = json!({}), "nothing"),
        (
            "times that go back",
            |j| j["accessors"][2]["byteOffset"] = 4.into(),
            "time",
        ),
    ];
    let mut wrong = vec![];
    for (what, damage, says) in broken {
        let mut json = triangle();
        damage(&mut json);
        match open(json.to_string().as_bytes()) {
            Ok(_) => wrong.push(format!("{what}: accepted")),
            Err((message, fix)) => {
                println!("{what}\n  the file {message}\n    fix: {fix}");
                if !format!("{message} {fix}").contains(says) {
                    wrong.push(format!("{what}: {message} / {fix}"));
                }
            }
        }
    }
    for (what, data) in [
        ("empty", &b""[..]),
        ("not a model", b"hello"),
        ("cut off", b"glTF\x02\0\0\0"),
    ] {
        if open(data).is_ok() {
            wrong.push(format!("{what}: accepted"));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
fn too_many_triangles_are_refused() {
    let mut json = triangle();
    json["accessors"][1] = json!({"componentType": 5125, "count": 30_000_003, "type": "SCALAR", "sparse": {"count": 1, "indices": {"bufferView": 1, "componentType": 5121}, "values": {"bufferView": 0}}});
    let (message, _) = open(json.to_string().as_bytes()).err().unwrap();
    assert!(message.contains("10 million"), "{message}");
}

/// Files may store only the numbers that differ from zero.
#[test]
fn sparse_numbers_are_filled_in() {
    let mut json = triangle();
    json["accessors"][0]
        .as_object_mut()
        .unwrap()
        .remove("bufferView");
    // The second corner gets the place of the first piece of the data after 12 bytes: 1,0,0.
    json["accessors"][0]["sparse"] = json!({
        "count": 1,
        "indices": {"bufferView": 1, "byteOffset": 1, "componentType": 5121},
        "values": {"bufferView": 0, "byteOffset": 12}
    });
    let model = open(json.to_string().as_bytes()).unwrap();
    assert_eq!(
        model.meshes[0].parts[0].positions,
        [[0.0; 3], [1.0, 0.0, 0.0], [0.0; 3]]
    );
}

#[test]
fn vertex_data_with_an_unknown_name_is_named_and_left_out() {
    let mut json = triangle();
    json["meshes"][0]["primitives"][0]["attributes"]["SPARKLE"] = 0.into();
    let model = open(json.to_string().as_bytes()).unwrap();
    assert_eq!(model.missing, ["vertex data with an unknown name"]);
    let mut json = triangle();
    json["animations"][0]["channels"][0]["target"]["path"] = "sparkle".into();
    let model = open(json.to_string().as_bytes()).unwrap();
    assert_eq!(model.missing, ["animation of an unknown property"]);
}

#[test]
fn varnish_and_cloth_are_read() {
    let load = |name: &str| {
        let file = format!(
            "{}/../../suites/assets/models/{name}.glb",
            env!("CARGO_MANIFEST_DIR")
        );
        let data = std::fs::read(file).unwrap();
        Model::new(&data, &|_| Err("no".into()), &mut (2 << 30)).unwrap()
    };
    let car = load("ToyCar").materials;
    assert!(car.iter().any(|m| m.coat == 1.0) && car.iter().any(|m| m.sheen[0] > 0.0));
    let chair = load("SheenChair").materials;
    assert!(
        chair
            .iter()
            .any(|m| m.sheen[0] > 0.0 && m.sheen_rough > 0.0 && m.coat == 0.0)
    );
}

#[test]
fn glass_is_read() {
    let read = |more: &str| {
        let mut json = triangle();
        json["extensionsRequired"] = serde_json::json!(["KHR_materials_transmission"]);
        json["materials"] =
            serde_json::from_str(&format!("[{{\"extensions\":{{{more}}}}}]")).unwrap();
        json["meshes"][0]["primitives"][0]["material"] = 0.into();
        let mut model = open(json.to_string().as_bytes()).unwrap();
        assert!(model.missing.is_empty(), "{:?}", model.missing);
        model.materials.swap_remove(0)
    };
    let m = read(
        r#""KHR_materials_transmission":{"transmissionFactor":0.5},"KHR_materials_ior":{"ior":1.3},
        "KHR_materials_volume":{"thicknessFactor":2,"attenuationDistance":0.5,"attenuationColor":[1,0.5,0]}"#,
    );
    assert_eq!((m.clear, m.bend, m.thick), (0.5, 1.3, 2.0));
    assert!(m.absorb[0] == 0.0 && (m.absorb[1] - 2.0 * 2f32.ln()).abs() < 1e-5);
    assert!(m.absorb[2] > 20.0 && m.absorb[2].is_finite());
    let m = read(r#""KHR_materials_volume":{"attenuationColor":[0,0,0],"attenuationDistance":-1}"#);
    assert_eq!((m.clear, m.bend, m.absorb), (0.0, 1.5, [0.0; 3]));
}
