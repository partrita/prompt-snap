//! A TOML subset parser producing `JsonValue` (objects keep insertion order).
//!
//! Supports what suite files need and what `tomllib` accepts for them: comments,
//! bare/quoted/dotted keys, basic/literal/multiline strings, integers (decimal,
//! hex, oct, bin, underscores), floats (incl. exponents, inf/nan), booleans,
//! arrays (multiline, trailing comma), inline tables, `[table]` and
//! `[[array.of.tables]]` headers. TOML date/time literals are not supported.

use crate::json::JsonValue;

struct Parser<'a> {
    text: &'a str,
    bytes: &'a [u8],
    pos: usize,
}

impl<'a> Parser<'a> {
    fn new(text: &'a str) -> Parser<'a> {
        Parser {
            text,
            bytes: text.as_bytes(),
            pos: 0,
        }
    }

    fn err(&self, msg: &str, byte_pos: usize) -> String {
        let mut boundary = byte_pos.min(self.text.len());
        while boundary > 0 && !self.text.is_char_boundary(boundary) {
            boundary -= 1;
        }
        let mut line = 1usize;
        let mut col = 1usize;
        for ch in self.text[..boundary].chars() {
            if ch == '\n' {
                line += 1;
                col = 1;
            } else {
                col += 1;
            }
        }
        format!("{msg} (at line {line}, column {col})")
    }

    fn peek(&self) -> Option<u8> {
        self.bytes.get(self.pos).copied()
    }

    fn peek_at(&self, offset: usize) -> Option<u8> {
        self.bytes.get(self.pos + offset).copied()
    }

    fn starts_with(&self, s: &str) -> bool {
        self.text[self.pos..].starts_with(s)
    }

    fn skip_spaces(&mut self) {
        while let Some(b) = self.peek() {
            if b == b' ' || b == b'\t' {
                self.pos += 1;
            } else {
                break;
            }
        }
    }

    fn skip_comment(&mut self) {
        if self.peek() == Some(b'#') {
            while let Some(b) = self.peek() {
                if b == b'\n' {
                    break;
                }
                self.pos += 1;
            }
        }
    }

    fn skip_ws_newlines_comments(&mut self) {
        loop {
            match self.peek() {
                Some(b' ') | Some(b'\t') | Some(b'\r') | Some(b'\n') => self.pos += 1,
                Some(b'#') => self.skip_comment(),
                _ => break,
            }
        }
    }

    fn expect_line_end(&mut self) -> Result<(), String> {
        self.skip_spaces();
        self.skip_comment();
        match self.peek() {
            None => Ok(()),
            Some(b'\n') => {
                self.pos += 1;
                Ok(())
            }
            Some(b'\r') => {
                self.pos += 1;
                if self.peek() == Some(b'\n') {
                    self.pos += 1;
                }
                Ok(())
            }
            Some(_) => Err(self.err(
                "Expected newline or end of document after a statement",
                self.pos,
            )),
        }
    }

    fn parse_simple_key(&mut self) -> Result<String, String> {
        self.skip_spaces();
        match self.peek() {
            Some(b'"') => {
                if self.starts_with("\"\"\"") {
                    return Err(self.err("Invalid key", self.pos));
                }
                self.parse_basic_string()
            }
            Some(b'\'') => {
                if self.starts_with("'''") {
                    return Err(self.err("Invalid key", self.pos));
                }
                self.parse_literal_string()
            }
            Some(_) => {
                let start = self.pos;
                while let Some(b) = self.peek() {
                    if b.is_ascii_alphanumeric() || b == b'_' || b == b'-' {
                        self.pos += 1;
                    } else {
                        break;
                    }
                }
                if self.pos == start {
                    return Err(self.err("Invalid statement", start));
                }
                Ok(self.text[start..self.pos].to_string())
            }
            None => Err(self.err("Invalid statement", self.pos)),
        }
    }

    fn parse_dotted_key(&mut self) -> Result<Vec<String>, String> {
        let mut parts = vec![self.parse_simple_key()?];
        loop {
            self.skip_spaces();
            if self.peek() == Some(b'.') {
                self.pos += 1;
                parts.push(self.parse_simple_key()?);
            } else {
                break;
            }
        }
        Ok(parts)
    }

    fn parse_basic_string(&mut self) -> Result<String, String> {
        let start = self.pos;
        self.pos += 1;
        let mut out = String::new();
        loop {
            match self.peek() {
                None | Some(b'\n') | Some(b'\r') => {
                    return Err(self.err("Unterminated string", start))
                }
                Some(b'"') => {
                    self.pos += 1;
                    return Ok(out);
                }
                Some(b'\\') => {
                    self.pos += 1;
                    self.parse_escape(&mut out, start)?;
                }
                Some(_) => {
                    let ch = self.text[self.pos..].chars().next().unwrap();
                    out.push(ch);
                    self.pos += ch.len_utf8();
                }
            }
        }
    }

    fn parse_escape(&mut self, out: &mut String, start: usize) -> Result<(), String> {
        let Some(esc) = self.peek() else {
            return Err(self.err("Unterminated string", start));
        };
        self.pos += 1;
        match esc {
            b'"' => out.push('"'),
            b'\\' => out.push('\\'),
            b'b' => out.push('\u{08}'),
            b'f' => out.push('\u{0c}'),
            b'n' => out.push('\n'),
            b'r' => out.push('\r'),
            b't' => out.push('\t'),
            b'u' | b'U' => {
                let len = if esc == b'u' { 4 } else { 8 };
                if self.pos + len > self.bytes.len() {
                    return Err(self.err("Invalid escape sequence", self.pos - 2));
                }
                let hex = &self.text[self.pos..self.pos + len];
                let code = u32::from_str_radix(hex, 16)
                    .map_err(|_| self.err("Invalid escape sequence", self.pos - 2))?;
                let ch = char::from_u32(code)
                    .ok_or_else(|| self.err("Invalid escape sequence", self.pos - 2))?;
                out.push(ch);
                self.pos += len;
            }
            _ => return Err(self.err("Invalid escape sequence", self.pos - 2)),
        }
        Ok(())
    }

    fn parse_literal_string(&mut self) -> Result<String, String> {
        let start = self.pos;
        self.pos += 1;
        let content_start = self.pos;
        loop {
            match self.peek() {
                None | Some(b'\n') | Some(b'\r') => {
                    return Err(self.err("Unterminated string", start))
                }
                Some(b'\'') => {
                    let content = self.text[content_start..self.pos].to_string();
                    self.pos += 1;
                    return Ok(content);
                }
                Some(_) => self.pos += 1,
            }
        }
    }

    fn parse_multiline_basic_string(&mut self) -> Result<String, String> {
        let start = self.pos;
        self.pos += 3;
        if self.peek() == Some(b'\r') {
            self.pos += 1;
        }
        if self.peek() == Some(b'\n') {
            self.pos += 1;
        }
        let mut out = String::new();
        loop {
            if self.starts_with("\"\"\"") {
                self.pos += 3;
                while self.peek() == Some(b'"') {
                    out.push('"');
                    self.pos += 1;
                }
                return Ok(out);
            }
            match self.peek() {
                None => return Err(self.err("Unterminated string", start)),
                Some(b'\\') => {
                    let save = self.pos;
                    self.pos += 1;
                    while matches!(self.peek(), Some(b' ') | Some(b'\t')) {
                        self.pos += 1;
                    }
                    if matches!(self.peek(), Some(b'\n') | Some(b'\r')) {
                        while matches!(
                            self.peek(),
                            Some(b' ') | Some(b'\t') | Some(b'\n') | Some(b'\r')
                        ) {
                            self.pos += 1;
                        }
                    } else {
                        self.pos = save + 1;
                        self.parse_escape(&mut out, start)?;
                    }
                }
                Some(_) => {
                    let ch = self.text[self.pos..].chars().next().unwrap();
                    out.push(ch);
                    self.pos += ch.len_utf8();
                }
            }
        }
    }

    fn parse_multiline_literal_string(&mut self) -> Result<String, String> {
        let start = self.pos;
        self.pos += 3;
        if self.peek() == Some(b'\r') {
            self.pos += 1;
        }
        if self.peek() == Some(b'\n') {
            self.pos += 1;
        }
        let mut out = String::new();
        loop {
            if self.starts_with("'''") {
                self.pos += 3;
                while self.peek() == Some(b'\'') {
                    out.push('\'');
                    self.pos += 1;
                }
                return Ok(out);
            }
            match self.peek() {
                None => return Err(self.err("Unterminated string", start)),
                Some(_) => {
                    let ch = self.text[self.pos..].chars().next().unwrap();
                    out.push(ch);
                    self.pos += ch.len_utf8();
                }
            }
        }
    }

    fn parse_value(&mut self) -> Result<JsonValue, String> {
        self.skip_spaces();
        if self.starts_with("\"\"\"") {
            return Ok(JsonValue::Str(self.parse_multiline_basic_string()?));
        }
        if self.starts_with("'''") {
            return Ok(JsonValue::Str(self.parse_multiline_literal_string()?));
        }
        match self.peek() {
            Some(b'"') => Ok(JsonValue::Str(self.parse_basic_string()?)),
            Some(b'\'') => Ok(JsonValue::Str(self.parse_literal_string()?)),
            Some(b'[') => self.parse_array(),
            Some(b'{') => self.parse_inline_table(),
            Some(_) => self.parse_scalar(),
            None => Err(self.err("Invalid value", self.pos)),
        }
    }

    fn parse_scalar(&mut self) -> Result<JsonValue, String> {
        let start = self.pos;
        while let Some(b) = self.peek() {
            if matches!(b, b' ' | b'\t' | b'\r' | b'\n' | b'#' | b',' | b']' | b'}') {
                break;
            }
            self.pos += 1;
        }
        let token = &self.text[start..self.pos];
        if token.is_empty() {
            return Err(self.err("Invalid value", start));
        }
        let cleaned: String = token.chars().filter(|c| *c != '_').collect();
        match cleaned.as_str() {
            "true" => return Ok(JsonValue::Bool(true)),
            "false" => return Ok(JsonValue::Bool(false)),
            "inf" | "+inf" => return Ok(JsonValue::Float(f64::INFINITY)),
            "-inf" => return Ok(JsonValue::Float(f64::NEG_INFINITY)),
            "nan" | "+nan" | "-nan" => return Ok(JsonValue::Float(f64::NAN)),
            _ => {}
        }
        let is_float = cleaned.contains('.')
            || ((cleaned.contains('e') || cleaned.contains('E'))
                && !cleaned.starts_with("0x")
                && !cleaned.starts_with("+0x")
                && !cleaned.starts_with("-0x"));
        if is_float {
            match cleaned.parse::<f64>() {
                Ok(v) => Ok(JsonValue::Float(v)),
                Err(_) => Err(self.err("Invalid value", start)),
            }
        } else {
            let (negative, body) = if let Some(rest) = cleaned.strip_prefix('-') {
                (true, rest)
            } else if let Some(rest) = cleaned.strip_prefix('+') {
                (false, rest)
            } else {
                (false, cleaned.as_str())
            };
            let parsed: Option<i128> = if let Some(hex) = body.strip_prefix("0x") {
                i128::from_str_radix(hex, 16).ok()
            } else if let Some(oct) = body.strip_prefix("0o") {
                i128::from_str_radix(oct, 8).ok()
            } else if let Some(bin) = body.strip_prefix("0b") {
                i128::from_str_radix(bin, 2).ok()
            } else {
                body.parse::<i128>().ok()
            };
            match parsed {
                Some(v) => {
                    let signed = if negative { -v } else { v };
                    if signed >= i64::MIN as i128 && signed <= i64::MAX as i128 {
                        Ok(JsonValue::Int(signed as i64))
                    } else {
                        Ok(JsonValue::BigInt(signed.to_string()))
                    }
                }
                None => Err(self.err("Invalid value", start)),
            }
        }
    }

    fn parse_array(&mut self) -> Result<JsonValue, String> {
        let start = self.pos;
        self.pos += 1;
        let mut items = Vec::new();
        loop {
            self.skip_ws_newlines_comments();
            if self.peek() == Some(b']') {
                self.pos += 1;
                return Ok(JsonValue::Array(items));
            }
            if self.peek().is_none() {
                return Err(self.err("Unclosed array", start));
            }
            items.push(self.parse_value()?);
            self.skip_ws_newlines_comments();
            match self.peek() {
                Some(b',') => self.pos += 1,
                Some(b']') => {
                    self.pos += 1;
                    return Ok(JsonValue::Array(items));
                }
                _ => return Err(self.err("Unclosed array", start)),
            }
        }
    }

    fn parse_inline_table(&mut self) -> Result<JsonValue, String> {
        let start = self.pos;
        self.pos += 1;
        let mut entries: Vec<(String, JsonValue)> = Vec::new();
        loop {
            self.skip_spaces();
            if self.peek() == Some(b'}') {
                self.pos += 1;
                return Ok(JsonValue::Object(entries));
            }
            if self.peek().is_none() || self.peek() == Some(b'\n') {
                return Err(self.err("Unclosed inline table", start));
            }
            let parts = self.parse_dotted_key()?;
            self.skip_spaces();
            if self.peek() != Some(b'=') {
                return Err(self.err("Expected '=' after a key in a key/value pair", self.pos));
            }
            self.pos += 1;
            let value = self.parse_value()?;
            set_dotted(&mut entries, &parts, value).map_err(|m| self.err(&m, self.pos))?;
            self.skip_spaces();
            match self.peek() {
                Some(b',') => self.pos += 1,
                Some(b'}') => {
                    self.pos += 1;
                    return Ok(JsonValue::Object(entries));
                }
                _ => return Err(self.err("Unclosed inline table", start)),
            }
        }
    }

    fn parse_document(&mut self) -> Result<Vec<(String, JsonValue)>, String> {
        let mut root: Vec<(String, JsonValue)> = Vec::new();
        let mut path: Vec<String> = Vec::new();
        loop {
            self.skip_ws_newlines_comments();
            match self.peek() {
                None => break,
                Some(b'[') => {
                    let double = self.peek_at(1) == Some(b'[');
                    let start = self.pos;
                    self.pos += if double { 2 } else { 1 };
                    let parts = self.parse_dotted_key()?;
                    self.skip_spaces();
                    if double {
                        if !self.starts_with("]]") {
                            return Err(self.err(
                                "Expected ']]' at the end of an array-of-tables header",
                                self.pos,
                            ));
                        }
                        self.pos += 2;
                    } else {
                        if self.peek() != Some(b']') {
                            return Err(self
                                .err("Expected ']' at the end of a table declaration", self.pos));
                        }
                        self.pos += 1;
                    }
                    self.expect_line_end()?;
                    path =
                        open_header(&mut root, &parts, double).map_err(|m| self.err(&m, start))?;
                }
                Some(_) => {
                    let parts = self.parse_dotted_key()?;
                    self.skip_spaces();
                    if self.peek() != Some(b'=') {
                        return Err(
                            self.err("Expected '=' after a key in a key/value pair", self.pos)
                        );
                    }
                    self.pos += 1;
                    let value = self.parse_value()?;
                    self.expect_line_end()?;
                    let table = resolve_table_mut(&mut root, &path)
                        .ok_or_else(|| self.err("Invalid table", self.pos))?;
                    set_dotted(table, &parts, value).map_err(|m| self.err(&m, self.pos))?;
                }
            }
        }
        Ok(root)
    }
}

fn resolve_table_mut<'a>(
    root: &'a mut Vec<(String, JsonValue)>,
    path: &[String],
) -> Option<&'a mut Vec<(String, JsonValue)>> {
    let mut cur: &mut Vec<(String, JsonValue)> = root;
    for key in path {
        let idx = cur.iter().position(|(k, _)| k == key)?;
        cur = match &mut cur[idx].1 {
            JsonValue::Object(entries) => entries,
            JsonValue::Array(items) => match items.last_mut() {
                Some(JsonValue::Object(entries)) => entries,
                _ => return None,
            },
            _ => return None,
        };
    }
    Some(cur)
}

