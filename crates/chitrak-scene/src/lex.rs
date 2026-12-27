//! Splits one line into words, numbers, texts and colours.
use crate::value::{Color, Length, Time, quoted};

#[derive(Debug, Clone, PartialEq)]
pub enum Token {
    Word(String),
    Text(String),
    Number(f64, Unit),
    Time(Time),
    Dims([Length; 2]),
    Solid([f64; 3]),
    Color(Color),
    Mark(char),
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Unit {
    None,
    Px,
    Percent,
    Deg,
}

impl std::fmt::Display for Token {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        match self {
            Token::Word(w) => f.write_str(w),
            Token::Text(t) => f.write_str(&quoted(t)),
            Token::Number(n, u) => write!(f, "{n}{}", ["", "px", "%", "deg"][*u as usize]),
            Token::Time(t) => write!(f, "{t}"),
            Token::Dims([w, h]) => write!(f, "{w}x{h}"),
            Token::Solid([x, y, z]) => write!(f, "{x}x{y}x{z}"),
            Token::Color(c) => write!(f, "{c}"),
            Token::Mark(c) => write!(f, "{c}"),
        }
    }
}

/// What is wrong and how to fix it.
pub type Problem = (String, String);

pub fn lex(line: &str) -> Result<Vec<Token>, Problem> {
    let mut tokens = vec![];
    let mut rest = line.trim_start();
    while let Some(c) = rest.chars().next() {
        if rest.starts_with("//") {
            break;
        }
        let (token, after) = match c {
            '"' => text(rest)?,
            '#' => {
                let end = rest[1..]
                    .find(|c: char| !c.is_ascii_alphanumeric())
                    .map_or(rest.len(), |i| i + 1);
                let color = Color::parse(&rest[..end]).ok_or_else(|| (format!("{} is not a colour", &rest[..end]), "Write a colour as #RRGGBB, or #RRGGBBAA to make it see-through, such as #FF5A00".to_string()))?;
                (Token::Color(color), &rest[end..])
            }
            '0'..='9' | '-' => number(rest)?,
            ',' | ':' | '=' | '/' => (Token::Mark(c), &rest[1..]),
            c if c.is_alphabetic() => {
                let end = rest
                    .find(|c: char| !c.is_alphanumeric() && c != '-' && c != '_')
                    .unwrap_or(rest.len());
                (Token::Word(rest[..end].to_string()), &rest[end..])
            }
            c => {
                return Err((
                    format!("the sign {c:?} means nothing here"),
                    "Remove it, or put it inside \"quotes\" if it is part of a text".into(),
                ));
            }
        };
        tokens.push(token);
        rest = after.trim_start();
    }
    Ok(tokens)
}

fn text(rest: &str) -> Result<(Token, &str), Problem> {
    let (mut out, mut chars) = (String::new(), rest.char_indices().skip(1));
    while let Some((i, c)) = chars.next() {
        match c {
            '"' => return Ok((Token::Text(out), &rest[i + 1..])),
            '\\' => match chars.next() {
                Some((_, 'n')) => out.push('\n'),
                Some((_, c @ ('"' | '\\'))) => out.push(c),
                Some((_, c)) => return Err((format!("\\{c} means nothing in a text"), "Write \\n for a new line, \\\" for a quote and \\\\ for a backslash. In file paths, use / between folders".into())),
                None => break,
            },
            c => out.push(c),
        }
    }
    Err((
        "a text has no closing quote".into(),
        "Add \" at the end of the text".into(),
    ))
}

/// Digits with an optional minus and decimals, and what follows them.
fn digits(s: &str) -> Option<(&str, &str)> {
    let run = |s: &str| s.bytes().take_while(u8::is_ascii_digit).count();
    let start = usize::from(s.starts_with('-'));
    let mut end = start + run(&s[start..]);
    if end == start {
        return None;
    }
    if s[end..].starts_with('.') {
        let decimals = run(&s[end + 1..]);
        end += if decimals > 0 { 1 + decimals } else { 0 };
    }
    Some(s.split_at(end))
}

fn value(s: &str) -> Result<f64, Problem> {
    let n: f64 = s.parse().unwrap_or(f64::INFINITY);
    if n.abs() > 1e6 {
        Err((
            format!("{s} is too large"),
            "Use a number up to 1000000".into(),
        ))
    } else {
        Ok(n)
    }
}

fn number(rest: &str) -> Result<(Token, &str), Problem> {
    let whole = &rest[..rest
        .find(|c: char| c.is_whitespace() || c == ',')
        .unwrap_or(rest.len())];
    let unreadable = || {
        (
            format!("{whole} is not a number"),
            "Write numbers like 12, 0.5, 50% or 2s".to_string(),
        )
    };
    let (first, after) = digits(rest).ok_or_else(unreadable)?;
    let n = value(first)?;
    let percent = |s: &'_ str| s.starts_with('%');
    let (left, tail) = (
        Length {
            value: n,
            percent: percent(after),
        },
        after.strip_prefix('%').unwrap_or(after),
    );
    if let Some((second, after)) = tail.strip_prefix('x').and_then(digits) {
        let right = Length {
            value: value(second)?,
            percent: percent(after),
        };
        if let Some((third, end)) = after.strip_prefix('x').and_then(digits)
            && !left.percent
            && !end.starts_with(|c: char| c.is_alphanumeric() || c == '.' || c == '%')
        {
            let sides = [left.value, right.value, value(third)?];
            return Ok((Token::Solid(sides), end));
        }
        let after = after.strip_prefix('%').unwrap_or(after);
        return if after.starts_with(|c: char| c.is_alphanumeric() || c == '.') {
            Err(unreadable())
        } else {
            Ok((Token::Dims([left, right]), after))
        };
    }
    let end = after
        .find(|c: char| !c.is_alphanumeric() && c != '%' && c != '.')
        .unwrap_or(after.len());
    let token = match &after[..end] {
        "" => Token::Number(n, Unit::None),
        "px" => Token::Number(n, Unit::Px),
        "%" => Token::Number(n, Unit::Percent),
        "deg" => Token::Number(n, Unit::Deg),
        "s" => Token::Time(Time::parse(first).ok_or_else(|| {
            (
                format!("{whole} is not a usable time"),
                "Write seconds from 0s, with at most 6 decimals, such as 1.25s".to_string(),
            )
        })?),
        _ => return Err(unreadable()),
    };
    Ok((token, &after[end..]))
}
