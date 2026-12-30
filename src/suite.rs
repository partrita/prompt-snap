//! Load and validate prompt-snap test suites (JSON, or TOML like tomllib).

use std::collections::HashSet;
use std::fmt;
use std::fs;

use crate::json::{self, obj_set, JsonValue};
use crate::models::{Case, Expectation, SchemaKeys, Suite, ASSERTION_NAMES, JSON_TYPES};
use crate::pytext::{
    normalise_path, os_error_message, path_stem, path_suffix, py_lower, py_repr_str, py_repr_value,
    py_str_value, py_strip, py_truthy, universal_newlines,
};
use crate::toml;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SuiteError(pub String);

impl fmt::Display for SuiteError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for SuiteError {}

const LIST_ASSERTIONS: [&str; 4] = [
    "must_call_tools",
    "forbid_tools",
    "regex_match",
    "forbid_regex",
];

fn string_list(value: Option<&JsonValue>, where_: &str) -> Result<Vec<String>, SuiteError> {
    let Some(value) = value else {
        return Ok(Vec::new());
    };
    if matches!(value, JsonValue::Null) {
        return Ok(Vec::new());
    }
    match value {
        JsonValue::Array(items) => {
            let mut out = Vec::with_capacity(items.len());
            for item in items {
                match item {
                    JsonValue::Str(s) if !s.is_empty() => out.push(s.clone()),
                    _ => {
                        return Err(SuiteError(format!(
                            "{where_} must be a list of non-empty strings"
                        )))
                    }
                }
            }
            Ok(out)
        }
        _ => Err(SuiteError(format!(
            "{where_} must be a list of non-empty strings"
        ))),
    }
}

fn unknown_keys(sorted_unknown: &[String]) -> String {
    sorted_unknown.join(", ")
}

fn unknown_assertions(raw: &[(String, JsonValue)]) -> Vec<String> {
    let mut unknown: Vec<String> = raw
        .iter()
        .map(|(k, _)| k.clone())
        .filter(|k| !ASSERTION_NAMES.contains(&k.as_str()))
        .collect();
    unknown.sort();
    unknown.dedup();
    unknown
}

fn parse_expect(raw: &[(String, JsonValue)], where_: &str) -> Result<Expectation, SuiteError> {
    let unknown = unknown_assertions(raw);
    if !unknown.is_empty() {
        let allowed = ASSERTION_NAMES.join(", ");
        return Err(SuiteError(format!(
            "{where_} has unknown assertion(s): {} (allowed: {})",
            unknown_keys(&unknown),
            allowed
        )));
    }
    let get =
        |key: &str| -> Option<&JsonValue> { raw.iter().find(|(k, _)| k == key).map(|(_, v)| v) };
    let mut expect = Expectation::default();
    for key in LIST_ASSERTIONS {
        let list = string_list(get(key), &format!("{where_}.{key}"))?;
        match key {
            "must_call_tools" => expect.must_call_tools = list,
            "forbid_tools" => expect.forbid_tools = list,
            "regex_match" => expect.regex_match = list,
            "forbid_regex" => expect.forbid_regex = list,
            _ => {}
        }
    }

    expect.json_schema_keys = match get("json_schema_keys") {
        None | Some(JsonValue::Null) => SchemaKeys::List(Vec::new()),
        Some(JsonValue::Array(_)) => SchemaKeys::List(string_list(
            get("json_schema_keys"),
            &format!("{where_}.json_schema_keys"),
        )?),
        Some(JsonValue::Object(entries)) => {
            if entries.is_empty() {
                return Err(SuiteError(format!(
                    "{where_}.json_schema_keys must not be empty"
                )));
            }
            let mut cleaned: Vec<(String, String)> = Vec::new();
            for (key, type_name) in entries {
                if key.is_empty() {
                    return Err(SuiteError(format!(
                        "{where_}.json_schema_keys has an empty key"
                    )));
                }
                let ok = matches!(type_name, JsonValue::Str(t) if JSON_TYPES.contains(&t.as_str()));
                if !ok {
                    return Err(SuiteError(format!(
                        "{where_}.json_schema_keys['{}'] has unknown type {} (allowed: {})",
                        key,
                        py_repr_value(type_name),
                        JSON_TYPES.join(", ")
                    )));
                }
                let name = type_name.as_str().unwrap_or_default().to_string();
                cleaned.push((key.clone(), name));
            }
            SchemaKeys::Typed(cleaned)
        }
        Some(_) => {
            return Err(SuiteError(format!(
                "{where_}.json_schema_keys must be a list of keys or a {{key: type}} object"
            )))
        }
    };

    if let Some(max_chars) = get("max_chars") {
        if !matches!(max_chars, JsonValue::Null) {
            let value = match max_chars {
                JsonValue::Bool(_) => {
                    return Err(SuiteError(format!(
                        "{where_}.max_chars must be a positive integer"
                    )))
                }
                JsonValue::Int(v) => *v,
                JsonValue::BigInt(digits) => {
                    if digits.starts_with('-') {
                        return Err(SuiteError(format!(
                            "{where_}.max_chars must be a positive integer"
                        )));
                    }
                    i64::MAX
                }
                _ => {
                    return Err(SuiteError(format!(
                        "{where_}.max_chars must be a positive integer"
                    )))
                }
            };
            if value <= 0 {
                return Err(SuiteError(format!(
                    "{where_}.max_chars must be a positive integer"
                )));
            }
            expect.max_chars = Some(value);
        }
    }

    for pattern in expect.regex_match.iter().chain(expect.forbid_regex.iter()) {
        if let Some(message) = crate::assertions::regex_error(pattern) {
            return Err(SuiteError(format!(
                "{where_} has an invalid regex {}: {}",
                py_repr_str(pattern),
                message
            )));
        }
    }
    Ok(expect)
}

