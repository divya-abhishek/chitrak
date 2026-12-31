#![forbid(unsafe_code)]

use chitrak::{APP, check, doctor, render};
use clap::{Parser, Subcommand};
use std::{
    path::{Path, PathBuf},
    process::ExitCode,
};

#[derive(Parser)]
#[command(name = APP, version, about = "Turns scene files into images and video")]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// List GPUs, features and encoders, and draw a test picture on each GPU
    Doctor {
        /// Folder for the report, pictures and test clip
        #[arg(long, default_value = "doctor-report")]
        out: PathBuf,
        /// Print the report as JSON
        #[arg(long)]
        json: bool,
    },
    /// Turn a scene into a video, a picture or a folder of pictures
    Render {
        file: PathBuf,
        /// What to make: name.mp4 for video, name.png for one picture, or a
        /// folder for numbered PNG pictures, which can be transparent
        #[arg(short, long)]
        out: PathBuf,
        /// Only this frame. The first frame is 0
        #[arg(long, conflicts_with = "frames")]
        frame: Option<u32>,
        /// Only these frames, as first-last
        #[arg(long)]
        frames: Option<String>,
        /// Make it larger or smaller, such as 1280x720
        #[arg(long)]
        size: Option<String>,
        /// How smooth 3D looks: draft is quick and grainy
        #[arg(long, value_enum, default_value = "final")]
        quality: Quality,
        /// What draws 3D: auto, cpu, or part of a graphics card's name
        #[arg(long, default_value = "auto")]
        device: String,
        /// Replace the value of a `let` line, as name=value
        #[arg(long, value_parser = name_value)]
        set: Vec<(String, String)>,
        /// Another folder the scene may read files from
        #[arg(long)]
        allow_dir: Vec<PathBuf>,
        /// Print the result as JSON
        #[arg(long)]
        json: bool,
    },
    /// Find mistakes in a scene without drawing it
    Check {
        file: PathBuf,
        /// Replace the value of a `let` line, as name=value
        #[arg(long, value_parser = name_value)]
        set: Vec<(String, String)>,
        /// Another folder the scene may read files from
        #[arg(long)]
        allow_dir: Vec<PathBuf>,
        /// Print the result as JSON
        #[arg(long)]
        json: bool,
    },
    /// Print the scene language on one page
    Reference,
    /// Used by `doctor`: test one device, or list the devices
    #[command(hide = true)]
    Probe {
        device: Option<usize>,
        #[arg(long)]
        out: PathBuf,
    },
}

#[derive(Clone, Copy, clap::ValueEnum)]
enum Quality {
    Draft,
    Final,
}

fn main() -> ExitCode {
    match Cli::parse().command {
        Command::Doctor { out, json } => doctor(&out, json),
        Command::Render {
            file,
            out,
            frame,
            frames,
            size,
            quality,
            device,
            set,
            allow_dir,
            json,
        } => render(
            &render::Job {
                file: &file,
                out: &out,
                frame,
                frames: frames.as_deref(),
                size: size.as_deref(),
                set: &set,
                allow: &allow_dir,
                quality: match quality {
                    Quality::Draft => chitrak_world::Quality::Draft,
                    Quality::Final => chitrak_world::Quality::Final,
                },
                device: &match device.as_str() {
                    "auto" => chitrak_world::Choice::Auto,
                    "cpu" => chitrak_world::Choice::Cpu,
                    _ => chitrak_world::Choice::Named(device),
                },
                show: !json,
            },
            json,
        ),
        Command::Check {
            file,
            set,
            allow_dir,
            json,
        } => check(&file, &set, &allow_dir, json),
        Command::Reference => {
            print!("{}", include_str!("../../../docs/language.md"));
            print!("\n{}", include_str!("../../../docs/language-3d.md"));
            ExitCode::SUCCESS
        }
        Command::Probe { device, out } => probe(device, &out),
    }
}

fn name_value(s: &str) -> Result<(String, String), String> {
    let (name, value) = s.split_once('=').ok_or("write it as name=value")?;
    Ok((name.trim().to_string(), value.to_string()))
}

