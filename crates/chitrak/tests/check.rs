use std::path::{Path, PathBuf};
use std::process::{Command, Output};

fn chitrak(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_chitrak"))
        .args(args)
        .output()
        .unwrap()
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

/// A new folder holding project/shot.scene, project/a.png and secret.png beside the project.
fn project(name: &str, body: &str) -> PathBuf {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
    std::fs::create_dir_all(dir.join("project")).unwrap();
    for f in ["project/a.png", "secret.png"] {
        let mut png = png::Encoder::new(std::fs::File::create(dir.join(f)).unwrap(), 1, 1);
        png.set_color(png::ColorType::Rgb);
        png.write_header()
            .unwrap()
            .write_image_data(&[9; 3])
            .unwrap();
    }
    let scene = dir.join("project/shot.scene");
    std::fs::write(&scene, format!("size 100x100 fps 30 length 1s\n{body}\n")).unwrap();
    scene
}

#[test]
fn a_good_scene_passes() {
    let scene = project("good", "image \"a.png\"");
    let out = chitrak(&["check", scene.to_str().unwrap()]);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
    assert!(text(&out.stdout).contains("no mistakes"));
}

#[test]
fn a_mistake_names_file_line_and_fix() {
    let scene = project("mistake", "box size 9x9 fil #FF5A00");
    let out = chitrak(&["check", scene.to_str().unwrap()]);
    assert_eq!(out.status.code(), Some(2));
    let said = text(&out.stderr);
    assert!(
        said.contains("shot.scene:2:") && said.contains("Did you mean fill?"),
        "{said}"
    );
}

#[test]
fn json_output_has_the_same_facts() {
    let scene = project("json", "box size 9x9 fil #FF5A00");
    let out = chitrak(&["check", scene.to_str().unwrap(), "--json"]);
    assert_eq!(out.status.code(), Some(2));
    let json: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(
        (&json["ok"], &json["errors"][0]["line"]),
        (&false.into(), &2.into())
    );
}

#[test]
fn missing_files_give_code_3_and_the_line() {
    let scene = project("missing", "image \"nope.png\"");
    let out = chitrak(&["check", scene.to_str().unwrap()]);
    assert_eq!(out.status.code(), Some(3));
    assert!(text(&out.stderr).contains("shot.scene:2:") && text(&out.stderr).contains("nope.png"));
    assert_eq!(chitrak(&["check", "no-such.scene"]).status.code(), Some(3));
}

#[test]
fn files_outside_the_folder_need_permission() {
    let scene = project("outside", "image \"../secret.png\"");
    let (path, dir) = (
        scene.to_str().unwrap(),
        scene.parent().unwrap().parent().unwrap().to_str().unwrap(),
    );
    let out = chitrak(&["check", path]);
    assert_eq!(out.status.code(), Some(2), "{}", text(&out.stderr));
    assert!(text(&out.stderr).contains("--allow-dir"));
    assert_eq!(
        chitrak(&["check", path, "--allow-dir", dir]).status.code(),
        Some(0)
    );
    let absolute = scene
        .parent()
        .unwrap()
        .join("a.png")
        .display()
        .to_string()
        .replace('\\', "/");
    let scene = project("absolute", &format!("image \"{absolute}\""));
    assert_eq!(
        chitrak(&["check", scene.to_str().unwrap()]).status.code(),
        Some(2)
    );
}

#[cfg(windows)]
#[test]
fn a_linked_folder_does_not_get_around_the_rule() {
    let scene = project("linked", "image \"link/secret.png\"");
    let folder = scene.parent().unwrap();
    let link = folder.join("link");
    if !link.exists() {
        let made = Command::new("cmd")
            .args(["/C", "mklink", "/J"])
            .arg(&link)
            .arg(folder.parent().unwrap())
            .output()
            .unwrap();
        assert!(made.status.success(), "{}", text(&made.stderr));
    }
    let out = chitrak(&["check", scene.to_str().unwrap()]);
    assert_eq!(out.status.code(), Some(2));
    assert!(
        text(&out.stderr).contains("outside the scene's folder"),
        "{}",
        text(&out.stderr)
    );
}

#[test]
fn bad_path_data_names_the_line() {
    let scene = project("path", "path \"M0 0 L oops\" fill #FF5A00");
    let out = chitrak(&["check", scene.to_str().unwrap()]);
    assert_eq!(out.status.code(), Some(2));
    assert!(
        text(&out.stderr).contains("shot.scene:2:"),
        "{}",
        text(&out.stderr)
    );
}

#[test]
fn values_can_be_set_from_the_command_line() {
    let scene = project("set", "let who = \"a.png\"\nimage who");
    let path = scene.to_str().unwrap();
    assert_eq!(chitrak(&["check", path]).status.code(), Some(0));
    assert_eq!(
        chitrak(&["check", path, "--set", "who=b.png"])
            .status
            .code(),
        Some(3)
    );
}

#[test]
fn the_twelve_clips_pass() {
    let suites = concat!(env!("CARGO_MANIFEST_DIR"), "/../../suites");
    for file in std::fs::read_dir(format!("{suites}/2d/scenes")).unwrap() {
        let path = file.unwrap().path();
        let out = chitrak(&["check", path.to_str().unwrap(), "--allow-dir", suites]);
        assert_eq!(out.status.code(), Some(0), "{path:?} {}", text(&out.stderr));
    }
}

#[test]
fn reference_prints_the_language() {
    let out = chitrak(&["reference"]);
    assert!(out.status.success() && text(&out.stdout).contains("in-out"));
}

#[test]
fn a_world_names_its_missing_files_and_what_cannot_be_drawn_yet() {
    let body = "world\n  model \"gone.glb\"\n  sky \"gone.hdr\"\n";
    let scene = project("world", body);
    let out = chitrak(&["check", scene.to_str().unwrap()]);
    let said = text(&out.stdout) + &text(&out.stderr);
    assert_eq!(out.status.code(), Some(3), "{said}");
    assert!(
        said.contains("gone.glb") && said.contains("gone.hdr"),
        "{said}"
    );
}

#[test]
fn wrong_arguments_are_json_too() {
    let out = chitrak(&["check", "a.scene", "--json", "--bogus"]);
    assert_eq!(out.status.code(), Some(2));
    let said: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(said["ok"], false);
    assert!(
        said["errors"][0]["message"]
            .as_str()
            .unwrap()
            .contains("--bogus")
    );
}

#[test]
fn a_word_in_a_let_line_is_explained() {
    let scene = project(
        "let-word",
        "let bg = transparent\nbox size 9x9 fill #FFFFFF",
    );
    let out = chitrak(&["check", scene.to_str().unwrap()]);
    let said = text(&out.stderr);
    assert!(
        said.contains("transparent") && said.contains("Write the word"),
        "{said}"
    );
}