/// `merged = dict(defaults); merged.update(expect_raw)`
fn merge_defaults(
    defaults: &[(String, JsonValue)],
    expect_raw: &[(String, JsonValue)],
) -> Vec<(String, JsonValue)> {
    let mut merged = defaults.to_vec();
    for (k, v) in expect_raw {
        obj_set(&mut merged, k, v.clone());
    }
    merged
}

pub fn parse_suite(data: &JsonValue, default_name: &str) -> Result<Suite, SuiteError> {
    if !data.is_dict() {
        return Err(SuiteError("suite must be a JSON object".to_string()));
    }
    let raw_cases = match data.get("cases") {
        Some(JsonValue::Array(items)) if !items.is_empty() => items,
        _ => {
            return Err(SuiteError(
                "suite must contain a non-empty 'cases' list".to_string(),
            ))
        }
    };
    let defaults_value = data.get("defaults").unwrap_or(&JsonValue::Null);
    let defaults: Vec<(String, JsonValue)> = if py_truthy(defaults_value) {
        match defaults_value {
            JsonValue::Object(entries) => entries.clone(),
            _ => return Err(SuiteError("'defaults' must be an object".to_string())),
        }
    } else {
        Vec::new()
    };
    if !defaults.is_empty() {
        let unknown = unknown_assertions(&defaults);
        if !unknown.is_empty() {
            return Err(SuiteError(format!(
                "'defaults' has unknown assertion(s): {}",
                unknown_keys(&unknown)
            )));
        }
    }

    let mut cases: Vec<Case> = Vec::with_capacity(raw_cases.len());
    let mut seen: HashSet<String> = HashSet::new();
    for (index, raw_case) in raw_cases.iter().enumerate() {
        let where_ = format!("cases[{index}]");
        let JsonValue::Object(entries) = raw_case else {
            return Err(SuiteError(format!("{where_} must be an object")));
        };
        let case_id = match raw_case.get("id") {
            Some(JsonValue::Str(s)) if !py_strip(s).is_empty() => s.clone(),
            _ => {
                return Err(SuiteError(format!(
                    "{where_}.id is required and must be a non-empty string"
                )))
            }
        };
        if seen.contains(&case_id) {
            return Err(SuiteError(format!(
                "duplicate case id: {}",
                py_repr_str(&case_id)
            )));
        }
        seen.insert(case_id.clone());
        let input_text = match raw_case.get("input") {
            None => String::new(),
            Some(JsonValue::Str(s)) => s.clone(),
            Some(_) => return Err(SuiteError(format!("{where_}.input must be a string"))),
        };
        let description = match raw_case.get("description") {
            None => String::new(),
            Some(JsonValue::Str(s)) => s.clone(),
            Some(_) => return Err(SuiteError(format!("{where_}.description must be a string"))),
        };
        let tags = string_list(raw_case.get("tags"), &format!("{where_}.tags"))?;
        let mut expect_raw: Vec<(String, JsonValue)> = match raw_case.get("expect") {
            None | Some(JsonValue::Null) => Vec::new(),
            Some(JsonValue::Object(items)) => items.clone(),
            Some(_) => return Err(SuiteError(format!("{where_}.expect must be an object"))),
        };
        if !defaults.is_empty() {
            let unknown = unknown_assertions(&expect_raw);
            if !unknown.is_empty() {
                return Err(SuiteError(format!(
                    "{where_}.expect has unknown assertion(s): {}",
                    unknown_keys(&unknown)
                )));
            }
            expect_raw = merge_defaults(&defaults, &expect_raw);
        }
        let expect = parse_expect(&expect_raw, &format!("{where_}.expect"))?;
        cases.push(Case {
            id: case_id,
            input: input_text,
            description,
            expect,
            tags,
        });
        let _ = entries;
    }

    let name = match data.get("name") {
        Some(v) => py_str_value(v),
        None => default_name.to_string(),
    };
    let version = match data.get("version") {
        Some(v) => py_str_value(v),
        None => "1".to_string(),
    };
    let description = match data.get("description") {
        Some(v) => py_str_value(v),
        None => String::new(),
    };
    Ok(Suite {
        name,
        cases,
        version,
        description,
    })
}

