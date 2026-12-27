#![forbid(unsafe_code)]

use chitrak::{APP, doctor};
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
    /// Used by `doctor`: test one device, or list the devices
    #[command(hide = true)]
    Probe {
        device: Option<usize>,
        #[arg(long)]
        out: PathBuf,
    },
}

fn main() -> ExitCode {
    match Cli::parse().command {
        Command::Doctor { out, json } => doctor(&out, json),
        Command::Probe { device, out } => probe(device, &out),
    }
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
