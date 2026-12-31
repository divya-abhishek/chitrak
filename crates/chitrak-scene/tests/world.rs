//! 3D: the 14 approved scenes, every form in docs/language-3d.md, and broken worlds.
use chitrak_scene::{Kind, Object, Prop, Scene, Value};

const HEAD: &str = "size 1920x1080 fps 30 length 5s\nfont \"Inter.ttf\"\n";

fn read(body: &str) -> Scene {
    Scene::parse(&format!("{HEAD}{body}"), &[]).unwrap_or_else(|e| panic!("{body}\n{e:?}"))
}

fn same_after_json(scene: &Scene, name: &str) {
    let json = scene.to_json();
    let again = Scene::from_json(&json).unwrap_or_else(|e| panic!("{name}: {e:?}\n{json}"));
    assert_eq!(json, again.to_json(), "{name}");
}

#[test]
fn the_approved_3d_and_parity_scenes_load_and_survive_json() {
    let (mut solid, mut flat) = (0, 0);
    for dir in ["3d", "parity"] {
        let dir = format!("{}/../../suites/{dir}/scenes", env!("CARGO_MANIFEST_DIR"));
        for file in std::fs::read_dir(dir).unwrap() {
            let path = file.unwrap().path();
            let text = std::fs::read_to_string(&path).unwrap();
            let scene = Scene::parse(&text, &[]).unwrap_or_else(|e| panic!("{path:?}: {e:?}"));
            // Only the first 6 parity scenes have no world.
            let name = path.file_stem().unwrap().to_str().unwrap();
            let world = scene.objects.iter().any(|o| o.kind == Kind::World);
            assert_eq!(world, !(name.starts_with('p') && name < "p07"), "{name}");
            same_after_json(&scene, &path.display().to_string());
            *if world { &mut solid } else { &mut flat } += 1;
        }
    }
    assert_eq!((solid, flat), (14, 6));
}

#[test]
fn the_example_in_the_reference_loads() {
    let page = include_str!("../../../docs/language-3d.md");
    let example = page.split("```").nth(1).unwrap();
    same_after_json(&Scene::parse(example, &[]).unwrap(), "example");
}

/// The owner's rule: each page within 1,500 tokens. English takes about 4
/// bytes a token; 3 leaves room for the signs and numbers.
#[test]
fn each_page_of_the_reference_is_short() {
    for page in [
        include_str!("../../../docs/language.md"),
        include_str!("../../../docs/language-3d.md"),
    ] {
        assert!(page.len() <= 4500, "{} bytes", page.len());
    }
}

const EVERYTHING: &str = r##"
let brand = #FF5A00
let near = 2.5
box size 9x9 fill #FFFFFF
stage = world opacity 0.9 start 1s end 4s
  opacity: 0s 0, 1s 1
  camera at 0,1,near look bottle focus ball lens 35 fstop 2.8 shutter 0.25 exposure 1.2 tone neutral
    look: 0s bottle, 1s 0,1,0
    focus: 0s ball, 1s 3, 2s 0,0,0 ease linear
    lens: 0s 35, 1s 70
  sky "light.hdr" power 0.7 turn 90deg show yes
  light sun azimuth -90 elevation 40deg power 3 size 0.5 fill brand
  light area at 1,2,3 look bottle size 2x1 power 100
    x: 0s 1, 1s 2
  light point at 0,2,0 size 0.1 power 60
  light spot at 0,2,0 look 0,0,0 cone 40deg soft 0.3 size 0.1 power 60 start 1s
    power: 0s 0, 1s 60
  ground size 20x30 fill #808080 rough 0.9
  bottle = model "a bottle.glb" fit 1 anchor bottom at 0,0,0 turn 20 clip "Run"
    turn: 0s 0deg, 5s 360deg ease linear
  model "chair.gltf" scale 2 clip none x 1 y 2 z 3 tilt 10 roll 20
  group at 1,0,0 turn 45 scale 2
    ball = sphere size 0.5 fill brand rough 0.1 metal 1 at 0,-0.5,1
    box size 1x0.5x1 fill brand anchor bottom
      size: 0s 1, 1s 1x2x1
      fill: 0s #FF5A00, 1s #1FB5A8
  text "Fresh" size 0.4 depth 0.1 fill #FF5A00 weight 700 at 1.2,0.2,0
  text "Flat" size 0.4 fill linear 90deg #F4EFE6, #F2C14E stroke #101418 0.01 opacity 0.5 wrap 3 align center line 1.2 spacing 0.01 shadow 0,0.1 0.1 #00000073
  image "photo.jpg" size 2x1 at 0,1,-1
