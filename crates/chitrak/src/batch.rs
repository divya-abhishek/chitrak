//! One output for every row of a table. Every row is checked before the first one is made.
use std::collections::HashMap;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use chitrak_scene::{Error, fields};
use chitrak_world::{Choice, Quality};

use crate::check::{self, Failure, MISSING_FILE, SCENE_ERROR};
use crate::render::{self, Done, Job, disk, fail};
use crate::table::{Row, Table};

const MAX_TABLE: u64 = 32 << 20;
const MAX_ROWS: usize = 10_000;
/// More mistakes than this are only counted.
const TOLD: usize = 20;

pub struct Batch<'a> {
    pub file: &'a Path,
    pub data: &'a Path,
    /// The name of each output, with columns in braces.
    pub out: Option<&'a str>,
    pub frame: Option<u32>,
    pub size: Option<&'a str>,
    pub set: &'a [(String, String)],
    pub allow: &'a [PathBuf],
    pub quality: Quality,
    pub device: &'a Choice,
    pub show: bool,
}

/// One output that is still to be made.
struct Piece {
    line: usize,
    out: PathBuf,
    set: Vec<(String, String)>,
}

/// `made` hears about each finished output: which one, of how many, and what it is.
pub fn run(b: &Batch, made: &mut dyn FnMut(usize, usize, &Done)) -> Result<Vec<Done>, Failure> {
    if check::is_json(b.file) {
        return Err(check::no_values());
    }
    let table = read(b.data)?;
    // A mistake in the scene itself is told once, not for every row.
    let base = check::open(b.file, b.set, b.allow, None)?;
    let shown = b.data.display();
    let name = match b.out {
        Some(name) => name.to_string(),
        None => {
            let stem = b.data.file_stem().unwrap_or_default().to_string_lossy();
            format!("{stem}/{{row}}.mp4")
        }
    };
    let pieces = pieces(b, &table, &name)?;

    let mut used = base.used;
    used.extend(b.data.canonicalize());
    let mut wrong = Wrong::default();
    for p in &pieces {
        match check::open(b.file, &p.set, b.allow, None) {
            Ok(open) => used.extend(open.used),
            Err(f) => {
                for e in f.errors {
                    let place = match e.line {
                        0 => String::new(),
                        n => format!(" (line {n} of the scene)"),
                    };
                    let what = format!("{shown}, line {}: {}{place}", p.line, e.message);
                    wrong.add(f.code, what, e.fix);
                }
            }
        }
    }
    wrong.end()?;
    used.sort();
    used.dedup();
    let taken = |out: &Path| {
        let full = out.canonicalize().ok()?;
        let inside = |f: &&PathBuf| **f == full || f.parent() == Some(&full);
        used.iter().find(inside)
    };
    for p in &pieces {
        if let Some(own) = taken(&p.out) {
            let file = own.file_name().unwrap_or_default().to_string_lossy();
            wrong.add(
                SCENE_ERROR,
                format!(
                    "{shown}, line {}: {file} is used by this batch and would be overwritten",
                    p.line
                ),
                "Put the outputs into a folder of their own, such as --out videos/{row}.mp4".into(),
            );
        }
    }
    wrong.end()?;

    let gpu = OnceLock::new();
    let mut done = vec![];
    for (i, p) in pieces.iter().enumerate() {
        if let Some(parent) = p.out.parent().filter(|p| !p.as_os_str().is_empty()) {
            std::fs::create_dir_all(parent).map_err(|e| disk(parent, e))?;
        }
        let one = render::run(&Job {
            file: b.file,
            out: &p.out,
            frame: b.frame,
            frames: None,
            size: b.size,
            set: &p.set,
            allow: b.allow,
            quality: b.quality,
            device: b.device,
            gpu: Some(&gpu),
            show: b.show,
            progress: None,
        })
        .map_err(|mut f| {
            for e in &mut f.errors {
                e.message = format!(
                    "{shown}, line {}: {}. {i} of {} outputs were finished before it",
                    p.line,
                    e.message,
                    pieces.len()
                );
            }
            f
        })?;
        made(i + 1, pieces.len(), &one);
        done.push(one);
    }
    Ok(done)
}

