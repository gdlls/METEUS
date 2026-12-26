//! Lightweight offline indented-YAML subset parser for BedWars `content/bedwars/data/*.yml`.

use anyhow::{Result, bail};
use serde_json::{Map, Number, Value};

#[derive(Clone, Debug)]
struct Line<'a> {
    num: usize,
    indent: usize,
    text: &'a str,
}

/// Parses the BedWars configuration/arena YAML subset into [`serde_json::Value`].
pub fn parse_yaml(input: &str) -> Result<Value> {
    let mut lines = Vec::new();
    for (idx, raw) in input.lines().enumerate() {
        let stripped = raw.trim_end_matches('\r');
        let no_comment = strip_comment(stripped);
        let trimmed = no_comment.trim_end();
        if trimmed.trim().is_empty() {
            continue;
        }
        let indent = trimmed.bytes().take_while(|b| *b == b' ').count();
        let text = &trimmed[indent..];
        lines.push(Line {
            num: idx + 1,
            indent,
            text,
        });
    }
    if lines.is_empty() {
        return Ok(Value::Object(Map::new()));
    }
    let mut pos = 0;
    parse_node(&lines, &mut pos, lines[0].indent)
}

fn strip_comment(line: &str) -> &str {
    let bytes = line.as_bytes();
    let mut in_single = false;
    let mut in_double = false;
    let mut escape = false;
    for (i, &b) in bytes.iter().enumerate() {
        if in_double {
            if escape {
                escape = false;
            } else if b == b'\\' {
                escape = true;
            } else if b == b'"' {
                in_double = false;
            }
            continue;
        }
        if in_single {
            if b == b'\'' {
                in_single = false;
            }
            continue;
        }
        match b {
            b'"' => in_double = true,
            b'\'' => in_single = true,
            b'#' if i == 0 || bytes[i - 1].is_ascii_whitespace() => return &line[..i],
            _ => {}
        }
    }
    line
}

fn is_seq_item(text: &str) -> bool {
    text == "-" || text.starts_with("- ")
}