fn open_header(
    root: &mut Vec<(String, JsonValue)>,
    parts: &[String],
    array_of_tables: bool,
) -> Result<Vec<String>, String> {
    let (last, parents) = parts.split_last().unwrap();
    let mut table: &mut Vec<(String, JsonValue)> = root;
    for part in parents {
        let idx = match table.iter().position(|(k, _)| k == part) {
            Some(i) => i,
            None => {
                table.push((part.clone(), JsonValue::Object(Vec::new())));
                table.len() - 1
            }
        };
        table = match &mut table[idx].1 {
            JsonValue::Object(entries) => entries,
            JsonValue::Array(items) => match items.last_mut() {
                Some(JsonValue::Object(entries)) => entries,
                _ => return Err("Cannot declare a table over a value".to_string()),
            },
            _ => return Err("Cannot declare a table over a value".to_string()),
        };
    }
    match table.iter().position(|(k, _)| k == last) {
        Some(i) => {
            if array_of_tables {
                match &mut table[i].1 {
                    JsonValue::Array(items) => {
                        items.push(JsonValue::Object(Vec::new()));
                    }
                    JsonValue::Object(_) => {
                        // Re-opening as array of tables over an existing table is invalid.
                        return Err("Cannot redefine a table as an array of tables".to_string());
                    }
                    _ => return Err("Cannot declare a table over a value".to_string()),
                }
            } else {
                match &mut table[i].1 {
                    JsonValue::Object(_) => {}
                    JsonValue::Array(items) => {
                        if !matches!(items.last(), Some(JsonValue::Object(_))) {
                            return Err("Cannot declare a table over a value".to_string());
                        }
                    }
                    _ => return Err("Cannot declare a table over a value".to_string()),
                }
            }
        }
        None => {
            let value = if array_of_tables {
                JsonValue::Array(vec![JsonValue::Object(Vec::new())])
            } else {
                JsonValue::Object(Vec::new())
            };
            table.push((last.clone(), value));
        }
    }
    let mut path: Vec<String> = parents.to_vec();
    path.push(last.clone());
    Ok(path)
}