/// Mistakes in the table, collected so that they can be corrected together.
#[derive(Default)]
struct Wrong {
    code: u8,
    errors: Vec<Error>,
    more: usize,
}

impl Wrong {
    fn add(&mut self, code: u8, message: String, fix: String) {
        // A mistake in a value is reported before a missing file.
        if self.code != SCENE_ERROR {
            self.code = code;
        }
        if self.errors.len() < TOLD {
            self.errors.push(Error::new(0, message, fix));
        } else {
            self.more += 1;
        }
    }

    fn end(&mut self) -> Result<(), Failure> {
        if self.errors.is_empty() {
            return Ok(());
        }
        if self.more > 0 {
            let more = format!("and {} more mistakes", self.more);
            let fix = "Correct these first, then run it again";
            self.errors.push(Error::new(0, more, fix));
        }
        Err(Failure {
            code: self.code,
            errors: std::mem::take(&mut self.errors),
        })
    }
}

fn read(path: &Path) -> Result<Table, Failure> {
    let shown = path.display();
    let mut data = vec![];
    std::fs::File::open(path)
        .and_then(|f| f.take(MAX_TABLE + 1).read_to_end(&mut data))
        .map_err(|e| {
            let fix = "Check the name after --data";
            fail(MISSING_FILE, format!("{shown} cannot be opened: {e}"), fix)
        })?;
    if data.len() as u64 > MAX_TABLE {
        let fix = "Split it into smaller tables";
        return Err(fail(
            SCENE_ERROR,
            format!("{shown} is larger than 32 MB"),
            fix,
        ));
    }
    let text = String::from_utf8(data).map_err(|_| {
        fail(
            SCENE_ERROR,
            format!("{shown} is not a table in UTF-8"),
            "In Excel, save it as: CSV UTF-8 (comma delimited)",
        )
    })?;
    let table = Table::read(&text).map_err(|(line, what, fix)| {
        fail(SCENE_ERROR, format!("{shown}, line {line}: {what}"), fix)
    })?;
    if table.rows.is_empty() {
        let fix = "Write the names of let lines in the first row, and the values below them";
        return Err(fail(SCENE_ERROR, format!("{shown} has no rows"), fix));
    }
    if table.rows.len() > MAX_ROWS {
        return Err(fail(
            SCENE_ERROR,
            format!("{shown} has more than {MAX_ROWS} rows"),
            "Split it into smaller tables",
        ));
    }
    Ok(table)
}

fn pieces(b: &Batch, table: &Table, pattern: &str) -> Result<Vec<Piece>, Failure> {
    let shown = b.data.display();
    let mut wrong = Wrong::default();
    let parts = parts(pattern, &table.columns)?;
    // A column may also be there for the name only.
    let text = std::fs::read_to_string(b.file).unwrap_or_default();
    let known: Vec<String> = fields(&text).into_iter().map(|f| f.name).collect();
    let is_value: Vec<bool> = table.columns.iter().map(|c| known.contains(c)).collect();
    for (i, column) in table.columns.iter().enumerate() {
        let named = parts
            .iter()
            .any(|p| matches!(p, Part::Column(c) if *c == i));
        if !is_value[i] && !named {
            let fix = if known.is_empty() {
                format!("Add a line to the scene: let {column} = ...")
            } else {
                format!(
                    "Use one of: {}. Or remove the column from the table",
                    known.join(", ")
                )
            };
            let what = format!("{shown}: the scene has no let line for the column {column}");
            wrong.add(SCENE_ERROR, what, fix);
        }
    }
    wrong.end()?;

    let mut made: Vec<Piece> = vec![];
    let mut names: HashMap<String, usize> = HashMap::new();
    let digits = table.rows.len().to_string().len();
    for (i, row) in table.rows.iter().enumerate() {
        let out = match name(&parts, row, i + 1, digits) {
            Ok(out) => out,
            Err(column) => {
                wrong.add(
                    SCENE_ERROR,
                    format!(
                        "{shown}, line {}: {} is empty, but the output is named after it",
                        row.line, table.columns[column]
                    ),
                    "Fill it in, or use {row} in --out for a number".into(),
                );
                continue;
            }
        };
        // Windows takes A.mp4 and a.mp4 for the same file.
        if let Some(first) = names.insert(out.to_lowercase(), row.line) {
            wrong.add(
                SCENE_ERROR,
                format!(
                    "{shown}, line {}: its output {out} is the same as that of line {first}",
                    row.line
                ),
                "Add {row} to the name after --out, such as \"{row} {name}.mp4\"".into(),
            );
        }
        let cells = table.columns.iter().zip(&row.cells).zip(&is_value);
        let mut set: Vec<(String, String)> = cells
            .filter(|((_, cell), is_value)| **is_value && !cell.is_empty())
            .map(|((column, cell), _)| (column.clone(), cell.clone()))
            .collect();
        for one in b.set {
            if !set.iter().any(|(n, _)| *n == one.0) {
                set.push(one.clone());
            }
        }
        made.push(Piece {
            line: row.line,
            out: out.into(),
            set,
        });
    }
    wrong.end()?;
    Ok(made)
}

