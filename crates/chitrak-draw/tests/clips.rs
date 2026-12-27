//! The 12 clips against the approved Remotion code, laid out four times larger
//! and shrunk, because at normal size a browser moves text and boxes by up to
//! a pixel. The pictures are not in Git. To make them: `node stills.mjs large`
//! in suites/2d/remotion, then `python suites/2d/shrink.py`.
use chitrak_draw::Artist;
use chitrak_scene::Scene;

const SUITES: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../suites");
/// The largest mean FLIP error, after one-level rounding differences are taken out.
/// Two clips have a higher limit, because the reference itself is less exact there:
/// - small moving text: at normal size, Remotion is 0.092 away from this reference;
/// - blur: against the calculated Gaussian, chitrak is off by 0.46 levels on
///   average and the browser by 0.62.
fn limit(name: &str) -> f32 {
    match &name[..2] {
        "05" => 0.04,
        "09" => 0.03,
        _ => 0.02,
    }
}

fn times(clip: &str) -> [f64; 2] {
    match clip {
        "08-mask-wipe" => [1.7, 3.8],
        "12-sixty-seconds" => [15.0, 42.0],
        "09-shadows-blur" => [0.9, 3.0],
        _ => [1.0, 2.9],
    }
}

/// RGB over black, because FLIP compares opaque pictures.
fn rgb(rgba: &[u8]) -> Vec<u8> {
    rgba.as_chunks::<4>()
        .0
        .iter()
        .flat_map(|p| [0, 1, 2].map(|i| (u32::from(p[i]) * u32::from(p[3]) / 255) as u8))
        .collect()
}

/// Our picture, with the reference's value wherever the two differ by one level.
fn without_rounding(ours: &[u8], theirs: &[u8]) -> Vec<u8> {
    ours.iter()
        .zip(theirs)
        .map(|(a, b)| if a.abs_diff(*b) <= 1 { *b } else { *a })
        .collect()
}

fn save(path: &str, rgba: &[u8]) {
    let mut png = png::Encoder::new(
        std::io::BufWriter::new(std::fs::File::create(path).unwrap()),
        1920,
        1080,
    );
    png.set_color(png::ColorType::Rgba);
    png.set_compression(png::Compression::Fast);
    png.write_header().unwrap().write_image_data(rgba).unwrap();
}

fn preview(path: &str) -> Vec<u8> {
    let file = std::fs::File::open(path).unwrap_or_else(|_| {
        panic!("{path} is missing: see the top of crates/chitrak-draw/tests/clips.rs")
    });
    let mut decoder = png::Decoder::new(std::io::BufReader::new(file));
    decoder.set_transformations(
        png::Transformations::normalize_to_color8() | png::Transformations::ALPHA,
    );
    let mut reader = decoder.read_info().unwrap();
    let mut data = vec![0; reader.output_buffer_size().unwrap()];
    reader.next_frame(&mut data).unwrap();
    data
}

#[test]
fn twelve_clips_match_the_approved_previews() {
    let out = format!("{SUITES}/../out/clips");
    std::fs::create_dir_all(&out).unwrap();
    let mut clips: Vec<_> = std::fs::read_dir(format!("{SUITES}/2d/scenes"))
        .unwrap()
        .map(|f| f.unwrap().path())
        .collect();
    clips.sort();
    let jobs: Vec<_> = clips.iter().flat_map(|c| [(c, 0), (c, 1)]).collect();
    let next = std::sync::atomic::AtomicUsize::new(0);
    let mut results: Vec<(String, f32)> = std::thread::scope(|s| {
        let work: Vec<_> = (0..6)
            .map(|_| {
                s.spawn(|| {
                    let mut done = vec![];
                    while let Some((path, i)) =
                        jobs.get(next.fetch_add(1, std::sync::atomic::Ordering::Relaxed))
                    {
                        let name = path.file_stem().unwrap().to_str().unwrap();
                        let scene =
                            Scene::parse(&std::fs::read_to_string(path).unwrap(), &[]).unwrap();
                        let load = |file: &str| {
                            std::fs::read(path.parent().unwrap().join(file))
                                .map_err(|e| e.to_string())
                        };
                        let artist =
                            Artist::new(scene, &load).unwrap_or_else(|e| panic!("{name}: {e:?}"));
                        let ours = artist.draw(
                            (times(name)[*i] * 30.0).round() as u32,
                            &mut artist.canvas(),
                            None,
                        );
                        save(&format!("{out}/{name}-{i}.png"), &ours);
                        let theirs = rgb(&preview(&format!(
                            "{SUITES}/previews/2d-exact/{name}-{i}.png"
                        )));
                        let image = |p: &[u8]| nv_flip::FlipImageRgb8::with_data(1920, 1080, p);
                        let ours = without_rounding(&rgb(&ours), &theirs);
                        let flip = nv_flip::flip(
                            &image(&theirs),
                            &image(&ours),
                            nv_flip::DEFAULT_PIXELS_PER_DEGREE,
                        );
                        done.push((
                            format!("{name}-{i}"),
                            nv_flip::FlipPool::from_image(&flip).mean(),
                        ));
                    }
                    done
                })
            })
            .collect();
        work.into_iter().flat_map(|w| w.join().unwrap()).collect()
    });
    results.sort_by(|a, b| a.0.cmp(&b.0));
    for (name, flip) in &results {
        println!("{name} {flip:.5}");
    }
    let bad: Vec<_> = results
        .iter()
        .filter(|r| r.1.is_nan() || r.1 > limit(&r.0))
        .collect();
    assert!(
        results.len() == 24 && bad.is_empty(),
        "over the limit: {bad:?}"
    );
}