text "Over" size 96 fill #FFFFFF
"##;

#[test]
fn every_3d_form_loads() {
    same_after_json(&read(EVERYTHING), "everything");
    for camera in ["ortho 3", "", "look 0,1,0", "at 0,1,4"] {
        same_after_json(&read(&format!("world\n  camera {camera}\n")), camera);
    }
    same_after_json(&read("world\n  sky studio power 0.7\n"), "studio");
}

fn first(scene: &Scene) -> &Object {
    &scene.objects[0].objects[0]
}

#[test]
fn values_are_what_was_written() {
    let scene = read("world\n  camera at -1.5,2,3 look 0,1,0\n");
    assert_eq!(first(&scene).set[&Prop::At], Value::Place([-1.5, 2.0, 3.0]));
    let scene = read("world\n  box size 0.5 fill #FFFFFF\n");
    assert_eq!(first(&scene).set[&Prop::Size], Value::Solid([0.5; 3]));
    let scene = read("world\n  box size 1x0.5x2 fill #FFFFFF\n");
    assert_eq!(
        first(&scene).set[&Prop::Size],
        Value::Solid([1.0, 0.5, 2.0])
    );
    let scene = read("world\n  camera look ball\n  ball = sphere size 1 fill #FFFFFF\n");
    assert_eq!(first(&scene).set[&Prop::Look], Value::Name("ball".into()));
    let scene = read("world\n  text \"Hi\" size 1 fill #FFFFFF\n");
    assert_eq!(
        first(&scene).set[&Prop::Font],
        Value::File("Inter.ttf".into())
    );
}

/// Words that are new in 3D stay free as names in 2D, because 2D is frozen.
#[test]
fn new_3d_words_are_still_names_in_2d() {
    read("let turn = 3\nroll = box size 9x9 fill #FFFFFF\ntone = circle size turn fill #FFFFFF\n");
}

