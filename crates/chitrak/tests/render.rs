//! `chitrak render`: pictures and video on disk. Reads video back with ffmpeg and ffprobe (tests only).
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

const SUITES: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../suites");

fn chitrak(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_chitrak"))
        .args(args)
        .output()
        .unwrap()
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

/// A new, empty folder with shot.scene in it.
fn project(name: &str, scene: &str) -> PathBuf {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR"))
        .join("render")
        .join(name);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("shot.scene"), scene).unwrap();
    dir
}

/// Renders shot.scene to `out`; gives the exit code and everything that was printed.
fn render(dir: &Path, out: &str, more: &[&str]) -> (Option<i32>, String) {
    let (scene, out) = (dir.join("shot.scene"), dir.join(out));
    let mut args = vec![
        "render",
        scene.to_str().unwrap(),
        "-o",
        out.to_str().unwrap(),
    ];
    args.extend(more);
    let o = chitrak(&args);
    (o.status.code(), text(&o.stdout) + &text(&o.stderr))
}

fn ok(dir: &Path, out: &str, more: &[&str]) -> String {
    let (code, said) = render(dir, out, more);
    assert_eq!(code, Some(0), "{said}");
    said
}

struct Picture {
    size: [u32; 2],
    color: png::ColorType,
    data: Vec<u8>,
}

