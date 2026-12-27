//! A 2-second clip is written, then read back with ffprobe and ffmpeg (tests only).
use chitrak_encode::{VideoSpec, encode_h264};
use std::process::Command;

const BRAND: [u8; 3] = [0xFF, 0x5A, 0x00];

fn run(tool: &str, args: &[&str]) -> Vec<u8> {
    let o = Command::new(tool)
        .args(args)
        .output()
        .unwrap_or_else(|e| panic!("{tool}: {e}"));
    assert!(
        o.status.success(),
        "{tool}: {}",
        String::from_utf8_lossy(&o.stderr)
    );
    o.stdout
}

fn check(fps_num: u32, fps_den: u32, frames: u32) {
    let (w, h) = (640usize, 360usize);
    let path = std::env::temp_dir().join(format!("clip-{}-{fps_num}.mp4", std::process::id()));
    let spec = VideoSpec {
        width: 640,
        height: 360,
        fps_num,
        fps_den,
        quality: chitrak_encode::QUALITY,
    };
    // Left half flat brand colour, right half a moving white bar on dark blue.
    encode_h264(&path, spec, frames, &mut |n| {
        let bar = w / 2 + (n as usize * 4) % (w / 2);
        let mut p = Vec::with_capacity(w * h * 4);
        for _ in 0..h {
            for x in 0..w {
                p.extend(if x < w / 2 {
                    BRAND
                } else if x.abs_diff(bar) < 8 {
                    [255; 3]
                } else {
                    [16, 20, 60]
                });
                p.push(255);
            }
        }
        p
    })
    .unwrap();
    let file = path.to_str().unwrap();
    let probe = String::from_utf8(run("ffprobe", &[
        "-v", "error", "-count_frames", "-select_streams", "v:0", "-show_entries",
        "stream=codec_name,width,height,r_frame_rate,nb_read_frames,color_range,color_space,color_transfer,color_primaries:format=duration",
        "-of", "default=noprint_wrappers=1", file,
    ])).unwrap();
    println!("{probe}");
    let get = |k: &str| {
        probe
            .lines()
            .find_map(|l| l.trim().strip_prefix(&format!("{k}=")))
            .unwrap_or("absent")
            .to_string()
    };
    assert_eq!(get("codec_name"), "h264");
    assert_eq!((get("width"), get("height")), ("640".into(), "360".into()));
    assert_eq!(get("r_frame_rate"), format!("{fps_num}/{fps_den}"));
    assert_eq!(get("nb_read_frames"), frames.to_string());
    let want = f64::from(frames) * f64::from(fps_den) / f64::from(fps_num);
    let got: f64 = get("duration").parse().unwrap();
    assert!(
        (got - want).abs() < 0.5 * f64::from(fps_den) / f64::from(fps_num),
        "duration {got}, wanted {want}"
    );
    for k in ["color_space", "color_transfer", "color_primaries"] {
        assert_eq!(get(k), "bt709", "{k}");
    }
    assert_eq!(get("color_range"), "tv");
    let raw = run(
        "ffmpeg",
        &[
            "-v",
            "error",
            "-i",
            file,
            "-vf",
            "scale=in_color_matrix=bt709:in_range=tv:out_range=pc:flags=accurate_rnd+full_chroma_int",
            "-f",
            "rawvideo",
            "-pix_fmt",
            "rgb24",
            "-",
        ],
    );
    assert_eq!(raw.len(), w * h * 3 * frames as usize);
    let mut off = 0;
    for f in raw.chunks_exact(w * h * 3) {
        for y in (20..h - 20).step_by(20) {
            for x in (20..w / 2 - 20).step_by(20) {
                for c in 0..3 {
                    off = off.max(f[(y * w + x) * 3 + c].abs_diff(BRAND[c]));
                }
            }
        }
    }
    println!("largest colour error in the flat area: {off} of 255");
    assert!(off <= 3, "flat colour is off by {off}");
    std::fs::remove_file(&path).unwrap();
}

#[test]
fn two_seconds_at_30() {
    check(30, 1, 60);
}

#[test]
fn two_seconds_at_29_97() {
    check(30000, 1001, 60);
}

#[test]
fn two_seconds_at_23_976() {
    check(24000, 1001, 48);
}

#[test]
fn two_seconds_at_59_94() {
    check(60000, 1001, 120);
}

/// Busy pictures must not get worse as the video goes on.
#[test]
fn a_busy_video_keeps_its_quality_to_the_end() {
    const W: usize = 640;
    const H: usize = 360;
    // Rows of 4x4 blocks in pseudo-random grey, each row moving at its own speed.
    let grey = |n: usize, x: usize, y: usize| {
        let y = y / 4;
        let x = (x + W * 9 - n * (1 + y * 7 % 5)) / 4;
        let h = (x as u32).wrapping_mul(0x9E37_79B1) ^ (y as u32).wrapping_mul(0x85EB_CA77);
        (h.wrapping_mul(0xC2B2_AE3D) >> 24) as u8
    };
    let path = std::env::temp_dir().join(format!("busy-{}.mp4", std::process::id()));
    let spec = VideoSpec {
        width: W as u32,
        height: H as u32,
        fps_num: 30,
        fps_den: 1,
        quality: chitrak_encode::QUALITY,
    };
    encode_h264(&path, spec, 90, &mut |n| {
        (0..W * H)
            .flat_map(|i| {
                let g = grey(n as usize, i % W, i / W);
                [g, g, g, 255]
            })
            .collect()
    })
    .unwrap();
    let raw = run(
        "ffmpeg",
        &[
            "-v",
            "error",
            "-i",
            path.to_str().unwrap(),
            "-f",
            "rawvideo",
            "-pix_fmt",
            "yuv420p",
            "-",
        ],
    );
    let frames: Vec<_> = raw.as_chunks::<{ W * H * 3 / 2 }>().0.iter().collect();
    assert_eq!(frames.len(), 90);
    let quality = |n: usize| {
        let sum: f64 = (0..W * H)
            .map(|i| {
                (f64::from(frames[n][i])
                    - (16.0 + f64::from(grey(n, i % W, i / W)) * 219.0 / 255.0))
                    .powi(2)
            })
            .sum();
        10.0 * (255.0 * 255.0 / (sum / (W * H) as f64)).log10()
    };
    let worst = (0..90).map(quality).fold(f64::MAX, f64::min);
    println!("worst frame {worst:.1} dB");
    std::fs::remove_file(&path).unwrap();
    assert!(worst >= 38.0, "the worst frame is {worst:.1} dB");
}
