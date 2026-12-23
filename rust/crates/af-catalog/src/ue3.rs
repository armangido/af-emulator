//! Minimal UE3 config struct parser: `Name=(Key = Value, Key="text", List=(1,2,3))`.

use std::collections::HashMap;

/// Yields the body of every `prefix=(...)` line (without the outer parentheses).
pub fn rows<'a>(data: &'a [u8], prefix: &'a [u8]) -> impl Iterator<Item = &'a [u8]> + 'a {
    data.split(|&b| b == b'\n').filter_map(move |line| {
        let line = line.strip_suffix(b"\r").unwrap_or(line);
        let rest = line.strip_prefix(prefix)?;
        let rest = trim(rest).strip_prefix(b"=")?;
        let rest = trim(rest).strip_prefix(b"(")?;
        let rest = rest.strip_suffix(b")").unwrap_or(rest);
        Some(rest)
    })
}

/// Splits one row into `key -> raw value`. Quoted values lose their quotes; parenthesised
/// lists keep their inner text. Commas inside quotes or nested parentheses are ignored.
pub fn fields(row: &[u8]) -> HashMap<String, String> {
    let mut out = HashMap::new();
    let mut i = 0;
    while i < row.len() {
        // key
        while i < row.len() && (row[i] == b',' || row[i].is_ascii_whitespace()) {
            i += 1;
        }
        let ks = i;
        while i < row.len() && (row[i].is_ascii_alphanumeric() || row[i] == b'_') {
            i += 1;
        }
        let key = String::from_utf8_lossy(&row[ks..i]).into_owned();
        while i < row.len() && row[i].is_ascii_whitespace() {
            i += 1;
        }
        if key.is_empty() || i >= row.len() || row[i] != b'=' {
            // malformed: skip to the next top-level comma
            while i < row.len() && row[i] != b',' {
                i += 1;
            }
            continue;
        }
        i += 1;
        while i < row.len() && row[i].is_ascii_whitespace() {
            i += 1;
        }
        let value: &[u8];
        if i < row.len() && row[i] == b'"' {
            let vs = i + 1;
            i = vs;
            while i < row.len() && row[i] != b'"' {
                i += 1;
            }
            value = &row[vs..i.min(row.len())];
            i += 1;
        } else if i < row.len() && row[i] == b'(' {
            let vs = i + 1;
            let mut depth = 1;
            let mut quoted = false;
            i = vs;
            while i < row.len() && depth > 0 {
                match row[i] {
                    b'"' => quoted = !quoted,
                    b'(' if !quoted => depth += 1,
                    b')' if !quoted => depth -= 1,
                    _ => {}
                }
                i += 1;
            }
            value = &row[vs..i.saturating_sub(1).max(vs)];
        } else {
            let vs = i;
            while i < row.len() && row[i] != b',' {
                i += 1;
            }
            value = trim(&row[vs..i]);
        }
        out.insert(key, decode(value));
    }
    out
}

fn trim(b: &[u8]) -> &[u8] {
    let s = b.iter().position(|c| !c.is_ascii_whitespace()).unwrap_or(b.len());
    let e = b.iter().rposition(|c| !c.is_ascii_whitespace()).map_or(s, |p| p + 1);
    &b[s..e]
}

/// ASCII is kept; GBK bytes become U+FFFD so names never carry broken encodings.
fn decode(b: &[u8]) -> String {
    let mut s = String::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i].is_ascii() {
            s.push(b[i] as char);
            i += 1;
        } else {
            s.push('\u{FFFD}');
            i += if i + 1 < b.len() { 2 } else { 1 };
        }
    }
    s
}

pub fn int(m: &HashMap<String, String>, k: &str) -> Option<i32> {
    m.get(k)?.trim().parse().ok()
}

pub fn boolean(m: &HashMap<String, String>, k: &str) -> Option<bool> {
    match m.get(k)?.trim().to_ascii_lowercase().as_str() {
        "true" => Some(true),
        "false" => Some(false),
        _ => None,
    }
}

pub fn text(m: &HashMap<String, String>, k: &str) -> String {
    m.get(k).cloned().unwrap_or_default()
}

pub fn int_list(m: &HashMap<String, String>, k: &str) -> Vec<i32> {
    m.get(k).map(|v| v.split(',').filter_map(|x| x.trim().parse().ok()).collect()).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn handles_quotes_lists_and_spacing() {
        let m = fields(b"A = 1,B=\"x, (y)\", C=(1,2, 3), D=(true,false), E = -1");
        assert_eq!(m["A"], "1");
        assert_eq!(m["B"], "x, (y)");
        assert_eq!(m["C"], "1,2, 3");
        assert_eq!(int_list(&m, "C"), vec![1, 2, 3]);
        assert_eq!(int(&m, "E"), Some(-1));
    }

    #[test]
    fn rows_strip_wrapper() {
        let data = b"[X]\r\nRaw=(A=1)\r\nOther=(B=2)\r\nRaw=(A=3)\r\n";
        let r: Vec<_> = rows(data, b"Raw").collect();
        assert_eq!(r, vec![&b"A=1"[..], &b"A=3"[..]]);
    }
}
