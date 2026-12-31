use chitrak_draw::Artist;
use chitrak_scene::{Error, Scene};

const SUITES: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../suites");

fn load(name: &str) -> Result<Vec<u8>, String> {
    match name {
        "words.svg" => Ok(br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 9 9"><text y="9">Hi</text></svg>"#.to_vec()),
        // Only the first part of a PNG that says it is 20,000 x 20,000 pixels.
        "huge.png" => {
            let mut data = vec![];
            let mut png = png::Encoder::new(&mut data, 20_000, 20_000);
            png.set_color(png::ColorType::Rgba);
            drop(png.write_header());
            Ok(data)
        }
        "half.svg" => Ok(br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 10 10"><path d="M0 0H5V10H0Z" fill="#1FB5A8"/></svg>"##.to_vec()),
        "wide.png" => {
            let mut data = vec![];
            let mut png = png::Encoder::new(&mut data, 40, 20);
            png.set_color(png::ColorType::Rgb);
            let red = [255, 0, 0].repeat(40 * 20);
            png.write_header().unwrap().write_image_data(&red).unwrap();
            Ok(data)
        }
        "deep.svg" => svg(&("<g>".repeat(1000) + SQUARE + &"</g>".repeat(1000))),
        // Every level uses the one before ten times: 10^12 squares.
        "many.svg" => {
            let level = |n: usize| {
                let uses = format!("<use href=\"#u{}\"/>", n - 1).repeat(10);
                format!("<g id=\"u{n}\">{uses}</g>")
            };
            let levels: String = (1..=12).map(level).collect();
            svg(&format!("<defs><g id=\"u0\">{SQUARE}</g>{levels}</defs><use href=\"#u12\"/>"))
        }
        "dashes.svg" => svg("<path d=\"M0 0H9\" stroke=\"#fff\" stroke-dasharray=\"0.000001\"/>"),
        "half.jpg" => file("images/photo-03.jpg").map(|d| d[..d.len() / 2].to_vec()),
        "no-head.ttf" => file("fonts/Inter.ttf").map(|d| without(d, b"head")),
        "no-glyf.ttf" => file("fonts/Inter.ttf").map(|d| without(d, b"glyf")),
        _ => file(name),
    }
}

const SQUARE: &str = "<path d=\"M0 0H9V9H0Z\"/>";

fn svg(inside: &str) -> Result<Vec<u8>, String> {
    Ok(
        format!("<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 9 9\">{inside}</svg>")
            .into_bytes(),
    )
}

/// The font with another name in its list for one of its tables.
fn without(mut font: Vec<u8>, table: &[u8; 4]) -> Vec<u8> {
    let i = (12..).step_by(16).find(|i| font[*i..*i + 4] == *table);
    font[i.unwrap()..][..4].copy_from_slice(b"ZZZZ");
    font
}

fn file(name: &str) -> Result<Vec<u8>, String> {
    std::fs::read(format!("{SUITES}/assets/{name}")).map_err(|e| e.to_string())
}

fn artist(body: &str) -> Result<Artist, Vec<Error>> {
    let text = format!(
        "size 200x100 fps 10 length 2s\nfont \"fonts/Inter.ttf\"\nbackground #000000\n{body}\n"
    );
    Artist::new(
        Scene::parse(&text, &[]).unwrap_or_else(|e| panic!("{body}: {e:?}")),
        &load,
    )
}

struct Picture(Vec<u8>);

impl Picture {
    fn at(&self, x: usize, y: usize) -> [u8; 4] {
        self.0[(y * 200 + x) * 4..][..4].try_into().unwrap()
    }
}

fn frame(body: &str, n: u32) -> Picture {
    let a = artist(body).unwrap_or_else(|e| panic!("{body}: {e:?}"));
    Picture(a.draw(n, &mut a.canvas(), None))
}

const ORANGE: [u8; 4] = [0xFF, 0x5A, 0x00, 255];
const BLACK: [u8; 4] = [0, 0, 0, 255];
const WHITE: [u8; 4] = [255; 4];

fn close(a: [u8; 4], b: [u8; 4], by: u8) -> bool {
    a.iter().zip(b).all(|(a, b)| a.abs_diff(b) <= by)
}

#[test]
fn brand_colour_is_exact_in_shapes_and_text() {
    assert_eq!(frame("box size 50x50 fill #FF5A00", 0).at(25, 25), ORANGE);
    // The stem of a 300 px letter I is far wider than one pixel.
    assert_eq!(
        frame(
            "text \"I\" size 300 weight 900 fill #FF5A00 at 100,50 anchor center",
            0
        )
        .at(100, 50),
        ORANGE
    );
    assert_eq!(
        frame(
            "group\n  opacity 1\n  circle size 50 fill #FF5A00 at 50,50",
            0
        )
        .at(50, 50),
        ORANGE
    );
}

#[test]
fn anchors_place_the_named_part() {
    // A 40x20 box whose named part sits at 100,50: its middle must be here.
    for (anchor, x, y) in [
        ("top-left", 120, 60),
        ("top", 100, 60),
        ("right", 80, 50),
        ("center", 100, 50),
        ("bottom-right", 80, 40),
    ] {
        let p = frame(
            &format!("box size 40x20 fill #FF5A00 at 100,50 anchor {anchor}"),
            0,
        );
        assert_eq!(
            [p.at(x - 19, y - 9), p.at(x + 18, y + 8)],
            [ORANGE; 2],
            "{anchor}"
        );
        assert_eq!(
            [
                p.at(x - 21, y),
                p.at(x + 20, y),
                p.at(x, y - 11),
                p.at(x, y + 10)
            ],
            [BLACK; 4],
            "{anchor}"
        );
    }
}

#[test]
fn percentages_follow_the_frame() {
    let p = frame("box size 50%x10% fill #FF5A00 at 25%,50%", 0);
    assert_eq!([p.at(50, 50), p.at(149, 59)], [ORANGE; 2]);
    assert_eq!([p.at(49, 55), p.at(150, 55), p.at(100, 60)], [BLACK; 3]);
}

#[test]
fn animation_follows_time_and_easing() {
    let x = |ease: &str, n: u32| {
        let p = frame(
            &format!("box size 2x100 fill #FFFFFF\n  x: 0.5s 10, 1.5s 110{ease}"),
            n,
        );
        (0..200).find(|x| p.at(*x, 50)[0] > 127).unwrap()
    };
    assert_eq!(
        [
            x(" ease linear", 0),
            x(" ease linear", 5),
            x(" ease linear", 10),
            x(" ease linear", 15),
            x(" ease linear", 19)
        ],
        [10, 10, 60, 110, 110]
    );
    assert_eq!([x(" ease step", 14), x(" ease step", 15)], [10, 110]);
    // Half way in time: CSS cubic-bezier(0.16,1,0.3,1) is at 0.972 and (0.65,0,0.35,1) at 0.5.
    assert_eq!([x("", 10), x(" ease in-out", 10)], [107, 60]);
}

#[test]
fn start_and_end_shift_the_times_inside() {
    let body =
        "group start 1s end 1.5s\n  box size 9x9 fill #FF5A00\n    x: 0s 0, 0.4s 100 ease linear";
    assert_eq!(frame(body, 9).at(4, 4), BLACK);
    assert_eq!(frame(body, 10).at(4, 4), ORANGE);
    assert_eq!(frame(body, 14).at(104, 4), ORANGE);
    assert_eq!(frame(body, 15).at(104, 4), BLACK);
}

#[test]
fn rotation_and_scale_turn_around_the_pivot() {
    let p = frame(
        "box size 60x20 fill #FF5A00 at 100,50 anchor center rotate 90",
        0,
    );
    assert_eq!(
        [p.at(100, 25), p.at(100, 74), p.at(75, 50)],
        [ORANGE, ORANGE, BLACK]
    );
    let p = frame(
        "group at 100,50 scale 2 rotate 180deg\n  box size 20x10 fill #FF5A00",
        0,
    );
    assert_eq!(
        [p.at(62, 32), p.at(98, 48), p.at(102, 52)],
        [ORANGE, ORANGE, BLACK]
    );
    let p = frame(
        "group pivot 100,50 scale 0.5\n  box size 200x100 fill #FF5A00",
        0,
    );
    assert_eq!(
        [p.at(51, 26), p.at(148, 73), p.at(48, 50)],
        [ORANGE, ORANGE, BLACK]
    );
}

#[test]
fn a_mask_cuts_the_group_and_nothing_else() {
    let p = frame(
        "box size 20x100 fill #FFFFFF\ngroup at 100,50\n  mask circle size 60\n  box size 200x100 fill #FF5A00 anchor center",
        0,
    );
    assert_eq!(
        [
            p.at(100, 50),
            p.at(75, 50),
            p.at(10, 50),
            p.at(140, 50),
            p.at(100, 5)
        ],
        [ORANGE, ORANGE, WHITE, BLACK, BLACK]
    );
}

#[test]
fn a_mask_works_inside_a_blurred_group_at_the_edge() {
    let p = frame(
        "group blur 2\n  mask box size 100x100\n  box size 200x100 fill #FFFFFF",
        0,
    );
    assert!(
        p.at(50, 50)[0] > 250 && p.at(150, 50)[0] < 5,
        "{:?} {:?}",
        p.at(50, 50),
        p.at(150, 50)
    );
}

#[test]
fn group_opacity_fades_the_group_as_one() {
    let p = frame(
        "group opacity 0.5\n  box size 100x100 fill #FFFFFF\n  box size 150x100 fill #FFFFFF",
        0,
    );
    assert!(
        close(p.at(50, 50), [128, 128, 128, 255], 1) && p.at(50, 50) == p.at(120, 50),
        "{:?}",
        p.at(50, 50)
    );
}

#[test]
fn gradients_run_the_way_css_does() {
    let p = frame("box size 200x100 fill linear 90deg #000000, #FFFFFF", 0);
    assert!(
        close(p.at(100, 50), [128, 128, 128, 255], 2)
            && p.at(1, 50)[0] < 4
            && p.at(198, 50)[0] > 251
    );
    let p = frame(
        "box size 200x100 fill linear 0%,0% to 0%,100% #000000, #FFFFFF 50%",
        0,
    );
    assert!(
        close(p.at(100, 25), [128, 128, 128, 255], 4) && p.at(10, 60) == WHITE,
        "{:?}",
        p.at(100, 25)
    );
    let p = frame("circle size 100 fill radial #FFFFFF, #000000 at 100,50", 0);
    assert!(
        p.at(100, 50)[0] > 250 && close(p.at(125, 50), [128, 128, 128, 255], 4),
        "{:?}",
        p.at(125, 50)
    );
}

#[test]
fn strokes_shadows_and_blur_reach_where_they_should() {
    let p = frame("box size 50x50 stroke #FF5A00 10 at 50,20", 0);
    assert_eq!(
        [p.at(46, 40), p.at(54, 40), p.at(75, 45)],
        [ORANGE, ORANGE, BLACK]
    );
    let p = frame("path \"M10 50H190\" stroke #FF5A00 10 dash 20,20", 0);
    assert_eq!([p.at(20, 50), p.at(40, 50)], [ORANGE, BLACK]);
    let p = frame(
        "box size 40x40 fill #FF5A00 shadow 60,0 0 #FFFFFF at 20,20",
        0,
    );
    assert_eq!([p.at(30, 30), p.at(100, 40)], [ORANGE, WHITE]);
    // A softness of 20 is a Gaussian of 10 px, as in CSS: half strength at the edge.
    let p = frame(
        "box size 100x300 fill #000000 shadow 0,0 20 #FFFFFF at 0,-100",
        0,
    );
    assert!(
        p.at(101, 50)[0].abs_diff(120) < 10 && p.at(140, 50)[0] < 3,
        "{:?}",
        p.at(101, 50)
    );
    let p = frame("box size 100x300 fill #FFFFFF blur 10 at 0,-100", 0);
    assert!(p.at(100, 50)[0].abs_diff(127) < 8, "{:?}", p.at(100, 50));
}

#[test]
fn a_large_blur_is_an_exact_gaussian_even_from_outside_the_frame() {
    // The edge of a half plane, blurred by 20 px, 10 px outside the picture on the left.
    let p = frame(
        "box size 2000x2000 fill #FFFFFF blur 20 at -10,-900 anchor top-right",
        0,
    );
    // 255 * (1 - normal distribution((x + 0.5 + 10) / 20))
    for (x, want) in [(0, 76.4), (10, 38.9), (20, 16.2), (40, 1.5), (80, 0.0)] {
        assert!(
            (f64::from(p.at(x, 50)[0]) - want).abs() <= 1.0,
            "{x}: {:?} instead of {want}",
            p.at(x, 50)
        );
    }
}

#[test]
fn a_huge_blur_is_safe() {
    let p = frame(
        "group blur 1000 scale 50\n  box size 100x100 fill #FFFFFF shadow 0,0 1000 #FFFFFF",
        0,
    );
    assert!(p.at(100, 50)[0] < 10);
}

#[test]
fn images_fit_their_frame() {
    // half.svg is square: teal on the left half, see-through on the right.
    const TEAL: [u8; 4] = [0x1F, 0xB5, 0xA8, 255];
    let p = frame("image \"half.svg\" size 200x100", 0);
    assert_eq!([p.at(95, 50), p.at(105, 50)], [TEAL, BLACK], "cover");
    let p = frame("image \"half.svg\" size 200x100 fit contain", 0);
    assert_eq!(
        [p.at(40, 50), p.at(60, 50), p.at(110, 50)],
        [BLACK, TEAL, BLACK],
        "contain"
    );
    let p = frame("image \"images/photo-03.jpg\" size 200x100 radius 40", 0);
    assert!(p.at(0, 0) == BLACK && p.at(100, 50) != BLACK);
}

#[test]
fn text_wraps_and_reads_right_to_left() {
    let rows = |body: &str| {
        let p = frame(body, 0);
        (0..100)
            .filter(|y| (0..200).any(|x| p.at(x, *y)[0] > 100))
            .count()
    };
    let (one, two) = (
        rows("text \"HHHH HHHH\" size 20 fill #FFFFFF at 0,50"),
        rows("text \"HHHH HHHH\" size 20 wrap 80 fill #FFFFFF at 0,50"),
    );
    assert!(
        (13..=16).contains(&one) && two >= 2 * one - 1,
        "{one} {two}"
    );
    assert!(artist("text \"قهوة\" font \"fonts/NotoSansArabic.ttf\" size 40 fill #FFFFFF").is_ok());
}

#[test]
fn missing_things_are_named_with_their_line() {
    for (body, words) in [
        ("text \"Hi ক\" size 40 fill #FFFFFF", "ক"),
        ("image \"words.svg\"", "text"),
        ("image \"nope.png\"", "nope.png"),
        ("image \"huge.png\"", "20000x20000"),
        ("image \"fonts/Inter.ttf\"", "Inter.ttf"),
        (
            "text \"Hi\" font \"images/logo.svg\" size 9 fill #FFFFFF",
            "logo.svg",
        ),
    ] {
        let e = artist(body)
            .err()
            .unwrap_or_else(|| panic!("{body} was accepted"));
        assert!(
            e[0].line == 4 && e[0].message.contains(words) && !e[0].fix.is_empty(),
            "{e:?}"
        );
    }
}

#[test]
fn a_frame_is_the_same_every_time_and_in_any_order() {
    let text = std::fs::read_to_string(format!("{SUITES}/2d/scenes/09-shadows-blur.scene"))
        .unwrap()
        .replace("../../assets/", "");
    let a = Artist::new(Scene::parse(&text, &[]).unwrap(), &load).unwrap();
    assert_eq!(a.frames(), 150);
    let mut used = a.canvas();
    let forward: Vec<_> = [20, 90].map(|n| a.draw(n, &mut used, None)).into();
    assert!(
        forward[0] == a.draw(20, &mut used, None)
            && forward[1] == a.draw(90, &mut a.canvas(), None)
    );
}

#[test]
fn lines_are_aligned_inside_the_wrap_width() {
    // The first and last white column of a short word in a line 160 wide.
    let ends = |align: &str| {
        let body = format!("text \"HH\" size 20 wrap 160 align {align} fill #FFFFFF at 20,50");
        let p = frame(&body, 0);
        let lit = |x: &usize| (0..100).any(|y| p.at(*x, y)[0] > 127);
        ((0..200).find(lit).unwrap(), (0..200).rfind(lit).unwrap())
    };
    let (left, center, right) = (ends("left"), ends("center"), ends("right"));
    assert!((20..=24).contains(&left.0), "{left:?}");
    assert!((center.0 + center.1).abs_diff(199) <= 2, "{center:?}");
    assert!((176..=180).contains(&right.1), "{right:?}");
}

#[test]
fn what_would_fill_the_memory_or_crash_is_refused() {
    for (body, words) in [
        (
            "path \"M0 0L1000000000 0\" stroke #FF0000 2 dash 5,5",
            "1000000",
        ),
        ("path \"M0 0C1e15 0 0 1e15 5 5Z\" fill #FF0000", "1000000"),
        ("path \"M0 0C1e300 0 0 1e300 5 5Z\" fill #FF0000", "1000000"),
        (
            "box size 100x100 stroke #FFFFFF 2 dash 0.000001,0.000001",
            "dashes",
        ),
        (
            "circle size 100 stroke #FFFFFF 2 dash 0.000001,0.000001",
            "dashes",
        ),
        (
            "path \"M0 0H900000\" stroke #FFFFFF 2 dash 0.5,0.5",
            "dashes",
        ),
        (
            "box size 1x1 stroke #FFFFFF 2 dash 0.01,0.01\n  width: 0s 1, 1s 900000",
            "dashes",
        ),
        (
            "text \"Hello\" size 100 stroke #FFFFFF 2 dash 0.000001,0.000001",
            "dashes",
        ),
        ("image \"dashes.svg\"", "dashes"),
        ("image \"many.svg\"", "parts"),
        ("image \"half.jpg\"", "incomplete"),
        (
            "text \"Hi\" font \"no-head.ttf\" size 40 fill #FFFFFF",
            "no-head.ttf",
        ),
        (
            "text \"Hi\" font \"no-glyf.ttf\" size 40 fill #FFFFFF",
            "no-glyf.ttf",
        ),
    ] {
        match artist(body) {
            Ok(_) => panic!("{body} was accepted"),
            Err(e) => assert!(e[0].message.contains(words) && e[0].line == 4, "{e:?}"),
        }
    }
    // Ordinary dashes and large shapes stay possible.
    for body in [
        "box size 100x100 stroke #FFFFFF 2 dash 1,1",
        "path \"M0 0H900000\" stroke #FFFFFF 2 dash 24,14",
        "path \"M-1000000 0H1000000\" stroke #FFFFFF 2",
    ] {
        frame(body, 0);
    }
}

#[test]
fn deeply_nested_drawings_are_refused() {
    let e = artist("image \"deep.svg\"").err().unwrap();
    assert!(e[0].message.contains("64"), "{e:?}");
}

#[test]
fn enormous_scales_need_no_enormous_memory() {
    // 16 million times a million pixels wide, and then beyond every number.
    for levels in [4, 60] {
        let mut body = String::new();
        for i in 0..levels {
            let space = " ".repeat(i);
            body += &format!("{space}group scale 1000\n");
        }
        let space = " ".repeat(levels);
        body += &format!("{space}circle size 16384 fill #FF5A00 stroke #FFFFFF 1 dash 1,1\n");
        body += &format!("{space}text \"Hi\" size 1000 fill #FF5A00\n");
        let p = frame(&body, 0);
        if levels == 4 {
            assert_eq!(p.at(10, 10), ORANGE);
        }
    }
}

#[test]
fn contained_photos_leave_the_rest_empty() {
    let rows = |more: &str| {
        let p = frame(
            &format!("image \"wide.png\" size 100x100 fit contain{more}"),
            0,
        );
        (0..100)
            .filter(|y| p.at(50, *y) == [255, 0, 0, 255])
            .count()
    };
    assert_eq!((rows(""), rows(" radius 10")), (50, 50));
}
