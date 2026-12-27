//! `doctor`: what this machine can do.
//!
//! Each device is tested in its own process, because a faulty graphics driver
//! can crash the program that uses it. The parent never touches a GPU.

use crate::{APP, gpu};
use chitrak_encode::{QUALITY, VideoSpec, encode_h264};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use std::{
    fs,
    io::Read,
    path::Path,
    process::{Command, Output, Stdio},
    thread::JoinHandle,
    time::{Duration, Instant},
};

/// Everything `doctor` found, as saved in `doctor.json`.
#[derive(Serialize)]
pub struct Report {
    pub app: String,
    pub version: String,
    pub os: String,
    pub arch: String,
    pub devices: Vec<Device>,
    pub renderer_2d: Check,
    pub h264_encoder: Check,
}

/// One way to reach a GPU: the same chip can appear under Vulkan and Direct3D.
#[derive(Serialize, Deserialize)]
pub struct Identity {
    pub name: String,
    pub kind: String,
    pub backend: String,
    pub driver: String,
    /// Set if the program tests this path but never renders with it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub not_used_because: Option<String>,
}

#[derive(Serialize, Deserialize)]
pub struct Device {
    #[serde(flatten)]
    pub id: Identity,
    pub picture: Check,
    pub ray_query: Check,
    /// False if the driver crashed during the tests or while shutting down.
    #[serde(default)]
    pub closes_cleanly: bool,
}

/// One test: "works", "fails" or "not offered".
#[derive(Serialize, Deserialize)]
pub struct Check {
    pub status: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub file: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub milliseconds: Option<u128>,
}

impl Check {
    fn run(file: Option<String>, test: impl FnOnce() -> Result<(), String>) -> Self {
        let start = Instant::now();
        let result = test();
        let milliseconds = Some(start.elapsed().as_millis());
        match result {
            Ok(()) => Self {
                status: "works".into(),
                error: None,
                file,
                milliseconds,
            },
            Err(e) => Self {
                status: "fails".into(),
                error: Some(e),
                file: None,
                milliseconds,
            },
        }
    }
}

/// Tests every device and the video encoder, and saves the results in `dir`.
/// `program` is this program's own file, started again once per device.
pub fn run(program: &Path, dir: &Path) -> Result<Report, String> {
    fs::create_dir_all(dir).map_err(|e| format!("cannot create {}: {e}", dir.display()))?;
    let (list, _) = child::<Vec<Identity>>(program, dir, None)?;
    let devices =
        list.into_iter()
            .enumerate()
            .map(|(n, id)| match child::<Device>(program, dir, Some(n)) {
                Ok((device, closes_cleanly)) => Device {
                    closes_cleanly,
                    ..device
                },
                Err(e) => Device::crashed(id, e),
            });
    let devices = devices.collect();
    let clip = "encoder-test.mp4";
    let report = Report {
        app: APP.into(),
        version: env!("CARGO_PKG_VERSION").into(),
        os: std::env::consts::OS.into(),
        arch: std::env::consts::ARCH.into(),
        devices,
        renderer_2d: Check::run(None, check_2d),
        h264_encoder: Check::run(Some(clip.into()), || test_clip(&dir.join(clip))),
    };
    let json = serde_json::to_string_pretty(&report).map_err(|e| e.to_string())?;
    let file = dir.join("doctor.json");
    fs::write(&file, json).map_err(|e| format!("cannot write {}: {e}", file.display()))?;
    Ok(report)
}

/// Runs the hidden `probe` command and reads its answer. The flag is false if
/// the driver crashed after the answer was given.
fn child<T: DeserializeOwned>(
    program: &Path,
    dir: &Path,
    device: Option<usize>,
) -> Result<(T, bool), String> {
    let mut command = Command::new(program);
    command
        .arg("probe")
        .arg("--out")
        .arg(dir)
        .args(device.map(|n| n.to_string()));
    let out = output_within(&mut command, PATIENCE)?;
    let answer = serde_json::from_slice(&out.stdout).map_err(|_| {
        let said = String::from_utf8_lossy(&out.stderr);
        format!(
            "the graphics driver crashed during the test ({}). {}",
            out.status,
            said.trim()
        )
    })?;
    Ok((answer, out.status.success()))
}

/// How long one device may take for its test. Software devices need a few seconds.
pub const PATIENCE: Duration = Duration::from_secs(60);

/// Like `output`, but stops the program after `limit`: a faulty driver can also freeze.
pub fn output_within(command: &mut Command, limit: Duration) -> Result<Output, String> {
    fn read(mut from: impl Read + Send + 'static) -> JoinHandle<Vec<u8>> {
        std::thread::spawn(move || {
            let mut data = vec![];
            let _ = from.read_to_end(&mut data);
            data
        })
    }
    let mut child = command
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("cannot start the device test: {e}"))?;
    let (Some(stdout), Some(stderr)) = (child.stdout.take(), child.stderr.take()) else {
        return Err("cannot read from the device test".into());
    };
    let (stdout, stderr) = (read(stdout), read(stderr));
    let begin = Instant::now();
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) if begin.elapsed() < limit => std::thread::sleep(Duration::from_millis(10)),
            Ok(None) => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(format!(
                    "the graphics driver froze during the test and was stopped after {} s",
                    limit.as_secs()
                ));
            }
            Err(e) => return Err(format!("cannot wait for the device test: {e}")),
        }
    };
    Ok(Output {
        status,
        stdout: stdout.join().unwrap_or_default(),
        stderr: stderr.join().unwrap_or_default(),
    })
}