/// What is wrong, the scene after the two head lines, the line, words in the message, words in the fix.
const BROKEN: &[(&str, &str, usize, &str, &str)] = &[
    (
        "3D object outside",
        "sphere size 1 fill #FFFFFF",
        3,
        "sphere",
        "world",
    ),
    ("camera outside", "camera at 0,1,4", 3, "camera", "world"),
    (
        "2D object inside",
        "world\n  circle size 1 fill #FFFFFF",
        4,
        "circle",
        "sphere",
    ),
    (
        "path inside",
        "world\n  path \"M0 0L1 1\" stroke #FFFFFF 1",
        4,
        "path",
        "outside",
    ),
    (
        "two worlds",
        "world\n  sky studio\nworld\n  sky studio",
        5,
        "world",
        "one",
    ),
    (
        "world in a group",
        "group\n  world\n    sky studio",
        4,
        "world",
        "left edge",
    ),
    (
        "world as a mask",
        "group\n  mask world",
        4,
        "world",
        "left edge",
    ),
    (
        "mask inside",
        "world\n  mask sphere size 1",
        4,
        "mask",
        "2D",
    ),
    (
        "two cameras",
        "world\n  camera lens 50\n  camera lens 35",
        5,
        "camera",
        "one",
    ),
    (
        "two skies",
        "world\n  sky studio\n  group\n    sky studio",
        6,
        "sky",
        "one",
    ),
    (
        "two numbers for a place",
        "world\n  camera at 0,4",
        4,
        "three numbers",
        "0,0.75,4.2",
    ),
    (
        "pixels in the world",
        "world\n  sphere size 96px fill #FFFFFF",
        4,
        "metres",
        "px",
    ),
    (
        "percent in the world",
        "world\n  sphere size 1 fill #FFFFFF at 50%,0,0",
        4,
        "50%",
        "at 0,",
    ),
    (
        "two sides for a box",
        "world\n  box size 2x1 fill #FFFFFF",
        4,
        "2x1",
        "1x0.5x1",
    ),
    (
        "three sides in 2D",
        "box size 1x2x3 fill #FFFFFF",
        3,
        "1x2x3",
        "480x80",
    ),
    (
        "unknown name",
        "world\n  camera look botle\n  bottle = model \"b.glb\"",
        4,
        "botle",
        "bottle",
    ),
    (
        "name outside the world",
        "a = box size 9x9 fill #FFFFFF\nworld\n  camera look a",
        5,
        "a",
        "world",
    ),
    (
        "looks at itself",
        "world\n  me = camera look me",
        4,
        "itself",
        "another",
    ),
    (
        "fit and scale",
        "world\n  model \"b.glb\" fit 1 scale 2",
        4,
        "fit",
        "one",
    ),
    (
        "lens and ortho",
        "world\n  camera lens 50 ortho 3",
        4,
        "ortho",
        "one",
    ),
    (
        "light without a kind",
        "world\n  light at 0,1,0",
        4,
        "light",
        "sun, area, point, spot",
    ),
    (
        "misspelled light",
        "world\n  light aera at 0,1,0",
        4,
        "aera",
        "area",
    ),
    (
        "spot without a direction",
        "world\n  light spot at 0,1,0 power 10",
        4,
        "look",
        "look 0,0,0",
    ),
    (
        "point without a place",
        "world\n  light point power 10",
        4,
        "at",
        "at ",
    ),
    (
        "word from other tools",
        "world\n  sphere size 1 fill #FFFFFF roughness 0.5",
        4,
        "roughness",
        "rough",
    ),
    ("field of view", "world\n  camera fov 50", 4, "fov", "lens"),
    (
        "half metal",
        "world\n  sphere size 1 fill #FFFFFF metal 0.5",
        4,
        "metal",
        "0 or 1",
    ),
    (
        "gradient on a surface",
        "world\n  sphere size 1 fill linear 90deg #FFFFFF, #000000",
        4,
        "gradient",
        "one colour",
    ),
    (
        "solid text with a stroke",
        "world\n  text \"Hi\" size 1 depth 0.1 fill #FFFFFF stroke #000000 1",
        4,
        "stroke",
        "depth",
    ),
    (
        "shiny flat text",
        "world\n  text \"Hi\" size 1 fill #FFFFFF rough 0.1",
        4,
        "rough",
        "depth",
    ),
    (
        "model of another kind",
        "world\n  model \"chair.fbx\"",
        4,
        "chair.fbx",
        ".glb",
    ),
    (
        "sky of another kind",
        "world\n  sky \"day.jpg\"",
        4,
        "day.jpg",
        ".hdr",
    ),
    (
        "sky without a kind",
        "world\n  sky power 1",
        4,
        "sky",
        "studio",
    ),
    ("no size", "world\n  sphere fill #FFFFFF", 4, "size", "size"),
    ("no fill", "world\n  box size 1", 4, "fill", "fill"),
    (
        "object in a model",
        "world\n  model \"b.glb\"\n    sphere size 1 fill #FFFFFF",
        5,
        "model",
        "group",
    ),
    (
        "2D rotation",
        "world\n  box size 1 fill #FFFFFF rotate 45",
        4,
        "rotate",
        "turn",
    ),
    (
        "3D word in 2D",
        "box size 9x9 fill #FFFFFF turn 45",
        3,
        "turn",
        "rotate",
    ),
];

#[test]
fn broken_worlds_name_line_problem_and_fix() {
    let mut wrong = vec![];
    for (what, text, line, message, fix) in BROKEN {
        match Scene::parse(&format!("{HEAD}{text}\n"), &[]) {
            Ok(_) => wrong.push(format!("{what}: accepted")),
            Err(errors) => {
                let e = &errors[0];
                println!("{what}\n  {}: {}\n    fix: {}", e.line, e.message, e.fix);
                if e.line != *line
                    || !e.message.contains(message)
                    || !e.fix.contains(fix)
                    || errors.len() != 1
                {
                    wrong.push(format!("{what}: {errors:?}"));
                }
            }
        }
    }
    assert!(
        wrong.is_empty(),
        "{} of {} are wrong:\n{}",
        wrong.len(),
        BROKEN.len(),
        wrong.join("\n")
    );
}

#[test]
fn json_follows_the_same_rules() {
    let json = read("world\n  camera look ball\n  ball = sphere size 1 fill #FFFFFF\n").to_json();
    for (from, to, says) in [
        ("\"look\": \"ball\"", "\"look\": \"bal\"", "bal"),
        ("\"kind\": \"sphere\"", "\"kind\": \"circle\"", "circle"),
        ("\"kind\": \"world\"", "\"kind\": \"group\"", "camera"),
        ("1x1x1", "1x1", "1x1"),
    ] {
        let changed = json.replace(from, to);
        assert_ne!(json, changed, "{from} is not in {json}");
        let e = Scene::from_json(&changed).expect_err(from);
        assert!(e[0].message.contains(says), "{from}: {e:?}");
    }
}
