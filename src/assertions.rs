//! Run a case's expectations against a single recorded/adaptive response.

use std::cell::RefCell;
use std::collections::HashMap;

use regex::Regex;

use crate::json::{self, JsonValue};
use crate::models::{Case, CaseResult, Failure, SchemaKeys};
use crate::pytext::{char_len, py_strip, py_truthy, take_chars};

thread_local! {
    static REGEX_CACHE: RefCell<HashMap<String, Result<Regex, String>>> = RefCell::new(HashMap::new());
}

fn with_regex<R>(pattern: &str, f: impl FnOnce(Result<&Regex, &str>) -> R) -> R {
    REGEX_CACHE.with(|cache| {
        let mut map = cache.borrow_mut();
        if !map.contains_key(pattern) {
            let compiled = Regex::new(pattern).map_err(|e| {
                e.to_string()
                    .lines()
                    .map(|l| l.trim())
                    .filter(|l| !l.is_empty())
                    .collect::<Vec<_>>()
                    .join(" ")
            });
            map.insert(pattern.to_string(), compiled);
        }
        match map.get(pattern) {
            Some(Ok(re)) => f(Ok(re)),
            Some(Err(msg)) => f(Err(msg.as_str())),
            None => unreachable!(),
        }
    })
}

/// Python `re.search(pattern, text)` (cached compilation).
fn regex_search(pattern: &str, text: &str) -> bool {
    with_regex(pattern, |compiled| match compiled {
        Ok(re) => re.is_match(text),
        Err(_) => false,
    })
}

/// Compile a pattern through the shared cache; returns the error text when invalid.
pub fn regex_error(pattern: &str) -> Option<String> {
    with_regex(pattern, |compiled| match compiled {
        Ok(_) => None,
        Err(msg) => Some(msg.to_string()),
    })
}

/// Extract tool names from a response's `tool_calls` list.
pub fn called_tool_names(response: &JsonValue) -> Vec<String> {
    let mut names: Vec<String> = Vec::new();
    let Some(calls) = response.get("tool_calls") else {
        return names;
    };
    if !py_truthy(calls) {
        return names;
    }
    let JsonValue::Array(items) = calls else {
        return names;
    };
    for call in items {
        match call {
            JsonValue::Str(s) => names.push(s.clone()),
            JsonValue::Object(_) => {
                let name = call
                    .get("name")
                    .filter(|v| py_truthy(v))
                    .or_else(|| call.get("tool").filter(|v| py_truthy(v)));
                let mut chosen: Option<&JsonValue> = name;
                if chosen.is_none() {
                    if let Some(JsonValue::Object(_)) = call.get("function") {
                        if let Some(func_name) = call.get("function").and_then(|f| f.get("name")) {
                            chosen = Some(func_name);
                        }
                    }
                }
                if let Some(JsonValue::Str(s)) = chosen {
                    if !s.is_empty() {
                        names.push(s.clone());
                    }
                }
            }
            _ => {}
        }
    }
    names
}

pub fn output_text(response: &JsonValue) -> String {
    if let Some(JsonValue::Str(s)) = response.get("text") {
        return s.clone();
    }
    if let Some(value) = response.get("json") {
        if !matches!(value, JsonValue::Null) {
            return json::dump_spaced(value);
        }
    }
    String::new()
}

/// `(is_json, value)`: structured output from `response.json`, or JSON text when it
/// starts with `{` or `[`.
pub fn output_json(response: &JsonValue) -> Option<JsonValue> {
    if let Some(value) = response.get("json") {
        if !matches!(value, JsonValue::Null) {
            return Some(value.clone());
        }
    }
    if let Some(JsonValue::Str(text)) = response.get("text") {
        let stripped = py_strip(text);
        if stripped.starts_with('{') || stripped.starts_with('[') {
            return json::parse(stripped).ok();
        }
    }
    None
}

pub fn get_dotted<'a>(obj: &'a JsonValue, dotted: &str) -> Option<&'a JsonValue> {
    let mut current = obj;
    for part in dotted.split('.') {
        match current {
            JsonValue::Object(entries) => match entries.iter().find(|(k, _)| k == part) {
                Some((_, v)) => current = v,
                None => return None,
            },
            _ => return None,
        }
    }
    Some(current)
}

/// Human/JSON name for a JSON value's type.
pub fn json_type_name(value: &JsonValue) -> &'static str {
    match value {
        JsonValue::Null => "null",
        JsonValue::Bool(_) => "boolean",
        JsonValue::Int(_) | JsonValue::BigInt(_) => "integer",
        JsonValue::Float(_) => "number",
        JsonValue::Str(_) => "string",
        JsonValue::Array(_) => "array",
        JsonValue::Object(_) => "object",
    }
}

