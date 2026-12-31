//! Reads tables as Excel and Google Sheets save them: CSV with commas, semicolons or tabs.

/// The line of a mistake, what is wrong, and how to fix it.
type Problem = (usize, String, String);

#[derive(Debug, PartialEq)]
pub struct Table {
    pub columns: Vec<String>,
    pub rows: Vec<Row>,
}

#[derive(Debug, PartialEq)]
pub struct Row {
    /// Where it starts in the file, from 1.
    pub line: usize,
    /// One for each column, without spaces around it.
    pub cells: Vec<String>,
}

impl Table {
    pub fn read(text: &str) -> Result<Table, Problem> {
        let text = text.trim_start_matches('\u{feff}');
        let mut rows = rows(text, separator(text))?.into_iter();
        let head = rows.next();
        let columns = head.map_or(vec![], |r| r.cells);
        for (i, c) in columns.iter().enumerate() {
            if c.is_empty() {
                let what = format!("column {} has no name", i + 1);
                let fix = "Write the name of a let line above it, or remove the column";
                return Err((1, what, fix.into()));
            }
            if columns[..i].contains(c) {
                let what = format!("the column {c} is there twice");
                return Err((1, what, "Remove one of them".into()));
            }
        }
        let rows: Vec<Row> = rows.collect();
        if let Some(r) = rows.iter().find(|r| r.cells.len() != columns.len()) {
            let (n, m) = (r.cells.len(), columns.len());
            return Err((
                r.line,
                format!("this row has {n} cells, but the table has {m} columns"),
                "Put text that contains the separator between quotes: \"Rao, Asha\"".into(),
            ));
        }
        Ok(Table { columns, rows })
    }
}

/// Excel uses a semicolon where the comma is part of numbers.
fn separator(text: &str) -> char {
    let (mut quoted, mut counts) = (false, [0; 3]);
    let marks = [',', ';', '\t'];
    for c in text.chars() {
        match c {
            '"' => quoted = !quoted,
            '\n' if !quoted => break,
            _ if quoted => {}
            _ => {
                if let Some(i) = marks.iter().position(|m| *m == c) {
                    counts[i] += 1;
                }
            }
        }
    }
    let most = counts.into_iter().max().unwrap_or(0);
    marks[counts.iter().position(|n| *n == most).unwrap_or(0)]
}

/// All rows with something in them.
fn rows(text: &str, separator: char) -> Result<Vec<Row>, Problem> {
    let (mut rows, mut cells, mut cell) = (vec![], vec![], String::new());
    let (mut line, mut start) = (1, 1);
    // Where the open quote is.
    let mut quoted = None;
    let mut letters = text.chars().peekable();
    let mut end = |cells: &mut Vec<String>, cell: &mut String, line| {
        cells.push(std::mem::take(cell).trim().to_string());
        let cells = std::mem::take(cells);
        if cells.iter().any(|c| !c.is_empty()) {
            rows.push(Row { line, cells });
        }
    };
    while let Some(c) = letters.next() {
        if c == '\n' {
            line += 1;
        }
        match c {
            '"' if quoted.is_some() && letters.peek() == Some(&'"') => {
                letters.next();
                cell.push('"');
            }
            '"' if quoted.is_some() => quoted = None,
            '\r' if letters.peek() == Some(&'\n') => {}
            c if quoted.is_some() => cell.push(c),
            '"' if cell.trim().is_empty() => {
                cell.clear();
                quoted = Some(line);
            }
            '\n' => {
                end(&mut cells, &mut cell, start);
                start = line;
            }
            c if c == separator => cells.push(std::mem::take(&mut cell).trim().to_string()),
            c => cell.push(c),
        }
    }
    if let Some(line) = quoted {
        let fix = "Put a second quote at the end of the text";
        return Err((
            line,
            "a quote is opened here and never closed".into(),
            fix.into(),
        ));
    }
    end(&mut cells, &mut cell, start);
    Ok(rows)
}