fn set_dotted(
    table: &mut Vec<(String, JsonValue)>,
    parts: &[String],
    value: JsonValue,
) -> Result<(), String> {
    let (last, parents) = parts.split_last().unwrap();
    let mut current = table;
    for part in parents {
        let idx = match current.iter().position(|(k, _)| k == part) {
            Some(i) => {
                if !matches!(current[i].1, JsonValue::Object(_)) {
                    return Err("Cannot overwrite a value".to_string());
                }
                i
            }
            None => {
                current.push((part.clone(), JsonValue::Object(Vec::new())));
                current.len() - 1
            }
        };
        current = match &mut current[idx].1 {
            JsonValue::Object(entries) => entries,
            _ => return Err("Cannot overwrite a value".to_string()),
        };
    }
    if current.iter().any(|(k, _)| k == last) {
        return Err("Cannot overwrite a value".to_string());
    }
    current.push((last.clone(), value));
    Ok(())
}

/// Parse a TOML document into a `JsonValue::Object`.
pub fn parse(text: &str) -> Result<JsonValue, String> {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let mut parser = Parser::new(text);
    let root = parser.parse_document()?;
    Ok(JsonValue::Object(root))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_toml_suite_example() {
        let text = "name = \"toml-suite\"\n[[cases]]\nid = \"a\"\ninput = \"hi\"\n[cases.expect]\nregex_match = [\"hello\"]\nmax_chars = 80\n";
        let v = parse(text).unwrap();
        assert_eq!(v.get("name").unwrap().as_str(), Some("toml-suite"));
        let cases = v.get("cases").unwrap().as_array().unwrap();
        assert_eq!(cases.len(), 1);
        assert_eq!(cases[0].get("id").unwrap().as_str(), Some("a"));
        let expect = cases[0].get("expect").unwrap();
        assert_eq!(
            expect.get("regex_match").unwrap().as_array().unwrap()[0].as_str(),
            Some("hello")
        );
        assert_eq!(expect.get("max_chars").unwrap(), &JsonValue::Int(80));
    }

    #[test]
    fn parses_inline_tables_arrays_and_dotted_keys() {
        let text = "a.b = 1\na.c = \"x\"\narr = [\n  1,\n  \"two\", # comment\n  true,\n]\ninline = {k = \"v\", n = 2}\n";
        let v = parse(text).unwrap();
        assert_eq!(v.get("a").unwrap().get("b").unwrap(), &JsonValue::Int(1));
        assert_eq!(v.get("a").unwrap().get("c").unwrap().as_str(), Some("x"));
        assert_eq!(v.get("arr").unwrap().as_array().unwrap().len(), 3);
        assert_eq!(
            v.get("inline").unwrap().get("n").unwrap(),
            &JsonValue::Int(2)
        );
    }

    #[test]
    fn parses_multiple_tables_and_arrays_of_tables() {
        let text = "[[cases]]\nid = \"a\"\n[[cases]]\nid = \"b\"\n[cases.expect]\nmax_chars = 5\n";
        let v = parse(text).unwrap();
        let cases = v.get("cases").unwrap().as_array().unwrap();
        assert_eq!(cases.len(), 2);
        assert_eq!(
            cases[1].get("expect").unwrap().get("max_chars").unwrap(),
            &JsonValue::Int(5)
        );
        assert!(cases[0].get("expect").is_none());
    }

    #[test]
    fn rejects_invalid_toml() {
        assert!(parse("name = \"unterminated").is_err());
        assert!(parse("[unclosed\n").is_err());
        assert!(parse("key 1\n").is_err());
    }
}