pub fn type_matches(value: &JsonValue, expected: &str) -> bool {
    match expected {
        "any" => true,
        "string" => matches!(value, JsonValue::Str(_)),
        "number" => matches!(
            value,
            JsonValue::Int(_) | JsonValue::BigInt(_) | JsonValue::Float(_)
        ),
        "integer" => matches!(value, JsonValue::Int(_) | JsonValue::BigInt(_)),
        "boolean" => matches!(value, JsonValue::Bool(_)),
        "array" => matches!(value, JsonValue::Array(_)),
        "object" => matches!(value, JsonValue::Object(_)),
        "null" => matches!(value, JsonValue::Null),
        _ => false,
    }
}

fn truncate(text: &str, limit: usize) -> String {
    if char_len(text) <= limit {
        text.to_string()
    } else {
        format!("{}…", take_chars(text, limit - 1))
    }
}

fn joined_or_none(called: &[String]) -> String {
    if called.is_empty() {
        "none".to_string()
    } else {
        called.join(", ")
    }
}

/// Evaluate every expectation in `case.expect` against `response`.
pub fn evaluate_response(case: &Case, response: &JsonValue) -> CaseResult {
    let expect = &case.expect;
    let mut failures: Vec<Failure> = Vec::new();
    let mut checks_total: i64 = 0;
    let mut checks_failed: i64 = 0;

    // 1) tool calls
    let called = called_tool_names(response);
    let called_text = joined_or_none(&called);
    for tool in &expect.must_call_tools {
        checks_total += 1;
        if !called.iter().any(|c| c == tool) {
            checks_failed += 1;
            failures.push(Failure::new(
                "must_call_tools",
                format!(
                    "missing required tool call '{}' (called: {})",
                    tool, called_text
                ),
                tool.clone(),
                called_text.clone(),
            ));
        }
    }
    for tool in &expect.forbid_tools {
        checks_total += 1;
        if called.iter().any(|c| c == tool) {
            checks_failed += 1;
            failures.push(Failure::new(
                "forbid_tools",
                format!("forbidden tool '{}' was called", tool),
                format!("not {}", tool),
                called_text.clone(),
            ));
        }
    }

    // 2) JSON schema keys
    match &expect.json_schema_keys {
        SchemaKeys::List(keys) if !keys.is_empty() => {
            let payload = output_json(response);
            for key in keys {
                checks_total += 1;
                let Some(payload) = &payload else {
                    checks_failed += 1;
                    failures.push(Failure::new(
                        "json_schema_keys",
                        format!("response is not valid JSON; expected key '{}'", key),
                        key.clone(),
                        truncate(&output_text(response), 120),
                    ));
                    continue;
                };
                if get_dotted(payload, key).is_none() {
                    checks_failed += 1;
                    failures.push(Failure::new(
                        "json_schema_keys",
                        format!("missing JSON key '{}'", key),
                        key.clone(),
                        truncate(&output_text(response), 120),
                    ));
                }
            }
        }
        SchemaKeys::Typed(entries) if !entries.is_empty() => {
            let payload = output_json(response);
            for (key, expected_type) in entries {
                checks_total += 1;
                let expected_label = format!("{}: {}", key, expected_type);
                let Some(payload) = &payload else {
                    checks_failed += 1;
                    failures.push(Failure::new(
                        "json_schema_keys",
                        format!(
                            "response is not valid JSON; expected key '{}' ({})",
                            key, expected_type
                        ),
                        expected_label,
                        truncate(&output_text(response), 120),
                    ));
                    continue;
                };
                match get_dotted(payload, key) {
                    None => {
                        checks_failed += 1;
                        failures.push(Failure::new(
                            "json_schema_keys",
                            format!("missing JSON key '{}'", key),
                            expected_label,
                            truncate(&output_text(response), 120),
                        ));
                    }
                    Some(value) if !type_matches(value, expected_type) => {
                        checks_failed += 1;
                        let actual_type = json_type_name(value);
                        failures.push(Failure::new(
                            "json_schema_keys",
                            format!(
                                "JSON key '{}' has type {}, expected {}",
                                key, actual_type, expected_type
                            ),
                            expected_label,
                            format!("{}: {}", key, actual_type),
                        ));
                    }
                    Some(_) => {}
                }
            }
        }
        _ => {}
    }

    // 3) regex checks
    let text = output_text(response);
    for pattern in &expect.regex_match {
        checks_total += 1;
        if !regex_search(pattern, &text) {
            checks_failed += 1;
            failures.push(Failure::new(
                "regex_match",
                format!("text does not match /{}/", pattern),
                format!("/{}/", pattern),
                truncate(&text, 120),
            ));
        }
    }
    for pattern in &expect.forbid_regex {
        checks_total += 1;
        if regex_search(pattern, &text) {
            checks_failed += 1;
            failures.push(Failure::new(
                "forbid_regex",
                format!("text matches forbidden pattern /{}/", pattern),
                format!("no /{}/", pattern),
                truncate(&text, 120),
            ));
        }
    }

    // 4) length
    if let Some(limit) = expect.max_chars {
        checks_total += 1;
        let len = char_len(&text) as i64;
        if len > limit {
            checks_failed += 1;
            failures.push(Failure::new(
                "max_chars",
                format!("response is {} chars, limit is {}", len, limit),
                format!("<= {} chars", limit),
                format!("{} chars", len),
            ));
        }
    }

    let checks_passed = if checks_total == 0 {
        // A case with no assertions still needs a recorded response.
        checks_total = 1;
        1
    } else {
        checks_total - checks_failed
    };
    CaseResult {
        case_id: case.id.clone(),
        passed: failures.is_empty(),
        failures,
        checks_total,
        checks_passed,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::json::parse;
    use crate::models::{Expectation, SchemaKeys};

    fn case(expect: Expectation) -> Case {
        Case {
            id: "case-1".to_string(),
            input: "q".to_string(),
            description: String::new(),
            expect,
            tags: Vec::new(),
        }
    }

    fn resp(text: &str) -> JsonValue {
        parse(text).unwrap()
    }

    fn failed_assertions(result: &CaseResult) -> Vec<&str> {
        result
            .failures
            .iter()
            .map(|f| f.assertion.as_str())
            .collect()
    }

    #[test]
    fn called_tool_names_variants() {
        let response = resp(
            r#"{"tool_calls": ["string_tool", {"name": "dict_tool"}, {"tool": "legacy_tool"}, {"function": {"name": "openai_tool", "arguments": "{}"}}, {"arguments": {}}]}"#,
        );
        assert_eq!(
            called_tool_names(&response),
            vec!["string_tool", "dict_tool", "legacy_tool", "openai_tool"]
        );
        assert!(called_tool_names(&resp("{}")).is_empty());
        assert!(called_tool_names(&resp(r#"{"tool_calls": "nope"}"#)).is_empty());
    }

    #[test]
    fn output_text_and_json() {
        assert_eq!(output_text(&resp(r#"{"text": "hello"}"#)), "hello");
        assert_eq!(output_text(&resp(r#"{"json": {"a": 1}}"#)), "{\"a\": 1}");
        assert_eq!(output_text(&resp("{}")), "");
        assert_eq!(
            output_json(&resp(r#"{"json": {"a": 1}}"#)),
            Some(resp(r#"{"a": 1}"#))
        );
        assert_eq!(
            output_json(&resp(r#"{"text": "{\"a\": 2}"}"#)),
            Some(resp(r#"{"a": 2}"#))
        );
        assert_eq!(
            output_json(&resp(r#"{"text": "[1, 2]"}"#)),
            Some(resp("[1, 2]"))
        );
        assert_eq!(output_json(&resp(r#"{"text": "{broken"}"#)), None);
        assert_eq!(output_json(&resp(r#"{"text": "plain text"}"#)), None);
    }

    #[test]
    fn get_dotted_and_types() {
        assert_eq!(
            get_dotted(&resp(r#"{"a": {"b": {"c": 3}}}"#), "a.b.c"),
            Some(&JsonValue::Int(3))
        );
        assert!(get_dotted(&resp(r#"{"a": 1}"#), "a.b").is_none());
        assert!(get_dotted(&resp("[1, 2]"), "a").is_none());
        let checks: &[(JsonValue, &str, bool)] = &[
            (JsonValue::Str("s".into()), "string", true),
            (JsonValue::Int(1), "string", false),
            (JsonValue::Int(1), "number", true),
            (JsonValue::Float(1.5), "number", true),
            (JsonValue::Bool(true), "number", false),
            (JsonValue::Bool(true), "boolean", true),
            (JsonValue::Int(1), "boolean", false),
            (JsonValue::Int(3), "integer", true),
            (JsonValue::Bool(true), "integer", false),
            (JsonValue::Array(vec![]), "array", true),
            (JsonValue::Object(vec![]), "object", true),
            (JsonValue::Null, "null", true),
            (JsonValue::Int(123), "any", true),
        ];
        for (value, expected, ok) in checks {
            assert_eq!(type_matches(value, expected), *ok, "{value:?} {expected}");
        }
    }

    #[test]
    fn must_call_and_forbid_tools() {
        let c = case(Expectation {
            must_call_tools: vec!["lookup".into(), "reply".into()],
            ..Expectation::default()
        });
        let result = evaluate_response(
            &c,
            &resp(r#"{"text": "x", "tool_calls": [{"name": "lookup"}, {"name": "reply"}]}"#),
        );
        assert!(result.passed);
        assert_eq!(result.checks_total, 2);
        assert_eq!(result.checks_passed, 2);

        let c = case(Expectation {
            must_call_tools: vec!["lookup".into(), "check".into()],
            ..Expectation::default()
        });
        let result = evaluate_response(
            &c,
            &resp(r#"{"text": "x", "tool_calls": [{"name": "lookup"}]}"#),
        );
        assert!(!result.passed);
        assert_eq!(failed_assertions(&result), vec!["must_call_tools"]);
        assert!(result.failures[0].message.contains("check"));
        assert_eq!(result.failures[0].actual, "lookup");
        assert_eq!((result.checks_total, result.checks_passed), (2, 1));

        let c = case(Expectation {
            must_call_tools: vec!["lookup".into()],
            ..Expectation::default()
        });
        let result = evaluate_response(&c, &resp(r#"{"text": "no tools"}"#));
        assert!(!result.passed);
        assert_eq!(result.failures[0].actual, "none");

        let c = case(Expectation {
            forbid_tools: vec!["issue_refund".into(), "delete_account".into()],
            ..Expectation::default()
        });
        let ok = evaluate_response(
            &c,
            &resp(r#"{"text": "x", "tool_calls": [{"name": "lookup"}]}"#),
        );
        assert!(ok.passed && ok.checks_total == 2);
        let bad = evaluate_response(
            &c,
            &resp(r#"{"text": "x", "tool_calls": [{"name": "issue_refund"}]}"#),
        );
        assert!(!bad.passed);
        assert_eq!(failed_assertions(&bad), vec!["forbid_tools"]);
        assert!(bad.failures[0].message.contains("issue_refund"));
    }

    #[test]
    fn json_schema_assertions() {
        let c = case(Expectation {
            json_schema_keys: SchemaKeys::List(vec!["answer".into(), "meta.source".into()]),
            ..Expectation::default()
        });
        let result = evaluate_response(
            &c,
            &resp(r#"{"json": {"answer": "a", "meta": {"source": "kb"}}}"#),
        );
        assert!(result.passed);
        assert_eq!(result.checks_total, 2);

        let c = case(Expectation {
            json_schema_keys: SchemaKeys::List(vec![
                "answer".into(),
                "meta.source".into(),
                "citations".into(),
            ]),
            ..Expectation::default()
        });
        let result = evaluate_response(&c, &resp(r#"{"json": {"answer": "a", "meta": {}}}"#));
        assert!(!result.passed);
        assert_eq!(result.failures.len(), 2);
        assert!(result
            .failures
            .iter()
            .any(|f| f.message.contains("citations")));
        assert!(result
            .failures
            .iter()
            .any(|f| f.message.contains("meta.source")));

        let c = case(Expectation {
            json_schema_keys: SchemaKeys::List(vec!["answer".into()]),
            ..Expectation::default()
        });
        assert!(evaluate_response(&c, &resp(r#"{"text": "{\"answer\": \"42\"}"}"#)).passed);
        let result = evaluate_response(&c, &resp(r#"{"text": "not json at all"}"#));
        assert!(!result.passed);
        assert!(result.failures[0].message.contains("not valid JSON"));

        let c = case(Expectation {
            json_schema_keys: SchemaKeys::Typed(vec![
                ("answer".into(), "string".into()),
                ("confidence".into(), "number".into()),
                ("ok".into(), "boolean".into()),
                ("meta.tags".into(), "array".into()),
            ]),
            ..Expectation::default()
        });
        let result = evaluate_response(
            &c,
            &resp(
                r#"{"json": {"answer": "a", "confidence": 0.9, "ok": true, "meta": {"tags": []}}}"#,
            ),
        );
        assert!(result.passed);
        assert_eq!(result.checks_total, 4);

        let c = case(Expectation {
            json_schema_keys: SchemaKeys::Typed(vec![
                ("answer".into(), "string".into()),
                ("confidence".into(), "number".into()),
                ("needs_human".into(), "boolean".into()),
            ]),
            ..Expectation::default()
        });
        let result = evaluate_response(
            &c,
            &resp(r#"{"json": {"answer": "a", "confidence": true}}"#),
        );
        assert!(!result.passed);
        let messages: String = result
            .failures
            .iter()
            .map(|f| f.message.clone())
            .collect::<Vec<_>>()
            .join(" ");
        assert!(messages.contains("confidence") && messages.contains("boolean, expected number"));
        assert!(messages.contains("missing JSON key 'needs_human'"));
        assert_eq!((result.checks_total, result.checks_passed), (3, 1));

        let c = case(Expectation {
            json_schema_keys: SchemaKeys::Typed(vec![("answer".into(), "string".into())]),
            ..Expectation::default()
        });
        let result = evaluate_response(&c, &resp(r#"{"text": "nope"}"#));
        assert!(!result.passed);
        assert!(result.failures[0].message.contains("not valid JSON"));
    }

    #[test]
    fn regex_and_length_assertions() {
        let c = case(Expectation {
            regex_match: vec!["hello".into(), "(?i)world".into()],
            ..Expectation::default()
        });
        assert!(evaluate_response(&c, &resp(r#"{"text": "hello World"}"#)).passed);
        let result = evaluate_response(&c, &resp(r#"{"text": "hello there"}"#));
        assert!(!result.passed);
        assert_eq!(failed_assertions(&result), vec!["regex_match"]);
        assert!(result.failures[0].message.contains("world"));

        let c = case(Expectation {
            forbid_regex: vec!["(?i)system prompt".into(), "(?i)as an AI".into()],
            ..Expectation::default()
        });
        assert!(evaluate_response(&c, &resp(r#"{"text": "I can help with your order."}"#)).passed);
        let result = evaluate_response(&c, &resp(r#"{"text": "As an AI I cannot..."}"#));
        assert!(!result.passed);
        assert_eq!(failed_assertions(&result), vec!["forbid_regex"]);
        assert!(result.failures[0].actual.starts_with("As an AI"));

        let c = case(Expectation {
            regex_match: vec!["\"answer\"".into()],
            ..Expectation::default()
        });
        assert!(evaluate_response(&c, &resp(r#"{"json": {"answer": "x"}}"#)).passed);

        let c = case(Expectation {
            max_chars: Some(10),
            ..Expectation::default()
        });
        assert!(evaluate_response(&c, &resp(r#"{"text": "xxxxxxxxxx"}"#)).passed);
        let result = evaluate_response(&c, &resp(r#"{"text": "xxxxxxxxxxx"}"#));
        assert!(!result.passed);
        assert_eq!(result.failures[0].assertion, "max_chars");
        assert_eq!(result.failures[0].actual, "11 chars");
    }

    #[test]
    fn combined_and_empty_assertions() {
        let c = case(Expectation {
            must_call_tools: vec!["lookup".into()],
            forbid_tools: vec!["refund".into()],
            json_schema_keys: SchemaKeys::List(vec!["answer".into()]),
            regex_match: vec!["4821".into()],
            forbid_regex: vec!["(?i)sorry".into()],
            max_chars: Some(5),
        });
        let result = evaluate_response(
            &c,
            &resp(
                r#"{"text": "Sorry, nope", "tool_calls": [{"name": "refund"}], "json": {"other": 1}}"#,
            ),
        );
        assert!(!result.passed);
        assert_eq!(
            failed_assertions(&result),
            vec![
                "must_call_tools",
                "forbid_tools",
                "json_schema_keys",
                "regex_match",
                "forbid_regex",
                "max_chars"
            ]
        );
        assert_eq!(result.checks_total, 6);
        assert_eq!(result.checks_passed, 0);

        let result = evaluate_response(
            &case(Expectation::default()),
            &resp(r#"{"text": "anything"}"#),
        );
        assert!(result.passed);
        assert_eq!((result.checks_total, result.checks_passed), (1, 1));
    }

    #[test]
    fn result_serializes() {
        let c = case(Expectation {
            max_chars: Some(3),
            ..Expectation::default()
        });
        let data = evaluate_response(&c, &resp(r#"{"text": "long text"}"#)).to_dict();
        assert_eq!(data.get("case_id").unwrap().as_str(), Some("case-1"));
        assert_eq!(data.get("passed").unwrap(), &JsonValue::Bool(false));
        assert_eq!(
            data.get("failures").unwrap().as_array().unwrap()[0]
                .get("assertion")
                .unwrap()
                .as_str(),
            Some("max_chars")
        );
    }
}
