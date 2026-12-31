//! The `let` lines of a scene as fields, for people who fill in a form instead of editing text.
use std::collections::HashMap;

use crate::lex::{Token, lex};
use crate::{Error, value::quoted};

#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct Field {
    pub name: String,
    /// The name as words: `head-line` becomes `Head line`.
    pub label: String,
    /// The comment on the line above.
    pub help: String,
    /// `text`, `color`, `value`, or the kind of file: `image`, `model` or `font`.
    pub kind: &'static str,
    pub value: String,
}

/// The name and value of a `let` line.
fn read(line: &str) -> Option<(String, Token)> {
    if !line.starts_with("let") {
        return None;
    }
    let mut tokens = lex(line).ok()?.into_iter();
    match (tokens.next()?, tokens.next()?, tokens.next()?) {
        (Token::Word(a), Token::Word(name), Token::Mark('=')) if a == "let" => {
            Some((name, tokens.next()?))
        }
        _ => None,
    }
}

/// Which kind of file the name stands for, by the word before it: `image photo`.
fn files(text: &str) -> HashMap<String, &'static str> {
    let mut found = HashMap::new();
    for line in text.lines() {
        let tokens = lex(line).unwrap_or_default();
        for pair in tokens.windows(2) {
            if let [Token::Word(before), Token::Word(name)] = pair
                && let Some(kind) = ["image", "model", "font"].into_iter().find(|k| k == before)
            {
                found.insert(name.clone(), kind);
            }
        }
    }
    found
}

fn kind(value: &Token, file: Option<&&'static str>) -> &'static str {
    match value {
        Token::Text(_) => file.unwrap_or(&"text"),
        Token::Color(_) => "color",
        _ => "value",
    }
}

/// The fields of a scene, in the order of its lines.
pub fn fields(text: &str) -> Vec<Field> {
    let (mut all, mut above) = (vec![], "");
    let files = files(text);
    for line in text.trim_start_matches('\u{feff}').lines() {
        if let Some((name, value)) = read(line) {
            let words = name.replace(['-', '_'], " ");
            let mut letters = words.chars();
            let first = letters.next().into_iter().flat_map(char::to_uppercase);
            all.push(Field {
                label: first.chain(letters.clone()).collect(),
                help: above.strip_prefix("//").unwrap_or("").trim().into(),
                kind: kind(&value, files.get(&name)),
                value: match value {
                    Token::Text(t) => t,
                    other => other.to_string(),
                },
                name,
            });
        }
        above = line;
    }
    all
}

/// The scene text with new values in its `let` lines. All else stays as it is.
pub fn fill(text: &str, set: &[(String, String)]) -> Result<String, Error> {
    let mut lines: Vec<String> = text.split_inclusive('\n').map(str::to_string).collect();
    for (name, new) in set {
        let found = lines.iter_mut().find_map(|line| {
            let (n, old) = read(line.trim_start_matches('\u{feff}'))?;
            (n == *name).then_some((line, old))
        });
        let Some((line, old)) = found else {
            return Err(Error::new(
                0,
                format!("the scene has no let line for {name}"),
                "Use the name of a let line in the scene",
            ));
        };
        let value = if let Token::Text(_) = old {
            quoted(new)
        } else {
            let same = |t: &Vec<Token>| {
                t.len() == 1 && std::mem::discriminant(&t[0]) == std::mem::discriminant(&old)
            };
            let Some(read) = lex(new).ok().filter(same) else {
                return Err(Error::new(
                    0,
                    format!("{name} cannot be set to {new}"),
                    format!("Use the same kind of value as before, such as {old}"),
                ));
            };
            read[0].to_string()
        };
        let body = line.trim_end_matches(['\n', '\r']);
        let end = &line[body.len()..];
        let start = body.find('=').map_or(body.len(), |i| i + 1);
        // A comment after the value starts where the text before it is complete.
        let rest = &body[start..];
        let comment = rest
            .match_indices("//")
            .map(|(i, _)| i)
            .find(|i| lex(&rest[..*i]).is_ok())
            .map_or(String::new(), |i| format!(" {}", &rest[i..]));
        *line = format!("{} {value}{comment}{end}", &body[..start]);
    }
    Ok(lines.concat())
}