/// Gives the list of all devices, in a fixed order, to `answer`.
///
/// `answer` runs before the drivers close, because that is when a faulty one
/// crashes.
pub fn list(answer: impl FnOnce(&[Identity])) {
    let adapters = gpu::adapters();
    let list: Vec<Identity> = adapters.iter().map(identity).collect();
    answer(&list);
}

fn identity(adapter: &wgpu::Adapter) -> Identity {
    let info = adapter.get_info();
    Identity {
        kind: match info.device_type {
            wgpu::DeviceType::DiscreteGpu => "separate GPU",
            wgpu::DeviceType::IntegratedGpu => "built-in GPU",
            wgpu::DeviceType::Cpu => "software (CPU)",
            wgpu::DeviceType::VirtualGpu => "virtual GPU",
            wgpu::DeviceType::Other => "unknown",
        }
        .into(),
        backend: format!("{:?}", info.backend),
        driver: format!("{} {}", info.driver, info.driver_info)
            .trim()
            .into(),
        not_used_because: gpu::avoid_reason(info.vendor, info.backend).map(Into::into),
        name: info.name,
    }
}

/// Tests one device, counted in the order of [`list`], and gives the result
/// to `answer` before the drivers close.
pub fn probe(dir: &Path, number: usize, answer: impl FnOnce(&Device)) -> Result<(), String> {
    let adapters = gpu::adapters();
    let adapter = adapters
        .get(number)
        .ok_or_else(|| format!("there is no device {number}"))?;
    answer(&device(dir, number, adapter));
    Ok(())
}

impl Device {
    fn crashed(id: Identity, error: String) -> Self {
        let failed = || Check {
            status: "fails".into(),
            error: Some(error.clone()),
            file: None,
            milliseconds: None,
        };
        Self {
            id,
            picture: failed(),
            ray_query: failed(),
            closes_cleanly: false,
        }
    }
}

fn device(dir: &Path, number: usize, adapter: &wgpu::Adapter) -> Device {
    let file = format!("device-{number}.png");
    let picture = Check::run(Some(file.clone()), || {
        save_png(
            &dir.join(&file),
            gpu::TEST_SIZE,
            &gpu::draw_test_picture(adapter)?,
        )
    });
    let ray_query = if gpu::offers_ray_query(adapter) {
        Check::run(None, || gpu::check_ray_query(adapter))
    } else {
        Check {
            status: "not offered".into(),
            error: None,
            file: None,
            milliseconds: None,
        }
    };
    Device {
        id: identity(adapter),
        picture,
        ray_query,
        closes_cleanly: true,
    }
}

fn save_png(path: &Path, side: u32, rgba: &[u8]) -> Result<(), String> {
    let write = || -> Result<(), png::EncodingError> {
        let mut e = png::Encoder::new(std::io::BufWriter::new(fs::File::create(path)?), side, side);
        e.set_color(png::ColorType::Rgba);
        e.set_depth(png::BitDepth::Eight);
        e.set_source_srgb(png::SrgbRenderingIntent::Perceptual);
        let mut w = e.write_header()?;
        w.write_image_data(rgba)?;
        w.finish()
    };
    write().map_err(|e| format!("cannot write {}: {e}", path.display()))
}

/// Two seconds of a white bar crossing an orange picture.
fn test_clip(path: &Path) -> Result<(), String> {
    let spec = VideoSpec {
        width: 640,
        height: 360,
        fps_num: 30,
        fps_den: 1,
        quality: QUALITY,
    };
    encode_h264(path, spec, 60, &mut |n| {
        let bar = n * spec.width / 60;
        (0..spec.width * spec.height)
            .flat_map(|i| {
                if (i % spec.width).abs_diff(bar) < 8 {
                    [255; 4]
                } else {
                    [0xFF, 0x5A, 0x00, 255]
                }
            })
            .collect()
    })
}

/// Draws one rectangle on the CPU and checks its colour exactly.
fn check_2d() -> Result<(), String> {
    use vello_cpu::{Pixmap, RenderContext, Resources, color::AlphaColor, kurbo::Rect};
    let mut context = RenderContext::new(16, 16);
    context.set_paint(AlphaColor::from_rgb8(0xFF, 0x5A, 0x00));
    context.fill_rect(&Rect::new(4.0, 4.0, 12.0, 12.0));
    context.flush();
    let mut picture = Pixmap::new(16, 16);
    context.render(&mut picture, &mut Resources::new());
    let at = |x: usize, y: usize| picture.data().get(y * 16 + x).map(|p| [p.r, p.g, p.b, p.a]);
    match (at(8, 8), at(1, 1)) {
        (Some([0xFF, 0x5A, 0x00, 0xFF]), Some([0, 0, 0, 0])) => Ok(()),
        other => Err(format!("wrong colours: {other:?}")),
    }
}
