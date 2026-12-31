//! `chitrak batch`: one output for every row of a table.
use std::path::{Path, PathBuf};
use std::process::Command;

const SCENE: &str = "size 64x64 fps 10 length 0.2s\nfont \"Inter.ttf\"\nlet name = \"Hi\"\nlet back = #000000\nlet photo = \"a.png\"\nbackground back\nimage photo size 8x8\ntext name size 20 fill #FFFFFF at 2,40\n";
const RED: [u8; 3] = [255, 0, 0];
const GREEN: [u8; 3] = [0, 255, 0];

fn picture(path: PathBuf, color: [u8; 3]) {
    let mut png = png::Encoder::new(std::fs::File::create(path).unwrap(), 8, 8);
    png.set_color(png::ColorType::Rgb);
    let data = color.repeat(64);
    png.write_header().unwrap().write_image_data(&data).unwrap();
}

/// A new folder with a scene, its files and a table.
fn project(name: &str, table: impl AsRef<[u8]>) -> PathBuf {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR"))
        .join("batch")
        .join(name);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("card.scene"), SCENE).unwrap();
    std::fs::write(dir.join("people.csv"), table).unwrap();
    let font = concat!(env!("CARGO_MANIFEST_DIR"), "/templates/shared/Inter.ttf");
    std::fs::copy(font, dir.join("Inter.ttf")).unwrap();
    picture(dir.join("a.png"), RED);
    picture(dir.join("b.png"), GREEN);
    dir
}

fn batch(dir: &Path, more: &[&str]) -> (Option<i32>, String) {
    let out = Command::new(env!("CARGO_BIN_EXE_chitrak"))
        .args(["batch", "card.scene", "--data", "people.csv"])
        .args(more)
        .current_dir(dir)
        .output()
        .unwrap();
    let text = |b: &[u8]| String::from_utf8_lossy(b).into_owned();
    (out.status.code(), text(&out.stdout) + &text(&out.stderr))
}

fn names(dir: PathBuf) -> Vec<String> {
    let files = std::fs::read_dir(dir).unwrap();
    let mut names: Vec<_> = files
        .map(|f| f.unwrap().file_name().into_string().unwrap())
        .collect();
    names.sort();
    names
}

/// The colour in the corner, where the photo is, and in the opposite corner.
fn corners(path: PathBuf) -> [[u8; 3]; 2] {
    let file = std::io::BufReader::new(std::fs::File::open(path).unwrap());
    let mut reader = png::Decoder::new(file).read_info().unwrap();
    let mut data = vec![0; reader.output_buffer_size().unwrap()];
    reader.next_frame(&mut data).unwrap();
    let at = |x: usize, y: usize| data[(y * 64 + x) * 3..][..3].try_into().unwrap();
    [at(3, 3), at(63, 63)]
}

#[test]
fn every_row_becomes_a_file_with_its_own_values() {
    // As Excel saves it: a mark at the start, quotes, and an empty cell.
    let table =
        "\u{feff}name,back,photo\r\n\"Rao, Asha\",#0000FF,b.png\r\n\"Li \"\"Bo\"\"\",,\r\n\r\n";
    let dir = project("values", table);
    let (code, said) = batch(&dir, &["-o", "cards/{row} {name}.png"]);
    assert_eq!(code, Some(0), "{said}");
    // Signs that a file name cannot hold are replaced.
    assert_eq!(
        names(dir.join("cards")),
        ["1 Rao, Asha.png", "2 Li -Bo-.png"]
    );
    let [photo, back] = corners(dir.join("cards/1 Rao, Asha.png"));
    assert_eq!((photo, back), (GREEN, [0, 0, 255]));
    // An empty cell keeps the value of the scene.
    let [photo, back] = corners(dir.join("cards/2 Li -Bo-.png"));
    assert_eq!((photo, back), (RED, [0, 0, 0]));
}

