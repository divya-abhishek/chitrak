//! The `let` lines of a scene as fields that somebody can fill in.
use chitrak_scene::{Scene, fields, fill};

const TEXT: &str = r##"// A test
size 100x100 fps 30 length 1s
font "a.ttf"

// Shown in large letters
let head-line = "Say \"hi\"\nnow" // the end
let paint = #FF5A00
let big = 12px
let wait = 1.5s
let photo = "a/b.JPG"
let thing = "it.glb"
let letters = "a.ttf"
let site = "Visit bakery.png"

text head-line size big fill paint
image photo
  start wait
world
  model thing fit 1
text site font letters size 9 fill paint
"##;

#[test]
fn let_lines_become_fields() {
    let all = fields(TEXT);
    let short: Vec<_> = all
        .iter()
        .map(|f| (f.name.as_str(), f.label.as_str(), f.kind, f.value.as_str()))
        .collect();
    assert_eq!(
        short,
        [
            ("head-line", "Head line", "text", "Say \"hi\"\nnow"),
            ("paint", "Paint", "color", "#FF5A00"),
            ("big", "Big", "value", "12px"),
            ("wait", "Wait", "value", "1.5s"),
            ("photo", "Photo", "image", "a/b.JPG"),
            ("thing", "Thing", "model", "it.glb"),
            ("letters", "Letters", "font", "a.ttf"),
            // It looks like a file, but it is used as words.
            ("site", "Site", "text", "Visit bakery.png"),
        ]
    );
    assert_eq!(all[0].help, "Shown in large letters");
    assert_eq!(all[1].help, "");
}

#[test]
fn filling_in_changes_only_the_values() {
    let set = [
        ("head-line", "New \\ \"one\"\nline"),
        ("paint", "#00FF0080"),
    ];
    let set = set.map(|(a, b)| (a.to_string(), b.to_string()));
    let new = fill(TEXT, &set).unwrap();
    let find = |name: &str| fields(&new).into_iter().find(|f| f.name == name).unwrap();
    assert_eq!(find("head-line").value, set[0].1);
    assert_eq!(find("paint").value, set[1].1);
    // What a scene draws is the same either way.
    assert_eq!(
        Scene::parse(&new, &[]).unwrap().to_json(),
        Scene::parse(TEXT, &set).unwrap().to_json()
    );
    // Every other line stays as it was.
    let same = |t: &str| -> Vec<String> {
        let other = |l: &&str| !l.starts_with("let head-line") && !l.starts_with("let paint");
        t.lines().filter(other).map(str::to_string).collect()
    };
    assert_eq!(same(&new), same(TEXT));
    assert_eq!(fill(TEXT, &[]).unwrap(), TEXT);
}

#[test]
fn a_value_cannot_become_something_else() {
    for (name, value) in [
        ("paint", "red"),
        ("paint", "#FF5A00\ntext \"x\""),
        ("big", "\"text\""),
        ("nothing", "1"),
    ] {
        let set = [(name.to_string(), value.to_string())];
        assert!(fill(TEXT, &set).is_err(), "{name} = {value}");
    }
}
