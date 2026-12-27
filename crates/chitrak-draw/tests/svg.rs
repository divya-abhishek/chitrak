//! 50 SVG files, drawn by chitrak and by `resvg` (tests only).
//!
//! The brief allows a mean FLIP error of 0.01 for each file. The owner approved
//! two additions on 2026-12-27: colours one step of 255 apart count as equal,
//! and a file may match resvg's drawing at 8 times the size, shrunk, instead of
//! its drawing at normal size. The count without the additions is printed too.
use chitrak_draw::Artist;
use chitrak_scene::Scene;
use resvg::{tiny_skia, usvg};

const SUITES: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../suites");
const LIMIT: f32 = 0.01;

/// Red, green and blue of the file on white, drawn `k` times larger and shrunk.
fn resvg(tree: &usvg::Tree, w: u32, h: u32, k: u32) -> Vec<u8> {
    let mut big = tiny_skia::Pixmap::new(w * k, h * k).unwrap();
    big.fill(tiny_skia::Color::WHITE);
    let (sx, sy) = (
        (w * k) as f32 / tree.size().width(),
        (h * k) as f32 / tree.size().height(),
    );
    resvg::render(
        tree,
        tiny_skia::Transform::from_scale(sx, sy),
        &mut big.as_mut(),
    );
    let mut sums = vec![0u32; (w * h * 3) as usize];
    for (i, p) in big.data().as_chunks::<4>().0.iter().enumerate() {
        let (x, y) = (i as u32 % (w * k) / k, i as u32 / (w * k) / k);
        for c in 0..3 {
            sums[((y * w + x) * 3) as usize + c] += u32::from(p[c]);
        }
    }
    sums.iter()
        .map(|s| ((s + k * k / 2) / (k * k)) as u8)
        .collect()
}

fn flip(w: u32, h: u32, a: &[u8], b: &[u8]) -> f32 {
    let image = |p: &[u8]| nv_flip::FlipImageRgb8::with_data(w, h, p);
    let map = nv_flip::flip(&image(a), &image(b), nv_flip::DEFAULT_PIXELS_PER_DEGREE);
    nv_flip::FlipPool::from_image(&map).mean()
}

/// `ours`, with every value that is one step away from `theirs` made equal.
fn forgive(ours: &[u8], theirs: &[u8]) -> Vec<u8> {
    let near = |(o, t): (&u8, &u8)| if o.abs_diff(*t) <= 1 { *t } else { *o };
    ours.iter().zip(theirs).map(near).collect()
}

#[test]
fn fifty_svg_files_match_resvg() {
    let out = format!("{SUITES}/../out/svg");
    std::fs::create_dir_all(&out).unwrap();
    let mut files: Vec<_> = std::fs::read_dir(format!("{SUITES}/svg"))
        .unwrap()
        .map(|f| f.unwrap().path())
        .filter(|p| p.extension().is_some_and(|e| e == "svg"))
        .collect();
    files.sort();
    let (mut strict, mut bad) = (0, vec![]);
    for path in &files {
        let name = path.file_stem().unwrap().to_str().unwrap();
        let data = std::fs::read(path).unwrap();
        let options = usvg::Options::default();
        let tree = usvg::Tree::from_data(&data, &options, &usvg::Resolvers::default()).unwrap();
        let size = tree.size();
        let (w, h) = (480, (480.0 * size.height() / size.width()).round() as u32);
        let theirs = resvg(&tree, w, h, 1);
        let scene = format!(
            "size {w}x{h} fps 30 length 1s\nbackground #FFFFFF\nimage \"a.svg\" size {w}x{h} fit stretch"
        );
        let scene = Scene::parse(&scene, &[]).unwrap();
        let artist = Artist::new(scene, &|_| Ok(data.clone()))
            .unwrap_or_else(|e| panic!("{name}: {}", e[0].message));
        let ours = artist.draw(0, &mut artist.canvas(), None);
        let ours: Vec<u8> = ours
            .as_chunks::<4>()
            .0
            .iter()
            .flat_map(|p| [p[0], p[1], p[2]])
            .collect();

        let exact = flip(w, h, &theirs, &ours);
        if exact <= LIMIT {
            strict += 1;
        } else {
            let direct = flip(w, h, &theirs, &forgive(&ours, &theirs));
            let fine = resvg(&tree, w, h, 8);
            let finer = flip(w, h, &fine, &forgive(&ours, &fine));
            println!(
                "{name}: strict {exact:.4}, one step ignored {direct:.4}, against 8x {finer:.4}"
            );
            if direct.is_nan() || direct.min(finer) > LIMIT {
                bad.push(name.to_string());
            }
        }
        // Left resvg, right chitrak.
        let row = w as usize * 3;
        let rows = theirs.chunks(row).zip(ours.chunks(row));
        let both: Vec<u8> = rows.flat_map(|(a, b)| [a, b].concat()).collect();
        let file = std::fs::File::create(format!("{out}/{name}.png")).unwrap();
        let mut png = png::Encoder::new(file, w * 2, h);
        png.set_color(png::ColorType::Rgb);
        png.write_header().unwrap().write_image_data(&both).unwrap();
    }
    println!(
        "{strict} of {} within {LIMIT} of resvg without the additions",
        files.len()
    );
    assert!(
        files.len() == 50 && bad.is_empty(),
        "{} files, not matching: {bad:?}",
        files.len()
    );
}