fn open(path: PathBuf) -> Picture {
    let file = std::fs::File::open(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    let mut reader = png::Decoder::new(std::io::BufReader::new(file))
        .read_info()
        .unwrap();
    assert!(
        reader.info().srgb.is_some(),
        "the PNG does not say it is sRGB"
    );
    let mut data = vec![0; reader.output_buffer_size().unwrap()];
    let info = reader.next_frame(&mut data).unwrap();
    Picture {
        size: [info.width, info.height],
        color: info.color_type,
        data,
    }
}

fn names(dir: &Path) -> Vec<String> {
    let mut names: Vec<_> = std::fs::read_dir(dir)
        .unwrap()
        .map(|f| f.unwrap().file_name().into_string().unwrap())
        .collect();
    names.sort();
    names
}

fn run(tool: &str, args: &[&str]) -> Vec<u8> {
    let o = Command::new(tool)
        .args(args)
        .output()
        .unwrap_or_else(|e| panic!("{tool}: {e}"));
    assert!(o.status.success(), "{tool}: {}", text(&o.stderr));
    o.stdout
}

/// A square that is orange until 1 s and blue after it.
const TWO: &str = "size 200x100 fps 10 length 2s\nbackground #101418\nbox size 100x100 fill #FF5A00 end 1s\nbox size 100x100 fill #1F5BB5 start 1s\n";

#[test]
fn one_frame_becomes_a_png() {
    let dir = project("still", TWO);
    ok(&dir, "a.png", &["--frame", "9"]);
    ok(&dir, "b.png", &["--frame", "10"]);
    ok(&dir, "first.png", &[]);
    let [a, b, first] = ["a.png", "b.png", "first.png"].map(|f| open(dir.join(f)));
    assert_eq!((a.size, a.color), ([200, 100], png::ColorType::Rgb));
    assert_eq!(
        (&a.data[..3], &b.data[..3], &a.data[599 - 2..600]),
        (
            &[0xFF, 0x5A, 0][..],
            &[0x1F, 0x5B, 0xB5][..],
            &[16, 20, 24][..]
        )
    );
    assert!(
        first.data == a.data,
        "without --frame it is the first frame"
    );
}

#[test]
fn a_folder_gets_numbered_pictures_with_transparency() {
    let dir = project(
        "sequence",
        "size 40x20 fps 10 length 1s\nbackground transparent\nbox size 20x20 fill #FF5A0080\n",
    );
    ok(&dir, "all", &[]);
    assert_eq!(
        names(&dir.join("all")),
        (0..10)
            .map(|n| format!("frame-{n:05}.png"))
            .collect::<Vec<_>>()
    );
    let p = open(dir.join("all/frame-00009.png"));
    assert_eq!(
        (p.color, &p.data[..4], &p.data[39 * 4..][..4]),
        (
            png::ColorType::Rgba,
            &[0xFF, 0x5A, 0, 0x80][..],
            &[0; 4][..]
        )
    );
    ok(&dir, "part", &["--frames", "3-5"]);
    assert_eq!(
        names(&dir.join("part")),
        ["frame-00003.png", "frame-00004.png", "frame-00005.png"]
    );
    // Old frames past the end would silently become part of the new film.
    let (code, said) = render(&dir, "all", &["--frames", "0-4"]);
    assert!(
        code == Some(2) && said.contains("frame-00005.png"),
        "{said}"
    );
    ok(&dir, "all", &[]);
}

#[test]
fn an_mp4_has_every_frame_the_exact_rate_and_the_right_colours() {
    let scene = TWO
        .replace("fps 10", "fps 30000/1001")
        .replace("200x100", "640x360")
        .replace("100x100", "320x360");
    let dir = project("video", &scene);
    let said = ok(&dir, "a.mp4", &[]);
    assert!(!said.contains("transparent"), "{said}");
    let file = dir.join("a.mp4").to_str().unwrap().to_string();
    let probe = text(&run(
        "ffprobe",
        &[
            "-v",
            "error",
            "-count_frames",
            "-show_entries",
            "stream=width,height,r_frame_rate,nb_read_frames,color_space,color_range",
            "-of",
            "csv=p=0",
            &file,
        ],
    ));
    // 2 s at 29.97: frame 59 starts at 1.969 s, frame 60 at 2.002 s.
    assert_eq!(probe.trim(), "640,360,tv,bt709,30000/1001,60");
    let raw = run(
        "ffmpeg",
        &[
            "-v",
            "error",
            "-i",
            &file,
            "-vf",
            "scale=in_color_matrix=bt709:in_range=tv:out_range=pc:flags=accurate_rnd+full_chroma_int",
            "-f",
            "rawvideo",
            "-pix_fmt",
            "rgb24",
            "-",
        ],
    );
    assert_eq!(raw.len(), 640 * 360 * 3 * 60);
    // Frame 29 starts at 0.968 s, frame 30 at 1.001 s: the colour changes exactly there.
    for (n, want) in [
        (0, [0xFF, 0x5A, 0]),
        (29, [0xFF, 0x5A, 0]),
        (30, [0x1F, 0x5B, 0xB5]),
        (59, [0x1F, 0x5B, 0xB5]),
    ] {
        let p = &raw[(n * 360 * 640 + 180 * 640 + 160) * 3..][..3];
        assert!(
            p.iter().zip(want).all(|(a, b)| a.abs_diff(b) <= 3),
            "frame {n}: {p:?} instead of {want:?}"
        );
    }
    assert_eq!(
        names(&dir),
        ["a.mp4", "shot.scene"],
        "no other files are left behind"
    );
}

#[test]
fn a_transparent_scene_in_an_mp4_is_put_on_black_and_says_so() {
    let dir = project(
        "black",
        "size 64x64 fps 10 length 0.5s\nbackground transparent\nbox size 32x64 fill #FFFFFF80\n",
    );
    let said = ok(&dir, "a.mp4", &[]);
    assert!(
        said.contains("transparent") && said.contains("PNG"),
        "{said}"
    );
}

#[test]
fn size_scales_the_whole_picture() {
    let dir = project(
        "size",
        "size 400x200 fps 10 length 1s\nbox size 50%x100 fill #FF5A00 at 100,50\nbox size 20x20 fill #FFFFFF blur 4 at 10,10\n",
    );
    ok(&dir, "half.png", &["--size", "200x100"]);
    ok(&dir, "twice.png", &["--size", "800x400"]);
    let (half, twice) = (open(dir.join("half.png")), open(dir.join("twice.png")));
    let at =
        |p: &Picture, x: usize, y: usize| p.data[(y * p.size[0] as usize + x) * 3..][..3].to_vec();
    assert_eq!((half.size, twice.size), ([200, 100], [800, 400]));
    assert_eq!(
        [at(&half, 50, 25), at(&half, 149, 74)],
        [[0xFF, 0x5A, 0]; 2]
    );
    assert_eq!([at(&half, 49, 25), at(&half, 150, 74)], [[0; 3]; 2]);
    assert_eq!(
        [
            at(&twice, 200, 100),
            at(&twice, 599, 299),
            at(&twice, 199, 100)
        ],
        [vec![0xFF, 0x5A, 0], vec![0xFF, 0x5A, 0], vec![0; 3]]
    );
    assert!(
        at(&half, 9, 9)[0].abs_diff(at(&twice, 38, 38)[0]) < 12,
        "the blur scales too"
    );
    let (code, said) = render(&dir, "bad.png", &["--size", "200x200"]);
    assert!(code == Some(2) && said.contains("200x100"), "{said}");
}

/// G7: 10 repeat renders are byte-identical.
#[test]
fn ten_renders_give_the_same_bytes() {
    let scene = format!("{SUITES}/2d/scenes/09-shadows-blur.scene");
    let dir = project("same", "");
    let files: Vec<_> = (0..10)
        .map(|n| {
            let out = dir.join(format!("{n}.png"));
            let o = chitrak(&[
                "render",
                &scene,
                "--allow-dir",
                SUITES,
                "--frame",
                "40",
                "-o",
                out.to_str().unwrap(),
            ]);
            assert!(o.status.success(), "{}", text(&o.stderr));
            std::fs::read(out).unwrap()
        })
        .collect();
    assert!(files[0].len() > 100_000 && files.iter().all(|f| *f == files[0]));
    // Many threads give the same frame as one.
    let o = chitrak(&[
        "render",
        &scene,
        "--allow-dir",
        SUITES,
        "--frames",
        "30-50",
        "-o",
        dir.join("all").to_str().unwrap(),
    ]);
    assert!(o.status.success(), "{}", text(&o.stderr));
    assert!(std::fs::read(dir.join("all/frame-00040.png")).unwrap() == files[0]);
}

#[test]
fn mistakes_stop_before_anything_is_written() {
    let font = format!("size 101x100 fps 10 length 1s\nfont \"{}\"\n", "Inter.ttf");
    let dir = project("mistakes", &font);
    std::fs::copy(
        format!("{SUITES}/assets/fonts/Inter.ttf"),
        dir.join("Inter.ttf"),
    )
    .unwrap();
    let mut photo = png::Encoder::new(std::fs::File::create(dir.join("photo.png")).unwrap(), 1, 1);
    photo.set_color(png::ColorType::Rgb);
    photo
        .write_header()
        .unwrap()
        .write_image_data(&[9; 3])
        .unwrap();
    let original = std::fs::read(dir.join("photo.png")).unwrap();
    for (body, out, more, code, words) in [
        ("", "a.mp4", &[][..], 2, "even"),
        ("", "a.gif", &[], 2, ".mp4"),
        ("", "a.png", &["--frame", "10"], 2, "0 to 9"),
        ("", "a.png", &["--frames", "2-4"], 2, "folder"),
        ("", "all", &["--frames", "4-2"], 2, "4-2"),
        ("", "none/a.png", &[], 2, "none"),
        ("text \"ক\" size 20 fill #FFFFFF", "a.png", &[], 2, "ক"),
        ("image \"gone.png\"", "a.png", &[], 3, "gone.png"),
        ("image \"photo.png\"", "photo.png", &[], 2, "photo.png"),
    ] {
        std::fs::write(dir.join("shot.scene"), format!("{font}{body}\n")).unwrap();
        let (got, said) = render(&dir, out, more);
        assert!(
            got == Some(code) && said.contains(words) && said.contains("fix:"),
            "{body} {out} {more:?}: {got:?} {said}"
        );
    }
    assert_eq!(names(&dir), ["Inter.ttf", "photo.png", "shot.scene"]);
    assert!(std::fs::read(dir.join("photo.png")).unwrap() == original);
}

#[test]
fn json_says_what_was_made() {
    let dir = project("json", TWO);
    let said = ok(&dir, "a.mp4", &["--json"]);
    let json: serde_json::Value =
        serde_json::from_str(&said).unwrap_or_else(|e| panic!("{e}: {said}"));
    assert_eq!(
        (&json["ok"], &json["frames"], &json["size"]),
        (&true.into(), &20.into(), &serde_json::json!([200, 100]))
    );
    let (code, said) = render(&dir, "a.gif", &["--json"]);
    let json: serde_json::Value =
        serde_json::from_str(&said).unwrap_or_else(|e| panic!("{e}: {said}"));
    assert_eq!((code, &json["ok"]), (Some(2), &false.into()));
}

#[test]
fn an_svg_file_renders_without_a_scene() {
    let dir = project("svg", "");
    let svg = |name: &str, body: &str| {
        let text = format!(
            "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"40\" height=\"20.4\">{body}</svg>"
        );
        std::fs::write(dir.join(name), text).unwrap();
    };
    let run = |file: &str, out: &str, more: &[&str]| {
        let (file, out) = (dir.join(file), dir.join(out));
        let mut args = vec![
            "render",
            file.to_str().unwrap(),
            "-o",
            out.to_str().unwrap(),
        ];
        args.extend(more);
        let done = chitrak(&args);
        (done.status.code(), text(&done.stdout) + &text(&done.stderr))
    };
    // A quote or a space in the name must not matter.
    svg(
        "my 'logo'.svg",
        "<rect width=\"20\" height=\"30\" fill=\"#FF5A00\"/>",
    );
    for (out, more, size) in [
        ("a.png", &[][..], [40, 20]),
        ("b.png", &["--size", "400x200"][..], [400, 200]),
    ] {
        let (code, said) = run("my 'logo'.svg", out, more);
        assert_eq!(code, Some(0), "{said}");
        let p = open(dir.join(out));
        assert_eq!(p.size, size);
        let at = |x: u32, y: u32| &p.data[((y * size[0] + x) * 4) as usize..][..4];
        assert_eq!(at(size[0] / 4, size[1] / 2), [255, 90, 0, 255]);
        assert_eq!(at(size[0] * 3 / 4, size[1] / 2)[3], 0);
    }
    let (code, said) = run("my 'logo'.svg", "a.mp4", &[]);
    assert!(
        code == Some(2) && said.contains("does not move") && said.contains("image \""),
        "{said}"
    );
    assert!(!dir.join("a.mp4").exists());
    svg("words.svg", "<text>hello</text>");
    let (code, said) = run("words.svg", "c.png", &[]);
    assert!(
        code == Some(2) && said.contains("text") && said.contains("fix:"),
        "{said}"
    );
    std::fs::write(dir.join("model.glb"), b"glTF\x02\0\0\0").unwrap();
    let (code, said) = run("model.glb", "d.png", &[]);
    assert!(
        code == Some(2) && said.contains("model.glb") && said.contains("fix:"),
        "{said}"
    );
}

const WORLD: &str = "size 320x180 fps 30 length 1s\nbackground #3A6EA5\nbox size 60x180 at 0,0 fill #FFFFFF\nworld\n  end 0.5s\n  camera at 0,0,4 look 0,0,0 ortho 2 tone none\n  sky studio\n  box size 1.6x1x1 at -0.8,0,0 fill #FF0000\nbox size 40x40 at 100,70 fill #00FF00";

#[test]
fn flat_objects_lie_behind_and_in_front_of_the_world() {
    let dir = project("world", WORLD);
    let said = ok(&dir, "a.png", &["--quality", "draft"]);
    println!("{said}");
    let p = open(dir.join("a.png"));
    let at = |x: usize, y: usize| [0, 1, 2].map(|k| p.data[(y * 320 + x) * 3 + k]);
    // Exact background, a 2D box behind the world, and one in front of it.
    assert_eq!(at(300, 90), [0x3A, 0x6E, 0xA5]);
    assert_eq!(at(10, 10), [255; 3]);
    assert_eq!(at(120, 90), [0, 255, 0]);
    let red = at(50, 90);
    assert!(
        red[0] > 120 && red[1] < 90 && red[0] > red[1] + 60,
        "{red:?}"
    );

    // After its end, the world is gone. The same command gives the same file.
    ok(&dir, "end.png", &["--frame", "15", "--quality", "draft"]);
    let p = open(dir.join("end.png"));
    assert_eq!(p.data[(90 * 320 + 50) * 3..][..3], [255; 3]);
    ok(&dir, "b.png", &["--quality", "draft"]);
    let read = |n| std::fs::read(dir.join(n)).unwrap();
    assert!(read("a.png") == read("b.png"));
}

#[test]
fn the_world_moves_in_videos_and_is_see_through_in_folders() {
    let scene = "size 160x90 fps 10 length 0.4s\nbackground transparent\nworld\n  camera at 0,0,4 look 0,0,0 ortho 2\n  sky studio\n  sphere size 0.6 fill #FFFFFF\n    x: 0s -1, 0.4s 1 ease linear";
    let dir = project("world-moves", scene);
    ok(&dir, "frames", &["--quality", "draft"]);
    let middles: Vec<f64> = (0..4)
        .map(|n| {
            let p = open(dir.join(format!("frames/frame-{n:05}.png")));
            assert_eq!(p.color, png::ColorType::Rgba);
            let (mut sum, mut all) = (0.0, 0.0);
            for (i, c) in p.data.chunks(4).enumerate() {
                sum += (i % 160) as f64 * f64::from(c[3]);
                all += f64::from(c[3]);
            }
            sum / all
        })
        .collect();
    println!("{middles:?}");
    // 45 pixels are a metre, and a frame moves the ball half a metre.
    assert!(
        middles.windows(2).all(|w| (w[1] - w[0] - 22.5).abs() < 1.5),
        "{middles:?}"
    );
    ok(&dir, "film.mp4", &["--quality", "draft"]);
}

#[test]
fn wrong_devices_are_explained() {
    let dir = project("world-wrong", WORLD);
    let (code, said) = render(&dir, "a.png", &["--device", "no such card"]);
    assert_eq!(code, Some(4), "{said}");
    assert!(said.contains("no device is called no such card"), "{said}");
}

#[test]
fn a_model_file_becomes_a_turntable_without_a_scene() {
    let dir = project("turntable", "");
    // A quote or a space in the name must not matter.
    let name = "my 'car'.glb";
    std::fs::copy(format!("{SUITES}/assets/models/ToyCar.glb"), dir.join(name)).unwrap();
    let run = |file: &str, out: &str, more: &[&str]| {
        let (file, out) = (dir.join(file), dir.join(out));
        let (file, out) = (file.to_str().unwrap(), out.to_str().unwrap());
        let mut args = vec!["render", file, "-o", out, "--quality", "draft"];
        args.extend(more);
        let done = chitrak(&args);
        (done.status.code(), text(&done.stdout) + &text(&done.stderr))
    };
    let small = ["--size", "320x180"];
    let (code, said) = run(name, "spin.mp4", &small);
    assert_eq!(code, Some(0), "{said}");
    assert!(said.contains("240 frames, 320x180"), "{said}");
    assert!(dir.join("spin.mp4").metadata().unwrap().len() > 10_000);

    let still = |n: &str| {
        let out = format!("{n}.png");
        let (code, said) = run(name, &out, &[&small[..], &["--frame", n]].concat());
        assert_eq!(code, Some(0), "{said}");
        open(dir.join(out))
    };
    let (first, half, last) = (still("0"), still("120"), still("239"));
    let differ = |a: &Picture, b: &Picture| {
        let far = |(a, b): (&u8, &u8)| f64::from(a.abs_diff(*b));
        a.data.iter().zip(&b.data).map(far).sum::<f64>() / a.data.len() as f64
    };
    let (turn, close) = (differ(&first, &half), differ(&first, &last));
    println!("half a turn {turn:.2}, last frame to first {close:.2}");
    // It turns, and starts again without a jump.
    assert!(turn > 0.5 && close < turn / 2.0, "{turn} {close}");
    // The car stands in the middle, upright, with room above and below.
    let at = |x: usize, y: usize| &first.data[(y * 320 + x) * 3..][..3];
    let wall = at(4, 4);
    let far = |a: &[u8]| {
        a.iter()
            .zip(wall)
            .map(|(a, b)| a.abs_diff(*b))
            .max()
            .unwrap()
    };
    assert!(far(at(160, 90)) > 25, "nothing in the middle");
    assert!((0..320).all(|x| far(at(x, 2)) < 12), "no room above");

    // Without a scene the picture may have any shape.
    let (code, said) = run(name, "tall.png", &["--size", "90x160"]);
    assert_eq!(code, Some(0), "{said}");
    let tall = open(dir.join("tall.png"));
    assert_eq!(tall.size, [90, 160]);
    let edge = &tall.data[(80 * 90 + 1) * 3..][..3];
    let wall = &tall.data[(4 * 90 + 4) * 3..][..3];
    assert!(edge.iter().zip(wall).all(|(a, b)| a.abs_diff(*b) < 30));

    let (code, said) = run(name, "a.png", &["--set", "x=1"]);
    assert!(code == Some(2) && said.contains("no scene"), "{said}");
}

const SMALL: &str = "size 64x64 fps 10 length 1s\nbackground #102030\n";

fn red(path: &Path) {
    let mut png = png::Encoder::new(std::fs::File::create(path).unwrap(), 64, 64);
    png.set_color(png::ColorType::Rgb);
    let red = [255, 0, 0].repeat(64 * 64);
    png.write_header().unwrap().write_image_data(&red).unwrap();
}

#[test]
fn a_folder_never_replaces_a_picture_of_the_scene() {
    let dir = project(
        "own-frames",
        &format!("{SMALL}image \"fr/Frame-00003.png\""),
    );
    std::fs::create_dir(dir.join("fr")).unwrap();
    let own = dir.join("fr/Frame-00003.png");
    red(&own);
    let before = std::fs::read(&own).unwrap();
    let (code, said) = render(&dir, "fr", &[]);
    assert_eq!(code, Some(2), "{said}");
    assert!(said.contains("overwritten"), "{said}");
    assert_eq!(std::fs::read(&own).unwrap(), before);
    assert_eq!(names(&dir.join("fr")), ["Frame-00003.png"]);
    // Frames that leave it alone are fine, but then it would become part of the film.
    let (code, said) = render(&dir, "fr", &["--frames", "0-2"]);
    assert_eq!(code, Some(2), "{said}");
    assert_eq!(std::fs::read(&own).unwrap(), before);
}

#[test]
fn files_beside_the_output_are_left_alone() {
    let dir = project("part", &format!("{SMALL}image \"o.png.part\""));
    red(&dir.join("o.png.part"));
    let before = std::fs::read(dir.join("o.png.part")).unwrap();
    ok(&dir, "o.png", &[]);
    ok(&dir, "o.mp4", &[]);
    assert_eq!(std::fs::read(dir.join("o.png.part")).unwrap(), before);
    assert_eq!(names(&dir), ["o.mp4", "o.png", "o.png.part", "shot.scene"]);
}

#[test]
fn two_renders_to_one_file_leave_one_whole_video() {
    let body = "\nbox size 50x50 fill #FF0000\n  x: 0s 0, 2s 500\n";
    let a = project("race", &format!("size 640x360 fps 30 length 2s{body}"));
    let b = "size 640x360 fps 30 length 1s\nbackground #403020\n";
    std::fs::write(a.join("b.scene"), b).unwrap();
    let start = |scene: &str, out: &str| {
        Command::new(env!("CARGO_BIN_EXE_chitrak"))
            .args(["render", scene, "-o", out])
            .current_dir(&a)
            .spawn()
            .unwrap()
    };
    let mut alone = vec![];
    for (scene, out) in [("shot.scene", "a.mp4"), ("b.scene", "b.mp4")] {
        assert!(start(scene, out).wait().unwrap().success());
        alone.push(std::fs::read(a.join(out)).unwrap());
    }
    for _ in 0..6 {
        let mut both = [start("shot.scene", "v.mp4"), start("b.scene", "v.mp4")];
        for p in &mut both {
            assert!(p.wait().unwrap().success());
        }
        let made = std::fs::read(a.join("v.mp4")).unwrap();
        assert!(alone.contains(&made), "neither video");
    }
    assert_eq!(
        names(&a),
        ["a.mp4", "b.mp4", "b.scene", "shot.scene", "v.mp4"]
    );
}

#[test]
fn the_suggested_size_can_become_a_video() {
    let dir = project("suggest", "size 1920x1080 fps 10 length 1s");
    let (_, said) = render(&dir, "o.mp4", &["--size", "1000x1000"]);
    let size = said.split("--size ").nth(1).unwrap();
    let size = size.split(',').next().unwrap();
    ok(&dir, "o.mp4", &["--size", size]);
}

#[test]
fn what_the_video_encoder_refuses_gets_a_useful_fix() {
    for (name, scene, fix) in [
        ("fast", "size 64x64 fps 240 length 0.1s", "fps"),
        ("tiny", "size 32x32 fps 30 length 0.1s", "64x64"),
    ] {
        let (code, said) = render(&project(name, scene), "o.mp4", &[]);
        assert_eq!(code, Some(6), "{said}");
        assert!(said.split("fix:").nth(1).unwrap().contains(fix), "{said}");
    }
}