fn parse_node(lines: &[Line<'_>], pos: &mut usize, expected_indent: usize) -> Result<Value> {
    if *pos >= lines.len() {
        return Ok(Value::Null);
    }
    let cur = &lines[*pos];
    if is_seq_item(cur.text) {
        parse_seq(lines, pos, cur.indent)
    } else if split_kv(cur.text).is_some() {
        parse_map(lines, pos, expected_indent.min(cur.indent).max(cur.indent))
    } else {
        *pos += 1;
        Ok(parse_scalar(cur.text))
    }
}

fn parse_seq(lines: &[Line<'_>], pos: &mut usize, seq_indent: usize) -> Result<Value> {
    let mut arr = Vec::new();
    while *pos < lines.len() {
        let cur = &lines[*pos];
        if cur.indent < seq_indent || !is_seq_item(cur.text) {
            break;
        }
        if cur.indent > seq_indent {
            bail!("line {}: unexpected sequence indentation", cur.num);
        }
        let rest = if cur.text.len() > 1 {
            cur.text[1..].trim_start()
        } else {
            ""
        };
        *pos += 1;
        if rest.is_empty() {
            if *pos < lines.len() && lines[*pos].indent > seq_indent {
                let next_indent = lines[*pos].indent;
                arr.push(parse_node(lines, pos, next_indent)?);
            } else {
                arr.push(Value::Null);
            }
        } else if let Some((k, v)) = split_kv(rest) {
            let mut obj = Map::new();
            let first_val = resolve_kv_value(lines, pos, seq_indent + 2, v)?;
            obj.insert(k, first_val);
            while *pos < lines.len() && lines[*pos].indent > seq_indent {
                if let Some((nk, nv)) = split_kv(lines[*pos].text) {
                    let sub_indent = lines[*pos].indent;
                    *pos += 1;
                    let val = resolve_kv_value(lines, pos, sub_indent, nv)?;
                    obj.insert(nk, val);
                } else {
                    break;
                }
            }
            arr.push(Value::Object(obj));
        } else {
            arr.push(parse_scalar(rest));
        }
    }
    Ok(Value::Array(arr))
}

fn parse_map(lines: &[Line<'_>], pos: &mut usize, map_indent: usize) -> Result<Value> {
    let mut map = Map::new();
    while *pos < lines.len() {
        let cur = &lines[*pos];
        if cur.indent < map_indent || (cur.indent == map_indent && is_seq_item(cur.text)) {
            break;
        }
        if cur.indent > map_indent {
            bail!("line {}: unexpected mapping indentation: {}", cur.num, cur.text);
        }
        let Some((key, val_str)) = split_kv(cur.text) else {
            bail!("line {}: expected key: value, found {:?}", cur.num, cur.text);
        };
        *pos += 1;
        let val = resolve_kv_value(lines, pos, map_indent, val_str)?;
        map.insert(key, val);
    }
    Ok(Value::Object(map))
}

fn resolve_kv_value(
    lines: &[Line<'_>],
    pos: &mut usize,
    parent_indent: usize,
    val_str: &str,
) -> Result<Value> {
    if !val_str.is_empty() {
        return Ok(parse_scalar(val_str));
    }
    if *pos >= lines.len() {
        return Ok(Value::Null);
    }
    let next = &lines[*pos];
    if next.indent > parent_indent || (next.indent == parent_indent && is_seq_item(next.text)) {
        parse_node(lines, pos, next.indent)
    } else {
        Ok(Value::Null)
    }
}

fn split_kv(line: &str) -> Option<(String, &str)> {
    let bytes = line.as_bytes();
    let mut in_single = false;
    let mut in_double = false;
    for (i, &b) in bytes.iter().enumerate() {
        if in_double {
            if b == b'"' && (i == 0 || bytes[i - 1] != b'\\') {
                in_double = false;
            }
            continue;
        }
        if in_single {
            if b == b'\'' {
                in_single = false;
            }
            continue;
        }
        match b {
            b'"' => in_double = true,
            b'\'' => in_single = true,
            b':' if i + 1 == bytes.len() || bytes[i + 1].is_ascii_whitespace() => {
                let raw_key = line[..i].trim();
                let key = unquote(raw_key);
                let val = line[i + 1..].trim();
                return Some((key, val));
            }
            _ => {}
        }
    }
    None
}

fn unquote(s: &str) -> String {
    if s.len() >= 2 && s.starts_with('\'') && s.ends_with('\'') {
        return s[1..s.len() - 1].replace("''", "'");
    }
    if s.len() >= 2 && s.starts_with('"') && s.ends_with('"') {
        let mut out = String::with_capacity(s.len() - 2);
        let mut chars = s[1..s.len() - 1].chars();
        while let Some(c) = chars.next() {
            if c == '\\' {
                match chars.next() {
                    Some('n') => out.push('\n'),
                    Some('t') => out.push('\t'),
                    Some(other) => out.push(other),
                    None => {}
                }
            } else {
                out.push(c);
            }
        }
        return out;
    }
    s.to_owned()
}

fn parse_scalar(s: &str) -> Value {
    let s = s.trim();
    if s == "[]" {
        return Value::Array(Vec::new());
    }
    if s == "{}" {
        return Value::Object(Map::new());
    }
    if (s.starts_with('\'') && s.ends_with('\'') && s.len() >= 2)
        || (s.starts_with('"') && s.ends_with('"') && s.len() >= 2)
    {
        return Value::String(unquote(s));
    }
    match s {
        "null" | "~" => return Value::Null,
        "true" => return Value::Bool(true),
        "false" => return Value::Bool(false),
        _ => {}
    }
    if let Ok(n) = s.parse::<i64>() {
        return Value::Number(Number::from(n));
    }
    if let Ok(f) = s.parse::<f64>()
        && f.is_finite()
        && let Some(num) = Number::from_f64(f)
    {
        return Value::Number(num);
    }
    Value::String(s.to_owned())
}