fn check(file: &Path, set: &[(String, String)], allow: &[PathBuf], json: bool) -> ExitCode {
    match check::open(file, set, allow, None) {
        Ok(_) if json => print_json(&serde_json::json!({ "ok": true, "file": file, "errors": [] })),
        Ok(open) => {
            for note in open.stage.iter().flat_map(|s| s.notes()) {
                println!("note: {note}");
            }
            println!("{}: no mistakes found", file.display());
        }
        Err(f) => return failed(file, &f, json),
    }
    ExitCode::SUCCESS
}

fn render(job: &render::Job, json: bool) -> ExitCode {
    match render::run(job) {
        Ok(done) if json => print_json(&done),
        Ok(done) => {
            for note in &done.notes {
                println!("note: {note}");
            }
            let s = if done.frames == 1 { "" } else { "s" };
            println!(
                "{}: {} frame{s}, {}x{}, made in {:.1} s",
                done.output.display(),
                done.frames,
                done.size[0],
                done.size[1],
                done.seconds
            );
        }
        Err(f) => return failed(job.file, &f, json),
    }
    ExitCode::SUCCESS
}

/// Prints what went wrong and how to fix it.
fn failed(file: &Path, failure: &check::Failure, json: bool) -> ExitCode {
    if json {
        print_json(&serde_json::json!({ "ok": false, "file": file, "errors": failure.errors }));
        return ExitCode::from(failure.code);
    }
    for e in &failure.errors {
        // Line 0 means the mistake is not in the scene's text.
        let place = if e.line > 0 {
            format!("{}:{}:", file.display(), e.line)
        } else {
            "error:".to_string()
        };
        eprintln!("{place} {}\n    fix: {}", e.message, e.fix);
    }
    ExitCode::from(failure.code)
}

fn print_json(value: &impl serde::Serialize) {
    match serde_json::to_string(value) {
        Ok(text) => println!("{text}"),
        Err(e) => eprintln!("error: {e}"),
    }
}

fn probe(device: Option<usize>, out: &Path) -> ExitCode {
    let done = match device {
        None => {
            doctor::list(|list| print_json(&list));
            Ok(())
        }
        Some(n) => doctor::probe(out, n, print_json),
    };
    match done {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("error: {e}");
            ExitCode::FAILURE
        }
    }
}

fn doctor(out: &Path, json: bool) -> ExitCode {
    let report = std::env::current_exe()
        .map_err(|e| format!("cannot find this program's own file: {e}"))
        .and_then(|program| doctor::run(&program, out));
    let report = match report {
        Ok(r) => r,
        Err(e) => {
            eprintln!("error: {e}");
            return ExitCode::FAILURE;
        }
    };
    if json {
        match serde_json::to_string_pretty(&report) {
            Ok(text) => println!("{text}"),
            Err(e) => eprintln!("error: {e}"),
        }
    } else {
        let show = |label: &str, c: &doctor::Check| {
            let time = c
                .milliseconds
                .map(|m| format!(" ({m} ms)"))
                .unwrap_or_default();
            let why = c
                .error
                .as_ref()
                .map(|e| format!(": {e}"))
                .unwrap_or_default();
            println!("  {label:<13}{}{time}{why}", c.status);
        };
        for d in &report.devices {
            println!(
                "{} [{}, {}]\n  driver       {}",
                d.id.name, d.id.kind, d.id.backend, d.id.driver
            );
            if let Some(why) = &d.id.not_used_because {
                println!("  not used     {why}");
            }
            show("test picture", &d.picture);
            show("ray query", &d.ray_query);
            if !d.closes_cleanly {
                println!("  warning      this driver crashed: look for a driver update");
            }
        }
        println!("This computer");
        show("2D renderer", &report.renderer_2d);
        show("H.264 video", &report.h264_encoder);
        println!("\nReport saved in {}", out.display());
    }
    if report
        .devices
        .iter()
        .any(|d| d.id.not_used_because.is_none() && d.picture.status == "works")
    {
        ExitCode::SUCCESS
    } else {
        eprintln!(
            "error: no GPU or software driver could draw. Update your graphics driver, then run `{APP} doctor` again."
        );
        ExitCode::from(4)
    }
}
