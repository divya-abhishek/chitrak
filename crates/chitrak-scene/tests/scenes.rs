use chitrak_scene::Scene;

const HEAD: &str = "size 1920x1080 fps 30 length 5s\nfont \"Inter.ttf\"\n";

fn read(body: &str) -> Scene {
    Scene::parse(&format!("{HEAD}{body}"), &[]).unwrap_or_else(|e| panic!("{body}\n{e:?}"))
}

fn same_after_json(scene: &Scene, name: &str) {
    let json = scene.to_json();
    let again = Scene::from_json(&json).unwrap_or_else(|e| panic!("{name}: {e:?}"));
    assert_eq!(json, again.to_json(), "{name}");
}

#[test]
fn the_twelve_clips_load_and_survive_json() {
    let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/../../suites/2d/scenes");
    let mut count = 0;
    for file in std::fs::read_dir(dir).unwrap() {
        let path = file.unwrap().path();
        let text = std::fs::read_to_string(&path).unwrap();
        let scene = Scene::parse(&text, &[]).unwrap_or_else(|e| panic!("{path:?}: {e:?}"));
        same_after_json(&scene, &path.display().to_string());
        count += 1;
    }
    assert_eq!(count, 12);
}

#[test]
fn every_form_in_the_reference_loads() {
    let body = r##"
let brand = #FF5A00
let long = 1.5s
title = text "A \"quoted\" word\nand a line" size 90px weight 700 wrap 50% align center line 1.4 spacing 2 fill brand stroke #101418 8 dash 24,14 cap round join bevel shadow 0,24 48 #00000073 // note
  anchor bottom-right pivot 10,20 rotate 45deg scale 1.5 blur 3 opacity 0.5
  fill: 0s #FF5A00, long #00000000 ease step, 3s brand ease linear
box size 50%x80 radius 5 fill linear 0%,0% to 100%,100% #F4EFE6, #F2C14E 80%, #000000
  size: 0s 0x0, 1s 100%x80
circle size 9 fill radial #F4EFE6, #1FB5A8
path "M0 0L9 9" stroke #101418 2
image "a photo.jpg" fit contain radius 4
group at -5,50% start 1s end 2.5s
  mask box size 9x9
  group
    image "logo.svg" size 60x60
"##;
    same_after_json(&read(body), "reference");
}

#[test]
fn let_values_can_be_replaced() {
    let text = format!("{HEAD}let who = \"Ann\"\nlet big = 90\ntext who size big fill #FFFFFF\n");
    let set = |k: &str, v: &str| Scene::parse(&text, &[(k.into(), v.into())]);
    assert!(
        set("who", "Asha \"A\" Rao")
            .unwrap()
            .to_json()
            .contains(r#"Asha \"A\" Rao"#)
    );
    assert!(set("big", "120").unwrap().to_json().contains("120"));
    assert!(set("big", "huge").unwrap_err()[0].message.contains("huge"));
    assert!(set("bigg", "1").unwrap_err()[0].fix.contains("big"));
}

#[test]
fn fractional_frame_rates_are_exact() {
    let scene = Scene::parse("size 100x100 fps 30000/1001 length 1s", &[]).unwrap();
    assert!(scene.to_json().contains("30000/1001"));
}

#[test]
fn missing_settings_are_named() {
    let e = Scene::parse("fps 30\n", &[]).unwrap_err();
    assert!(
        e.iter().any(|e| e.message.contains("size"))
            && e.iter().any(|e| e.message.contains("length")),
        "{e:?}"
    );
}

#[test]
fn every_mistake_is_reported_not_only_the_first() {
    let e = Scene::parse(
        &format!("{HEAD}box size 9 fill #FFFFFF\ncircle size 9\ntxt \"a\"\n  y 5\n"),
        &[],
    )
    .unwrap_err();
    assert_eq!(
        e.iter().map(|e| e.line).collect::<Vec<_>>(),
        [3, 4, 5],
        "{e:?}"
    );
}

#[test]
fn limits_from_the_brief() {
    for bad in [
        "size 16385x10 fps 30 length 1s",
        "size 9x9 fps 30 length 601s",
        "size 9x9 fps 0 length 1s",
        "size 9x9 fps 30/0 length 1s",
        "size 0x9 fps 30 length 1s",
    ] {
        assert_eq!(Scene::parse(bad, &[]).expect_err(bad)[0].line, 1);
    }
    let nested = |n: usize| (0..n).fold(HEAD.to_string(), |s, i| s + &" ".repeat(i) + "group\n");
    same_after_json(&Scene::parse(&nested(62), &[]).unwrap(), "62 groups");
    assert!(
        Scene::parse(&nested(63), &[]).unwrap_err()[0]
            .message
            .contains("nested")
    );
}

#[test]
fn json_mistakes_name_the_place() {
    let json = read("box size 9x9 fill #FFFFFF").to_json();
    let e = Scene::from_json(&json.replace("9x9", "nine")).unwrap_err();
    assert!(
        e[0].message.contains("objects[0]") && e[0].message.contains("nine"),
        "{e:?}"
    );
    assert!(Scene::from_json("{").is_err());
    assert!(Scene::from_json(&"[".repeat(100_000)).is_err());
}

#[test]
fn schema_lists_the_same_words_as_the_reader() {
    let schema: serde_json::Value =
        serde_json::from_str(include_str!("../../../docs/scene.schema.json")).unwrap();
    let words = |v: &serde_json::Value| {
        v.as_array()
            .unwrap()
            .iter()
            .map(|w| w.as_str().unwrap().to_string())
            .collect::<Vec<_>>()
    };
    assert_eq!(
        words(&schema["$defs"]["property"]["enum"]),
        chitrak_scene::property_names(false)
    );
    assert_eq!(
        words(&schema["$defs"]["animated"]["enum"]),
        chitrak_scene::property_names(true)
    );
}
