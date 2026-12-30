//! Data models for prompt-snap suites, cassettes and results.

use std::collections::HashMap;

use crate::json::JsonValue;
use crate::pyfmt::round1;

pub const ASSERTION_NAMES: [&str; 6] = [
    "must_call_tools",
    "forbid_tools",
    "json_schema_keys",
    "regex_match",
    "forbid_regex",
    "max_chars",
];

pub const JSON_TYPES: [&str; 8] = [
    "string", "number", "integer", "boolean", "array", "object", "null", "any",
];

/// `json_schema_keys`: a list of key paths, or an ordered `{key: type}` map.
#[derive(Debug, Clone, PartialEq)]
pub enum SchemaKeys {
    List(Vec<String>),
    Typed(Vec<(String, String)>),
}

impl Default for SchemaKeys {
    fn default() -> Self {
        SchemaKeys::List(Vec::new())
    }
}

impl SchemaKeys {
    pub fn is_empty(&self) -> bool {
        match self {
            SchemaKeys::List(items) => items.is_empty(),
            SchemaKeys::Typed(entries) => entries.is_empty(),
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct Expectation {
    pub must_call_tools: Vec<String>,
    pub forbid_tools: Vec<String>,
    pub json_schema_keys: SchemaKeys,
    pub regex_match: Vec<String>,
    pub forbid_regex: Vec<String>,
    pub max_chars: Option<i64>,
}

impl Expectation {
    pub fn to_dict(&self) -> JsonValue {
        let schema = match &self.json_schema_keys {
            SchemaKeys::List(items) => {
                JsonValue::Array(items.iter().map(|s| JsonValue::Str(s.clone())).collect())
            }
            SchemaKeys::Typed(entries) => JsonValue::Object(
                entries
                    .iter()
                    .map(|(k, v)| (k.clone(), JsonValue::Str(v.clone())))
                    .collect(),
            ),
        };
        JsonValue::Object(vec![
            (
                "must_call_tools".to_string(),
                str_array(&self.must_call_tools),
            ),
            ("forbid_tools".to_string(), str_array(&self.forbid_tools)),
            ("json_schema_keys".to_string(), schema),
            ("regex_match".to_string(), str_array(&self.regex_match)),
            ("forbid_regex".to_string(), str_array(&self.forbid_regex)),
            (
                "max_chars".to_string(),
                match self.max_chars {
                    Some(v) => JsonValue::Int(v),
                    None => JsonValue::Null,
                },
            ),
        ])
    }
}

pub fn str_array(items: &[String]) -> JsonValue {
    JsonValue::Array(items.iter().map(|s| JsonValue::Str(s.clone())).collect())
}

#[derive(Debug, Clone)]
pub struct Case {
    pub id: String,
    pub input: String,
    pub description: String,
    pub expect: Expectation,
    pub tags: Vec<String>,
}

impl Case {
    pub fn to_dict(&self) -> JsonValue {
        JsonValue::Object(vec![
            ("id".to_string(), JsonValue::Str(self.id.clone())),
            ("input".to_string(), JsonValue::Str(self.input.clone())),
            (
                "description".to_string(),
                JsonValue::Str(self.description.clone()),
            ),
            ("tags".to_string(), str_array(&self.tags)),
            ("expect".to_string(), self.expect.to_dict()),
        ])
    }
}

#[derive(Debug, Clone)]
pub struct Suite {
    pub name: String,
    pub cases: Vec<Case>,
    pub version: String,
    pub description: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Failure {
    pub assertion: String,
    pub message: String,
    pub expected: String,
    pub actual: String,
}

impl Failure {
    pub fn new(
        assertion: impl Into<String>,
        message: impl Into<String>,
        expected: impl Into<String>,
        actual: impl Into<String>,
    ) -> Failure {
        Failure {
            assertion: assertion.into(),
            message: message.into(),
            expected: expected.into(),
            actual: actual.into(),
        }
    }

    pub fn blank(assertion: impl Into<String>, message: impl Into<String>) -> Failure {
        Failure::new(assertion, message, "", "")
    }

    pub fn to_dict(&self) -> JsonValue {
        JsonValue::Object(vec![
            (
                "assertion".to_string(),
                JsonValue::Str(self.assertion.clone()),
            ),
            ("message".to_string(), JsonValue::Str(self.message.clone())),
            (
                "expected".to_string(),
                JsonValue::Str(self.expected.clone()),
            ),
            ("actual".to_string(), JsonValue::Str(self.actual.clone())),
        ])
    }
}

#[derive(Debug, Clone)]
pub struct CaseResult {
    pub case_id: String,
    pub passed: bool,
    pub failures: Vec<Failure>,
    pub checks_total: i64,
    pub checks_passed: i64,
}

impl CaseResult {
    pub fn to_dict(&self) -> JsonValue {
        JsonValue::Object(vec![
            ("case_id".to_string(), JsonValue::Str(self.case_id.clone())),
            ("passed".to_string(), JsonValue::Bool(self.passed)),
            (
                "checks_total".to_string(),
                JsonValue::Int(self.checks_total),
            ),
            (
                "checks_passed".to_string(),
                JsonValue::Int(self.checks_passed),
            ),
            (
                "failures".to_string(),
                JsonValue::Array(self.failures.iter().map(|f| f.to_dict()).collect()),
            ),
        ])
    }
}

#[derive(Debug, Clone)]
pub struct EvalResult {
    pub suite_name: String,
    pub label: String,
    pub source: String,
    pub cases: Vec<CaseResult>,
    pub extra_case_ids: Vec<String>,
}

impl EvalResult {
    pub fn total(&self) -> i64 {
        self.cases.len() as i64
    }

    pub fn passed(&self) -> i64 {
        self.cases.iter().filter(|c| c.passed).count() as i64
    }

    pub fn failed(&self) -> i64 {
        self.cases.iter().filter(|c| !c.passed).count() as i64
    }

    pub fn pass_rate(&self) -> f64 {
        if self.cases.is_empty() {
            return 0.0;
        }
        round1(100.0 * self.passed() as f64 / self.total() as f64)
    }

    pub fn failures_count(&self) -> i64 {
        self.cases.iter().map(|c| c.failures.len() as i64).sum()
    }

    pub fn to_dict(&self) -> JsonValue {
        JsonValue::Object(vec![
            ("suite".to_string(), JsonValue::Str(self.suite_name.clone())),
            ("cassette".to_string(), JsonValue::Str(self.label.clone())),
            ("source".to_string(), JsonValue::Str(self.source.clone())),
            (
                "summary".to_string(),
                JsonValue::Object(vec![
                    ("total".to_string(), JsonValue::Int(self.total())),
                    ("passed".to_string(), JsonValue::Int(self.passed())),
                    ("failed".to_string(), JsonValue::Int(self.failed())),
                    ("pass_rate".to_string(), JsonValue::Float(self.pass_rate())),
                    (
                        "failures".to_string(),
                        JsonValue::Int(self.failures_count()),
                    ),
                ]),
            ),
            (
                "extra_case_ids".to_string(),
                str_array(&self.extra_case_ids),
            ),
            (
                "cases".to_string(),
                JsonValue::Array(self.cases.iter().map(|c| c.to_dict()).collect()),
            ),
        ])
    }
}

#[derive(Debug, Clone)]
pub struct CaseDelta {
    pub case_id: String,
    pub base_passed: bool,
    pub head_passed: bool,
    pub base_failures: Vec<Failure>,
    pub head_failures: Vec<Failure>,
}

impl CaseDelta {
    pub fn to_dict(&self) -> JsonValue {
        JsonValue::Object(vec![
            ("case_id".to_string(), JsonValue::Str(self.case_id.clone())),
            ("base_passed".to_string(), JsonValue::Bool(self.base_passed)),
            ("head_passed".to_string(), JsonValue::Bool(self.head_passed)),
            (
                "base_failures".to_string(),
                JsonValue::Array(self.base_failures.iter().map(|f| f.to_dict()).collect()),
            ),
            (
                "head_failures".to_string(),
                JsonValue::Array(self.head_failures.iter().map(|f| f.to_dict()).collect()),
            ),
        ])
    }
}

#[derive(Debug, Clone)]
pub struct CompareResult {
    pub suite_name: String,
    pub base: EvalResult,
    pub head: EvalResult,
    pub regressions: Vec<CaseDelta>,
    pub fixes: Vec<CaseDelta>,
    pub unchanged_pass: Vec<String>,
    pub unchanged_fail: Vec<CaseDelta>,
}

impl CompareResult {
    pub fn pass_rate_delta(&self) -> f64 {
        round1(self.head.pass_rate() - self.base.pass_rate())
    }

    pub fn ok(&self) -> bool {
        self.regressions.is_empty()
    }

    pub fn to_dict(&self) -> JsonValue {
        JsonValue::Object(vec![
            ("suite".to_string(), JsonValue::Str(self.suite_name.clone())),
            ("base".to_string(), self.base.to_dict()),
            ("head".to_string(), self.head.to_dict()),
            (
                "summary".to_string(),
                JsonValue::Object(vec![
                    (
                        "base_pass_rate".to_string(),
                        JsonValue::Float(self.base.pass_rate()),
                    ),
                    (
                        "head_pass_rate".to_string(),
                        JsonValue::Float(self.head.pass_rate()),
                    ),
                    (
                        "pass_rate_delta".to_string(),
                        JsonValue::Float(self.pass_rate_delta()),
                    ),
                    (
                        "base_passed".to_string(),
                        JsonValue::Int(self.base.passed()),
                    ),
                    (
                        "head_passed".to_string(),
                        JsonValue::Int(self.head.passed()),
                    ),
                    ("total".to_string(), JsonValue::Int(self.base.total())),
                    (
                        "regressions".to_string(),
                        JsonValue::Int(self.regressions.len() as i64),
                    ),
                    ("fixes".to_string(), JsonValue::Int(self.fixes.len() as i64)),
                    (
                        "unchanged_pass".to_string(),
                        JsonValue::Int(self.unchanged_pass.len() as i64),
                    ),
                    (
                        "unchanged_fail".to_string(),
                        JsonValue::Int(self.unchanged_fail.len() as i64),
                    ),
                    ("regression".to_string(), JsonValue::Bool(!self.ok())),
                ]),
            ),
            (
                "regressions".to_string(),
                JsonValue::Array(self.regressions.iter().map(|d| d.to_dict()).collect()),
            ),
            (
                "fixes".to_string(),
                JsonValue::Array(self.fixes.iter().map(|d| d.to_dict()).collect()),
            ),
            (
                "unchanged_pass".to_string(),
                str_array(&self.unchanged_pass),
            ),
            (
                "unchanged_fail".to_string(),
                JsonValue::Array(self.unchanged_fail.iter().map(|d| d.to_dict()).collect()),
            ),
        ])
    }
}

/// Ordered map of `case_id -> response` (`dict` insertion order; setting an existing key
/// keeps its position, like Python's `dict`).
#[derive(Debug, Clone, Default)]
pub struct RecordMap {
    entries: Vec<(String, JsonValue)>,
    index: HashMap<String, usize>,
}

impl RecordMap {
    pub fn new() -> RecordMap {
        RecordMap::default()
    }

    pub fn set(&mut self, key: String, value: JsonValue) {
        if let Some(&idx) = self.index.get(&key) {
            self.entries[idx].1 = value;
        } else {
            self.index.insert(key.clone(), self.entries.len());
            self.entries.push((key, value));
        }
    }

    pub fn get(&self, key: &str) -> Option<&JsonValue> {
        self.index.get(key).map(|&idx| &self.entries[idx].1)
    }

    pub fn contains_key(&self, key: &str) -> bool {
        self.index.contains_key(key)
    }

    pub fn keys(&self) -> impl Iterator<Item = &str> {
        self.entries.iter().map(|(k, _)| k.as_str())
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    pub fn iter(&self) -> impl Iterator<Item = (&str, &JsonValue)> {
        self.entries.iter().map(|(k, v)| (k.as_str(), v))
    }
}
