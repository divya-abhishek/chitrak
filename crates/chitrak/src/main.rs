#![forbid(unsafe_code)]

use chitrak::{APP, batch, check, device_report, doctor, inspect, mcp, render, site, templates};
use clap::{Parser, Subcommand};
use std::{
    io::IsTerminal,
    path::{Path, PathBuf},
    process::ExitCode,
};

#[derive(Parser)]
#[command(name = APP, version, about = "Turns scene files into images and video")]
struct Cli {
    #[command(subcommand)]
    command: Option<Command>,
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
    /// Test this PC and write one page about it, to pass on
    ///
    /// Draws pictures on every graphics card, makes short videos, and compares the
    /// pictures with built-in ones. The page names no person, folder or file.
    Report {
        /// The page to write
        #[arg(short, long, default_value = "chitrak-report.html")]
        out: PathBuf,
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
    /// Make one video or picture for every row of a table
    ///
    /// The first row of the table names `let` lines of the scene. An empty cell
    /// keeps the value of the scene. All rows are checked before the first one is made.
    Batch {
        file: PathBuf,
        /// The table, saved as CSV UTF-8
        #[arg(long)]
        data: PathBuf,
        /// The name of each output, with columns in braces: "videos/{name}.mp4".
        /// {row} is the number of the row. Without it: a folder named after the table
        #[arg(short, long)]
        out: Option<String>,
        /// Only this frame. The first frame is 0
        #[arg(long)]
        frame: Option<u32>,
        /// Make them larger or smaller, such as 1280x720
        #[arg(long)]
        size: Option<String>,
        /// How smooth 3D looks: draft is quick and grainy
        #[arg(long, value_enum, default_value = "final")]
        quality: Quality,
        /// What draws 3D: auto, cpu, or part of a graphics card's name
        #[arg(long, default_value = "auto")]
        device: String,
        /// A value for all rows that have none of their own, as name=value
        #[arg(long, value_parser = name_value)]
        set: Vec<(String, String)>,
        /// Another folder the scene may read files from
        #[arg(long)]
        allow_dir: Vec<PathBuf>,
        /// Print the result as JSON
        #[arg(long)]
        json: bool,
    },
    /// Open the start page: choose a template, fill it in, and make a video
    Start {
        /// Where projects are kept. Without it: a folder chitrak in your videos
        #[arg(long)]
        folder: Option<PathBuf>,
        #[command(flatten)]
        page: Page,
    },
    /// Show a scene on a local page that plays it and follows every change
    Preview {
        file: PathBuf,
        /// Another folder the scene may read files from
        #[arg(long)]
        allow_dir: Vec<PathBuf>,
        #[command(flatten)]
        page: Page,
    },
    /// Copy a starter project into a new folder
    New {
        /// title-card, name-tag, logo-reveal, photo-story, product-spin or phone-offer
        template: String,
        /// The new folder. Without it: the template's name
        folder: Option<PathBuf>,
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
    /// List what is in a scene, a model or a drawing: sizes, materials, clips, fonts
    Inspect {
        file: PathBuf,
        /// Another folder the scene may read files from
        #[arg(long)]
        allow_dir: Vec<PathBuf>,
        /// Print the result as JSON
        #[arg(long)]
        json: bool,
    },
    /// Let an AI assistant write and render scenes in one folder (MCP server)
    Mcp {
        /// The only folder it may read and write
        #[arg(long)]
        root: PathBuf,
        /// What draws 3D: auto, cpu, or part of a graphics card's name
        #[arg(long, default_value = "auto")]
        device: String,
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

#[derive(clap::Args)]
struct Page {
    /// What draws 3D: auto, cpu, or part of a graphics card's name
    #[arg(long, default_value = "auto")]
    device: String,
    /// Print the address and leave the browser closed
    #[arg(long)]
    no_open: bool,
}

impl Page {
    fn options(self, allow: Vec<PathBuf>) -> site::Options {
        site::Options {
            allow,
            device: device(&self.device),
            browser: !self.no_open,
        }
    }
}

fn device(name: &str) -> chitrak_world::Choice {
    match name {
        "auto" => chitrak_world::Choice::Auto,
        "cpu" => chitrak_world::Choice::Cpu,
        _ => chitrak_world::Choice::Named(name.into()),
    }
}

#[derive(Clone, Copy, clap::ValueEnum)]
enum Quality {
    Draft,
    Final,
}

impl From<Quality> for chitrak_world::Quality {
    fn from(q: Quality) -> Self {
        match q {
            Quality::Draft => chitrak_world::Quality::Draft,
            Quality::Final => chitrak_world::Quality::Final,
        }
    }
}

fn main() -> ExitCode {
    let cli = Cli::try_parse().unwrap_or_else(|e| {
        // Programs that asked for JSON get it for wrong arguments too.
        if e.use_stderr() && std::env::args().any(|a| a == "--json") {
            let said = e.to_string();
            let mut lines = said.lines().map(str::trim).filter(|l| !l.is_empty());
            let first = lines.next().unwrap_or("").trim_start_matches("error: ");
            let fix = format!("Run {APP} --help to see how it is used");
            let errors = [chitrak_scene::Error::new(0, first, fix)];
            print_json(&serde_json::json!({ "ok": false, "errors": errors }));
            std::process::exit(e.exit_code());
        }
        e.exit()
    });
    let Some(command) = cli.command else {
        let page = Page {
            device: "auto".into(),
            no_open: false,
        };
        let done = start(None, page);
        if done != ExitCode::SUCCESS && std::io::stdin().is_terminal() {
            // After a double-click the window would close before anybody has read it.
            eprintln!("Press Enter to close.");
            let _ = std::io::stdin().read_line(&mut String::new());
        }
        return done;
    };
    match command {
        Command::Start { folder, page } => start(folder, page),
        Command::Preview {
            file,
            allow_dir,
            page,
        } => ended(&file, site::preview(&file, page.options(allow_dir))),
        Command::New { template, folder } => {
            let folder = folder.unwrap_or_else(|| PathBuf::from(&template));
            let made = templates::find(&template).and_then(|t| t.copy(&folder));
            if made.is_ok() {
                let scene = folder.join(templates::SCENE);
                println!("{} is ready. See it with:", scene.display());
                println!("{APP} preview \"{}\"", scene.display());
            }
            ended(&folder, made)
        }
        Command::Doctor { out, json } => doctor(&out, json),
        Command::Report { out } => {
            println!("This takes a few minutes. Close games first, and plug a laptop in.");
            match device_report::run(&out, &mut |doing| println!("{doing}...")) {
                Ok(passed) => {
                    let result = if passed {
                        "All tests passed"
                    } else {
                        "Some tests failed"
                    };
                    println!("{result}. The report is {}", out.display());
                    ExitCode::from(if passed { 0 } else { 4 })
                }
                Err(f) => failed(&out, &f, false),
            }
        }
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
                quality: quality.into(),
                device: &self::device(&device),
                gpu: None,
                show: !json,
                progress: None,
            },
            json,
        ),
        Command::Batch {
            file,
            data,
            out,
            frame,
            size,
            quality,
            device,
            set,
            allow_dir,
            json,
        } => {
            let device = self::device(&device);
            let batch = batch::Batch {
                file: &file,
                data: &data,
                out: out.as_deref(),
                frame,
                size: size.as_deref(),
                set: &set,
                allow: &allow_dir,
                quality: quality.into(),
                device: &device,
                show: !json,
            };
            let mut told = std::collections::HashSet::new();
            let made = batch::run(&batch, &mut |n, of, done| {
                if json {
                    return;
                }
                for note in &done.notes {
                    if told.insert(note.clone()) {
                        println!("note: {note}");
                    }
                }
                let (name, time) = (done.output.display(), done.seconds);
                println!("{n} of {of}: {name}, made in {time:.1} s");
            });
            match made {
                Ok(all) if json => {
                    print_json(&serde_json::json!({ "ok": true, "outputs": all }));
                    ExitCode::SUCCESS
                }
                Ok(_) => ExitCode::SUCCESS,
                Err(f) => failed(&file, &f, json),
            }
        }
        Command::Check {
            file,
            set,
            allow_dir,
            json,
        } => check(&file, &set, &allow_dir, json),
        Command::Inspect {
            file,
            allow_dir,
            json,
        } => match inspect::run(&file, &allow_dir) {
            Ok(facts) => {
                if json {
                    print_json(&facts);
                } else {
                    print!("{facts}");
                }
                ExitCode::SUCCESS
            }
            Err(f) => failed(&file, &f, json),
        },
        Command::Mcp { root, device } => ended(&root, mcp::run(&root, self::device(&device))),
        Command::Reference => {
            print!("{}", include_str!("../../../docs/language.md"));
            print!("\n{}", include_str!("../../../docs/language-3d.md"));
            ExitCode::SUCCESS
        }
        Command::Probe { device, out } => probe(device, &out),
    }
}

fn ended(file: &Path, result: Result<(), check::Failure>) -> ExitCode {
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(f) => failed(file, &f, false),
    }
}

fn start(folder: Option<PathBuf>, page: Page) -> ExitCode {
    let home = std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" });
    let videos = home.map(|h| PathBuf::from(h).join("Videos").join(APP));
    let Some(folder) = folder.or(videos) else {
        eprintln!("error: your own folder was not found\n    fix: Choose one with --folder");
        return ExitCode::FAILURE;
    };
    ended(&folder, site::start(&folder, page.options(vec![])))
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