pub fn load_suite_text(text: &str, source: &str, default_name: &str) -> Result<Suite, SuiteError> {
    let data = json::parse(text).map_err(|exc| {
        SuiteError(format!(
            "{source}: invalid JSON at line {}, column {}: {}",
            exc.line, exc.col, exc.msg
        ))
    })?;
    parse_suite(&data, default_name)
}

pub fn load_suite(path: &str) -> Result<Suite, SuiteError> {
    let target = normalise_path(path);
    let is_file = fs::metadata(&target).map(|m| m.is_file()).unwrap_or(false);
    if !is_file {
        return Err(SuiteError(format!("suite file not found: {target}")));
    }
    let suffix = py_lower(&path_suffix(&target));
    if suffix == ".toml" {
        let bytes = fs::read(&target).map_err(|exc| {
            SuiteError(format!(
                "{target}: invalid TOML: {}",
                os_error_message(&exc, &target)
            ))
        })?;
        let text = match String::from_utf8(bytes) {
            Ok(t) => t,
            Err(e) => {
                let msg = crate::pytext::decode_utf8_sig(e.as_bytes()).unwrap_err();
                return Err(SuiteError(format!("{target}: invalid TOML: {msg}")));
            }
        };
        let text = universal_newlines(&text);
        let data = toml::parse(&text)
            .map_err(|exc| SuiteError(format!("{target}: invalid TOML: {exc}")))?;
        return parse_suite(&data, &path_stem(&target));
    }
    if suffix != ".json" && !suffix.is_empty() {
        return Err(SuiteError(format!(
            "unsupported suite format {}; use .json (or .toml on Python 3.11+)",
            py_repr_str(&suffix)
        )));
    }
    let bytes = fs::read(&target).map_err(|exc| {
        SuiteError(format!(
            "cannot read suite {target}: {}",
            os_error_message(&exc, &target)
        ))
    })?;
    let text = match String::from_utf8(bytes) {
        Ok(t) => t,
        Err(e) => {
            let msg = crate::pytext::decode_utf8_sig(e.as_bytes()).unwrap_err();
            return Err(SuiteError(format!("cannot read suite {target}: {msg}")));
        }
    };
    let text = universal_newlines(&text);
    load_suite_text(&text, &target, &path_stem(&target))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn base_suite() -> JsonValue {
        json::parse(
            r#"{
            "name": "demo",
            "cases": [
                {
                    "id": "c1",
                    "input": "hello",
                    "expect": {
                        "must_call_tools": ["lookup"],
                        "forbid_tools": ["delete"],
                        "json_schema_keys": ["answer", "meta.source"],
                        "regex_match": ["hi"],
                        "forbid_regex": ["sorry"],
                        "max_chars": 100
                    }
                }
            ]
        }"#,
        )
        .unwrap()
    }

    #[test]
    fn parses_full_case() {
        let suite = parse_suite(&base_suite(), "suite").unwrap();
        assert_eq!(suite.name, "demo");
        let case = &suite.cases[0];
        assert_eq!(case.id, "c1");
        assert_eq!(case.input, "hello");
        assert_eq!(case.expect.must_call_tools, vec!["lookup"]);
        assert_eq!(case.expect.forbid_tools, vec!["delete"]);
        assert_eq!(
            case.expect.json_schema_keys,
            SchemaKeys::List(vec!["answer".to_string(), "meta.source".to_string()])
        );
        assert_eq!(case.expect.max_chars, Some(100));
        assert_eq!(
            case.expect.to_dict().get("max_chars").unwrap(),
            &JsonValue::Int(100)
        );
    }

    #[test]
    fn merges_defaults() {
        let data = json::parse(
            r#"{"name": "d", "defaults": {"forbid_regex": ["as an AI"], "max_chars": 50}, "cases": [{"id": "a", "expect": {"max_chars": 20}}, {"id": "b"}]}"#,
        )
        .unwrap();
        let suite = parse_suite(&data, "suite").unwrap();
        assert_eq!(suite.cases[0].expect.max_chars, Some(20));
        assert_eq!(suite.cases[0].expect.forbid_regex, vec!["as an AI"]);
        assert_eq!(suite.cases[1].expect.max_chars, Some(50));
    }

    #[test]
    fn parses_typed_json_schema() {
        let data = json::parse(
            r#"{"name": "typed", "cases": [{"id": "a", "expect": {"json_schema_keys": {"answer": "string", "n": "integer", "ok": "any"}}}]}"#,
        )
        .unwrap();
        let suite = parse_suite(&data, "suite").unwrap();
        assert_eq!(
            suite.cases[0].expect.json_schema_keys,
            SchemaKeys::Typed(vec![
                ("answer".to_string(), "string".to_string()),
                ("n".to_string(), "integer".to_string()),
                ("ok".to_string(), "any".to_string()),
            ])
        );
    }

    #[test]
    fn validation_errors() {
        let cases: &[(&str, &str)] = &[
            ("pop_cases", "non-empty 'cases'"),
            ("empty_cases", "non-empty 'cases'"),
            ("pop_id", "id is required"),
            ("dup_id", "duplicate case id"),
            ("input_num", "input must be a string"),
            ("unknown_rule", "unknown assertion"),
            ("must_call_not_list", "list of non-empty strings"),
            ("max_zero", "positive integer"),
            ("max_true", "positive integer"),
            ("bad_regex", "invalid regex"),
            ("bad_type", "unknown type"),
            ("schema_num", "json_schema_keys must be"),
        ];
        for (mutation, message) in cases {
            let mut data = base_suite();
            let JsonValue::Object(root) = &mut data else {
                unreachable!()
            };
            let cases_idx = root.iter().position(|(k, _)| k == "cases").unwrap();
            let JsonValue::Array(cases) = &mut root[cases_idx].1 else {
                unreachable!()
            };
            let JsonValue::Object(case0) = &mut cases[0] else {
                unreachable!()
            };
            match *mutation {
                "pop_cases" => {
                    root.retain(|(k, _)| k != "cases");
                }
                "empty_cases" => {
                    cases.clear();
                }
                "pop_id" => {
                    case0.retain(|(k, _)| k != "id");
                }
                "dup_id" => {
                    let dup = cases[0].clone();
                    cases.push(dup);
                }
                "input_num" => obj_set(case0, "input", JsonValue::Int(123)),
                "unknown_rule" => {
                    obj_set(
                        case0,
                        "expect",
                        json::parse(r#"{"unknown_rule": []}"#).unwrap(),
                    );
                }
                "must_call_not_list" => obj_set(
                    case0,
                    "expect",
                    json::parse(r#"{"must_call_tools": "lookup"}"#).unwrap(),
                ),
                "max_zero" => {
                    obj_set(case0, "expect", json::parse(r#"{"max_chars": 0}"#).unwrap());
                }
                "max_true" => {
                    obj_set(
                        case0,
                        "expect",
                        json::parse(r#"{"max_chars": true}"#).unwrap(),
                    );
                }
                "bad_regex" => obj_set(
                    case0,
                    "expect",
                    json::parse(r#"{"json_schema_keys": ["ok"], "regex_match": ["("]}"#).unwrap(),
                ),
                "bad_type" => obj_set(
                    case0,
                    "expect",
                    json::parse(r#"{"json_schema_keys": {"a": "str"}}"#).unwrap(),
                ),
                "schema_num" => obj_set(
                    case0,
                    "expect",
                    json::parse(r#"{"json_schema_keys": 5}"#).unwrap(),
                ),
                _ => unreachable!(),
            }
            let err = parse_suite(&data, "suite").unwrap_err();
            assert!(
                err.0.contains(message),
                "expected {message:?} in {:?}",
                err.0
            );
        }
    }

    #[test]
    fn rejects_non_object() {
        let data = json::parse(r#"["not", "an", "object"]"#).unwrap();
        assert!(parse_suite(&data, "suite").is_err());
    }

    #[test]
    fn load_suite_text_and_default_name() {
        let suite = load_suite_text(r#"{"cases": [{"id": "x"}]}"#, "<suite>", "my-suite").unwrap();
        assert_eq!(suite.name, "my-suite");
        assert_eq!(suite.cases[0].id, "x");
        assert!(load_suite_text("{", "<suite>", "suite").is_err());
        let err = load_suite_text("{not json", "bad.json", "suite").unwrap_err();
        assert!(err.0.contains("invalid JSON"));
    }
}
