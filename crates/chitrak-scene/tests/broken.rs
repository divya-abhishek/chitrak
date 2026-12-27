//! 30 deliberately broken scenes. Each must name the line, the problem and the fix.
use chitrak_scene::Scene;

const HEAD: &str = "size 1920x1080 fps 30 length 5s\nfont \"Inter.ttf\"\n";

/// What is wrong, the scene after the two head lines, the line, words in the message, words in the fix.
const BROKEN: [(&str, &str, usize, &str, &str); 30] = [
    (
        "misspelled object",
        "txt \"Hi\" size 9 fill #FFFFFF",
        3,
        "txt",
        "text",
    ),
    (
        "misspelled property",
        "box size 9x9 fil #FFFFFF",
        3,
        "fil",
        "fill",
    ),
    (
        "word from CSS",
        "text \"Hi\" size 9 color #FFFFFF",
        3,
        "color",
        "fill",
    ),
    (
        "property of another object",
        "circle size 9 weight 700 fill #FFFFFF",
        3,
        "weight",
        "text",
    ),
    (
        "missing closing quote",
        "text \"Hi size 9",
        3,
        "quote",
        "\"",
    ),
    (
        "missing quotes",
        "text Hello size 9 fill #FFFFFF",
        3,
        "Hello",
        "\"Hello\"",
    ),
    (
        "short colour",
        "box size 9x9 fill #FF5",
        3,
        "#FF5",
        "#RRGGBB",
    ),
    ("colour by name", "box size 9x9 fill red", 3, "red", "#"),
    (
        "one number for a box",
        "box size 480 fill #FFFFFF",
        3,
        "480",
        "480x80",
    ),
    (
        "size with a comma",
        "box size 480,80 fill #FFFFFF",
        3,
        "480",
        "480x80",
    ),
    (
        "position without a comma",
        "box size 9x9 fill #FFFFFF at 5 5",
        3,
        "5",
        "960,540",
    ),
    ("no size", "box fill #FFFFFF", 3, "size", "size"),
    ("nothing to draw", "box size 9x9", 3, "fill", "fill"),
    (
        "time without s",
        "box size 9x9 fill #FFFFFF\n  x: 1 5, 2 9",
        4,
        "time",
        "1s",
    ),
    (
        "times go back",
        "box size 9x9 fill #FFFFFF\n  x: 2s 5, 1s 9",
        4,
        "1s",
        "order",
    ),
    (
        "missing comma between times",
        "box size 9x9 fill #FFFFFF\n  x: 1s 5 2s 9",
        4,
        "2s",
        "comma",
    ),
    (
        "unknown easing",
        "box size 9x9 fill #FFFFFF\n  x: 1s 5, 2s 9 ease bounce",
        4,
        "bounce",
        "in-out",
    ),
    (
        "animation that cannot be",
        "text \"Hi\" size 9 fill #FFFFFF\n  anchor: 1s left, 2s right",
        4,
        "anchor",
        "anchor left",
    ),
    (
        "opacity as a percentage",
        "box size 9x9 fill #FFFFFF opacity 50",
        3,
        "opacity",
        "0",
    ),
    (
        "the same property twice",
        "box size 9x9 fill #FFFFFF fill #000000",
        3,
        "fill",
        "one",
    ),
    (
        "object inside a box",
        "box size 9x9 fill #FFFFFF\n  text \"Hi\" size 9 fill #FFFFFF",
        4,
        "text",
        "group",
    ),
    (
        "indented under nothing",
        "  box size 9x9 fill #FFFFFF",
        3,
        "indented",
        "left",
    ),
    (
        "uneven indentation",
        "group\n    box size 9x9 fill #FFFFFF\n  box size 9x9 fill #FFFFFF",
        5,
        "line up",
        "4 spaces",
    ),
    (
        "tab",
        "group\n\tbox size 9x9 fill #FFFFFF",
        4,
        "tab",
        "spaces",
    ),
    (
        "name nobody defined",
        "text headlin size 9 fill #FFFFFF",
        3,
        "headlin",
        "let headlin",
    ),
    ("reserved name", "let box = 5", 3, "box", "another name"),
    (
        "mask outside a group",
        "mask circle size 9",
        3,
        "mask",
        "group",
    ),
    (
        "one-colour gradient",
        "box size 9x9 fill linear 90deg #FFFFFF",
        3,
        "two colours",
        "#",
    ),
    ("second size line", "size 100x100", 3, "size", "one"),
    (
        "ends before it starts",
        "group start 3s end 2s",
        3,
        "end",
        "after 3s",
    ),
];

#[test]
fn thirty_broken_scenes_name_line_problem_and_fix() {
    let mut wrong = vec![];
    for (what, text, line, message, fix) in BROKEN {
        let errors = Scene::parse(&format!("{HEAD}{text}\n"), &[]).expect_err(what);
        let e = errors.first();
        if let Some(e) = e {
            println!("{what}\n  {e:?}");
        }
        if !e.is_some_and(|e| e.line == line && e.message.contains(message) && e.fix.contains(fix))
            || errors.len() != 1
        {
            wrong.push(format!("{what}: {errors:?}"));
        }
    }
    assert!(
        wrong.is_empty(),
        "{} of 30 are wrong:\n{}",
        wrong.len(),
        wrong.join("\n")
    );
}
