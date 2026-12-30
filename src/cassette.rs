//! Load recorded response cassettes (JSON Lines).

use std::fmt;
use std::fs;

use crate::json::{self, JsonValue};
use crate::models::RecordMap;
use crate::pytext::{
    decode_utf8_sig, normalise_path, os_error_message, path_stem, py_splitlines, py_strip,
    universal_newlines,
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CassetteError(pub String);

impl fmt::Display for CassetteError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for CassetteError {}

#[derive(Debug, Clone)]
pub struct Cassette {
    pub records: RecordMap,
    pub label: String,
    pub source: String,
    pub raw_versions: Vec<String>,
}

fn normalise_response(value: &JsonValue, where_: &str) -> Result<JsonValue, CassetteError> {
    match value {
        JsonValue::Str(s) => Ok(JsonValue::Object(vec![(
            "text".to_string(),
            JsonValue::Str(s.clone()),
        )])),
        JsonValue::Object(_) => {
            if let Some(tool_calls) = value.get("tool_calls") {
                if !matches!(tool_calls, JsonValue::Null | JsonValue::Array(_)) {
                    return Err(CassetteError(format!(
                        "{where_}: 'response.tool_calls' must be a list"
                    )));
                }
            }
            if let Some(text) = value.get("text") {
                if !matches!(text, JsonValue::Null | JsonValue::Str(_)) {
                    return Err(CassetteError(format!(
                        "{where_}: 'response.text' must be a string"
                    )));
                }
            }
            Ok(value.clone())
        }
        _ => Err(CassetteError(format!(
            "{where_}: 'response' must be an object (or a string)"
        ))),
    }
}

/// Counter.most_common(1)[0][0]: highest count, first seen wins ties.
fn most_common(versions: &[String]) -> Option<String> {
    let mut counts: Vec<(&str, usize)> = Vec::new();
    for v in versions {
        match counts.iter_mut().find(|(k, _)| *k == v.as_str()) {
            Some((_, c)) => *c += 1,
            None => counts.push((v.as_str(), 1)),
        }
    }
    let mut best: Option<(&str, usize)> = None;
    for (k, c) in counts {
        if best.map(|(_, bc)| c > bc).unwrap_or(true) {
            best = Some((k, c));
        }
    }
    best.map(|(k, _)| k.to_string())
}

pub fn parse_cassette_lines(
    lines: &[&str],
    source: &str,
    label: Option<&str>,
) -> Result<Cassette, CassetteError> {
    let mut records = RecordMap::new();
    let mut versions: Vec<String> = Vec::new();
    for (idx, raw_line) in lines.iter().enumerate() {
        let line_no = idx + 1;
        let line = py_strip(raw_line);
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let record = json::parse(line).map_err(|exc| {
            CassetteError(format!("{source}:{line_no}: invalid JSON: {}", exc.msg))
        })?;
        if !record.is_dict() {
            return Err(CassetteError(format!(
                "{source}:{line_no}: record must be a JSON object"
            )));
        }
        let case_id = match record.get("case_id") {
            Some(JsonValue::Str(s)) if !s.is_empty() => s.clone(),
            _ => {
                return Err(CassetteError(format!(
                    "{source}:{line_no}: 'case_id' is required"
                )))
            }
        };
        let Some(response) = record.get("response") else {
            return Err(CassetteError(format!(
                "{source}:{line_no}: 'response' is required for case {}",
                crate::pytext::py_repr_str(&case_id)
            )));
        };
        let where_ = format!("{source}:{line_no}");
        let response = normalise_response(response, &where_)?;
        records.set(case_id, response);
        let version = match record.get("version") {
            Some(v) if crate::pytext::py_truthy(v) => Some(v),
            _ => record.get("prompt_version"),
        };
        if let Some(JsonValue::Str(s)) = version {
            if !s.is_empty() {
                versions.push(s.clone());
            }
        }
    }
    let resolved_label = match label {
        Some(l) if !l.is_empty() => l.to_string(),
        _ => {
            if let Some(common) = most_common(&versions) {
                common
            } else {
                path_stem(source)
            }
        }
    };
    Ok(Cassette {
        records,
        label: resolved_label,
        source: source.to_string(),
        raw_versions: versions,
    })
}

pub fn load_cassette(path: &str, label: Option<&str>) -> Result<Cassette, CassetteError> {
    let target = normalise_path(path);
    let is_file = fs::metadata(&target).map(|m| m.is_file()).unwrap_or(false);
    if !is_file {
        return Err(CassetteError(format!("cassette file not found: {target}")));
    }
    let bytes = fs::read(&target).map_err(|exc| {
        CassetteError(format!(
            "cannot read cassette {target}: {}",
            os_error_message(&exc, &target)
        ))
    })?;
    let text = match String::from_utf8(bytes) {
        Ok(t) => t,
        Err(e) => {
            let msg = decode_utf8_sig(e.as_bytes()).unwrap_err();
            return Err(CassetteError(format!(
                "cannot read cassette {target}: {msg}"
            )));
        }
    };
    let text = universal_newlines(&text);
    let lines = py_splitlines(&text);
    parse_cassette_lines(&lines, &target, label)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(lines: &[&str]) -> Result<Cassette, CassetteError> {
        parse_cassette_lines(lines, "c.jsonl", None)
    }

    #[test]
    fn parses_records_and_label() {
        let lines = [
            "# comment line",
            "",
            r#"{"case_id": "a", "version": "v2", "response": {"text": "hello"}}"#,
            r#"{"case_id": "b", "response": {"text": "world", "tool_calls": [{"name": "t"}]}}"#,
            r#"{"case_id": "c", "version": "v2", "response": {"json": {"k": 1}}}"#,
        ];
        let cassette = parse(&lines).unwrap();
        assert_eq!(cassette.label, "v2");
        assert_eq!(
            cassette
                .records
                .get("a")
                .unwrap()
                .get("text")
                .unwrap()
                .as_str(),
            Some("hello")
        );
        assert_eq!(
            cassette
                .records
                .get("b")
                .unwrap()
                .get("tool_calls")
                .unwrap()
                .as_array()
                .unwrap()[0]
                .get("name")
                .unwrap()
                .as_str(),
            Some("t")
        );
    }

    #[test]
    fn label_fallbacks() {
        let cassette = parse(&[r#"{"case_id": "a", "response": "text"}"#]).unwrap();
        assert_eq!(cassette.label, "c");
        let explicit = parse_cassette_lines(
            &[r#"{"case_id": "a", "response": "t"}"#],
            "x.jsonl",
            Some("mine"),
        )
        .unwrap();
        assert_eq!(explicit.label, "mine");
    }

    #[test]
    fn string_response_is_text() {
        let cassette = parse(&[r#"{"case_id": "a", "response": "plain string"}"#]).unwrap();
        assert_eq!(
            cassette.records.get("a").unwrap(),
            &JsonValue::Object(vec![(
                "text".to_string(),
                JsonValue::Str("plain string".to_string())
            )])
        );
    }

    #[test]
    fn prompt_version_used_as_label() {
        let cassette =
            parse(&[r#"{"case_id": "a", "prompt_version": "p3", "response": {"text": "t"}}"#])
                .unwrap();
        assert_eq!(cassette.label, "p3");
    }

    #[test]
    fn duplicate_case_id_last_wins() {
        let cassette = parse(&[
            r#"{"case_id": "a", "response": {"text": "first"}}"#,
            r#"{"case_id": "a", "response": {"text": "second"}}"#,
        ])
        .unwrap();
        assert_eq!(
            cassette
                .records
                .get("a")
                .unwrap()
                .get("text")
                .unwrap()
                .as_str(),
            Some("second")
        );
    }

    #[test]
    fn cassette_errors() {
        let cases: &[(&str, &str)] = &[
            ("{not json", "invalid JSON"),
            ("[1,2,3]", "must be a JSON object"),
            (r#"{"response": {"text": "x"}}"#, "case_id"),
            (r#"{"case_id": "a"}"#, "response"),
            (r#"{"case_id": "a", "response": 5}"#, "must be an object"),
            (r#"{"case_id": "a", "response": {"text": 5}}"#, "text"),
            (
                r#"{"case_id": "a", "response": {"tool_calls": "lookup"}}"#,
                "tool_calls",
            ),
        ];
        for (line, message) in cases {
            let err = parse(&[line]).unwrap_err();
            assert!(
                err.0.contains(message),
                "expected {message:?} in {:?}",
                err.0
            );
        }
    }
}