/// A piece of the pattern for output names.
#[derive(Debug, PartialEq)]
enum Part {
    Text(String),
    Column(usize),
    /// The number of the row.
    Row,
}

fn parts(pattern: &str, columns: &[String]) -> Result<Vec<Part>, Failure> {
    let (mut parts, mut rest) = (vec![], pattern);
    while let Some((before, after)) = rest.split_once('{') {
        let Some((name, after)) = after.split_once('}') else {
            let fix = "Write columns like this: --out \"videos/{name}.mp4\"";
            return Err(fail(
                SCENE_ERROR,
                format!("a }} is missing in {pattern}"),
                fix,
            ));
        };
        parts.push(Part::Text(before.into()));
        parts.push(match columns.iter().position(|c| c == name) {
            Some(i) => Part::Column(i),
            None if name == "row" => Part::Row,
            None => {
                return Err(fail(
                    SCENE_ERROR,
                    format!("the table has no column {name} for the name of the output"),
                    format!("Use one of: {}, row", columns.join(", ")),
                ));
            }
        });
        rest = after;
    }
    parts.push(Part::Text(rest.into()));
    if !parts.iter().any(|p| !matches!(p, Part::Text(_))) {
        return Err(fail(
            SCENE_ERROR,
            format!("every row would be written to {pattern}"),
            "Put a column or {row} into the name, such as --out \"videos/{row}.mp4\"",
        ));
    }
    Ok(parts)
}

/// The name for one row, or the column that is empty.
fn name(parts: &[Part], row: &Row, number: usize, digits: usize) -> Result<String, usize> {
    let mut out = String::new();
    for p in parts {
        match p {
            Part::Text(t) => out += t,
            Part::Row => out += &format!("{number:0digits$}"),
            Part::Column(c) if row.cells[*c].is_empty() => return Err(*c),
            Part::Column(c) => out += &safe(&row.cells[*c]),
        }
    }
    Ok(out)
}

/// A cell as part of a file name. It can never lead to another folder.
pub(crate) fn safe(cell: &str) -> String {
    let bad = |c: char| c.is_control() || "<>:\"/\\|?*".contains(c);
    let mut name: String = cell
        .chars()
        .map(|c| if bad(c) { '-' } else { c })
        .take(100)
        .collect();
    // Windows keeps these names for devices, and drops dots and spaces at the end.
    let stem = name.split('.').next().unwrap_or("").trim().to_uppercase();
    let numbered = |s: &str| {
        let number = stem.strip_prefix(s);
        number.is_some_and(|n| n.chars().count() == 1 && n != "0")
    };
    let device = ["CON", "PRN", "AUX", "NUL"].contains(&stem.as_str());
    if name.ends_with(['.', ' ']) || device || numbered("COM") || numbered("LPT") {
        name.push('-');
    }
    name
}
