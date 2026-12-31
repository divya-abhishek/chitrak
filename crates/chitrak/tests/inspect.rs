//! `chitrak inspect`: what is in a scene, a model or a drawing.
use std::process::Command;

const HERE: &str = env!("CARGO_MANIFEST_DIR");

fn inspect(file: &str, more: &[&str]) -> (Option<i32>, String) {
    let out = Command::new(env!("CARGO_BIN_EXE_chitrak"))
        .args(["inspect", &format!("{HERE}/{file}")])
        .args(more)
        .output()
        .unwrap();
    let said = if out.status.success() {
        out.stdout
    } else {
        out.stderr
    };
    (out.status.code(), String::from_utf8(said).unwrap())
}

#[test]
fn a_model_lists_its_sizes_materials_and_clips() {
    let (code, said) = inspect("../../suites/assets/models/Fox.glb", &["--json"]);
    assert_eq!(code, Some(0), "{said}");
    let v: serde_json::Value = serde_json::from_str(&said).unwrap();
    let m = &v["models"][0];
    assert_eq!(m["name"], "Fox.glb");
    assert_eq!(m["triangles"], 576);
    assert_eq!(m["materials"][0], "fox_material");
    let clips: Vec<_> = m["clips"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| &c["name"])
        .collect();
    assert_eq!(clips, ["Survey", "Walk", "Run"]);
    let tall = m["metres"][1].as_f64().unwrap();
    assert!((70.0..90.0).contains(&tall), "{m}");
}

#[test]
fn a_scene_lists_its_values_and_files() {
    let (code, said) = inspect("templates/shared/logo.svg", &[]);
    assert_eq!(code, Some(0), "{said}");
    let dir = std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join("inspect");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    for f in ["Inter.ttf", "photo-1.jpg"] {
        std::fs::copy(format!("{HERE}/templates/shared/{f}"), dir.join(f)).unwrap();
    }
    let text = "size 640x360 fps 30000/1001 length 2s\nfont \"Inter.ttf\"\n// The words\nlet words = \"Hi\"\nimage \"photo-1.jpg\" size 9x9\ntext words size 60 fill #FFFFFF\n";
    let file = dir.join("a.scene");
    std::fs::write(&file, text).unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_chitrak"))
        .arg("inspect")
        .arg(&file)
        .output();
    let said = String::from_utf8(out.unwrap().stdout).unwrap();
    for part in [
        "640x360",
        "29.97",
        "60 frames",
        "words",
        "The words",
        "Inter",
        "100 to 900",
        "photo-1.jpg",
    ] {
        assert!(said.contains(part), "{part} is not in\n{said}");
    }
}

#[test]
fn a_missing_file_is_an_error() {
    assert_eq!(inspect("none.glb", &[]).0, Some(3));
}