#[test]
fn without_a_name_videos_are_numbered_in_a_folder() {
    let rows: String = (0..10).map(|i| format!("N{i};#00000{i}\n")).collect();
    let dir = project("numbered", format!("name;back\n{rows}"));
    let (code, said) = batch(&dir, &["--json"]);
    assert_eq!(code, Some(0), "{said}");
    let made = names(dir.join("people"));
    assert_eq!(
        (made.len(), made[0].as_str(), made[9].as_str()),
        (10, "01.mp4", "10.mp4")
    );
    let json: serde_json::Value = serde_json::from_str(&said).unwrap();
    assert_eq!(json["ok"], true);
    assert_eq!(json["outputs"].as_array().unwrap().len(), 10);
    assert_eq!(json["outputs"][0]["frames"], 2);
}

#[test]
fn set_fills_what_the_table_leaves_open() {
    let dir = project("set", "name,back\nA,#00FF00\nB,\n");
    let set = ["-o", "card {name}.png", "--set", "back=#0000FF"];
    let (code, said) = batch(&dir, &set);
    assert_eq!(code, Some(0), "{said}");
    assert_eq!(corners(dir.join("card A.png"))[1], GREEN);
    assert_eq!(corners(dir.join("card B.png"))[1], [0, 0, 255]);
}

#[test]
fn one_mistake_stops_everything_before_it_starts() {
    let long = format!("name\n\"{}", "x".repeat(50));
    let cases: [(&str, &[u8], &str, &[&str]); 14] = [
        (
            "heading",
            b"name,bak\nA,#000000\n",
            "{row}.png",
            &["bak", "back"],
        ),
        (
            "value",
            b"name,back\nA,#000000\n\"B\nC\",\nD,blue\n",
            "{row}.png",
            &["line 5", "blue"],
        ),
        (
            "file",
            b"name,photo\nA,a.png\nB,c.png\n",
            "{row}.png",
            &["line 3", "c.png"],
        ),
        (
            "outside",
            b"name,photo\nA,../values/a.png\n",
            "{row}.png",
            &["line 2", "outside"],
        ),
        (
            "letters",
            "name\nA\nनमस्ते\n".as_bytes(),
            "{row}.png",
            &["line 3", "font"],
        ),
        (
            "cells",
            b"name,back\nA,#000000,x\n",
            "{row}.png",
            &["line 2", "3"],
        ),
        (
            "same",
            b"name\nAsha\nLi\nASHA\n",
            "{name}.png",
            &["line 4", "line 2"],
        ),
        ("column", b"name\nA\n", "{nam}.png", &["nam"]),
        ("fixed", b"name\nA\nB\n", "one.png", &["{row}"]),
        (
            "own",
            b"name,photo\nA,b.png\nb,a.png\n",
            "{name}.png",
            &["a.png", "overwritten"],
        ),
        ("latin", b"name\nJos\xE9\n", "{row}.png", &["UTF-8"]),
        ("empty", b"name\n", "{row}.png", &["no rows"]),
        ("quote", long.as_bytes(), "{row}.png", &["line 2", "quote"]),
        ("twice", b"name,name\nA,B\n", "{row}.png", &["twice"]),
    ];
    for (case, table, out, words) in cases {
        let dir = project(&format!("mistake-{case}"), table);
        let before = names(dir.clone());
        let (code, said) = batch(&dir, &["-o", out]);
        assert!(matches!(code, Some(2 | 3)), "{case}: {code:?} {said}");
        for word in words {
            assert!(said.contains(word), "{case}: {word} is not in {said}");
        }
        assert_eq!(names(dir), before, "{case}");
    }
}

#[test]
fn names_that_windows_keeps_for_itself_and_paths_are_made_safe() {
    let dir = project("safe", "name\nCON\n../../up\n...\n");
    let (code, said) = batch(&dir, &["-o", "made/{name}.png"]);
    assert_eq!(code, Some(0), "{said}");
    assert_eq!(
        names(dir.join("made")),
        ["..-..-up.png", "...-.png", "CON-.png"]
    );
}

#[test]
fn a_json_scene_cannot_take_values() {
    let dir = project("json", "name\nA\n");
    std::fs::write(dir.join("card.json"), "{}").unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_chitrak"))
        .args(["batch", "card.json", "--data", "people.csv"])
        .current_dir(&dir)
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(2));
    let said = String::from_utf8_lossy(&out.stderr).into_owned();
    assert!(said.contains("let"), "{said}");
}
