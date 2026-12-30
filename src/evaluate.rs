//! Evaluate a whole suite against a response source and compare two runs.

use std::collections::{HashMap, HashSet};

use crate::adapter::{run_adapter, Adapter, AdapterError, AdapterOutcome};
use crate::assertions::evaluate_response;
use crate::models::{CaseDelta, CaseResult, CompareResult, EvalResult, Failure, RecordMap, Suite};

/// Evaluate every suite case against `responses` keyed by case id.
pub fn evaluate_suite(
    suite: &Suite,
    responses: &RecordMap,
    label: &str,
    source: &str,
) -> EvalResult {
    let known_ids: HashSet<&str> = suite.cases.iter().map(|c| c.id.as_str()).collect();
    let mut results: Vec<CaseResult> = Vec::with_capacity(suite.cases.len());
    for case in &suite.cases {
        match responses.get(&case.id) {
            Some(response) => results.push(evaluate_response(case, response)),
            None => results.push(CaseResult {
                case_id: case.id.clone(),
                passed: false,
                failures: vec![Failure::new(
                    "cassette",
                    format!("no recorded response for case '{}' in {}", case.id, label),
                    "a cassette record",
                    "missing",
                )],
                checks_total: 1,
                checks_passed: 0,
            }),
        }
    }
    let mut extra: Vec<String> = responses
        .keys()
        .filter(|id| !known_ids.contains(*id))
        .map(|s| s.to_string())
        .collect();
    extra.sort();
    EvalResult {
        suite_name: suite.name.clone(),
        label: label.to_string(),
        source: source.to_string(),
        cases: results,
        extra_case_ids: extra,
    }
}

/// Evaluate a suite by calling a user-supplied adapter function per case.
pub fn evaluate_with_adapter(
    suite: &Suite,
    adapter: &Adapter,
    label: &str,
) -> Result<EvalResult, AdapterError> {
    let case_dicts: Vec<_> = suite.cases.iter().map(|c| c.to_dict()).collect();
    let outcomes = run_adapter(adapter, &case_dicts)?;
    let mut responses = RecordMap::new();
    let mut adapter_errors: Vec<Option<String>> = vec![None; suite.cases.len()];
    for (i, outcome) in outcomes.into_iter().enumerate() {
        if i >= suite.cases.len() {
            break;
        }
        match outcome {
            AdapterOutcome::Response(resp) => responses.set(suite.cases[i].id.clone(), resp),
            AdapterOutcome::Error(msg) => adapter_errors[i] = Some(msg),
        }
    }
    let mut result = evaluate_suite(suite, &responses, label, "adapter");
    for (i, case_result) in result.cases.iter_mut().enumerate() {
        if let Some(error) = &adapter_errors[i] {
            case_result.passed = false;
            case_result.checks_passed = 0;
            case_result.failures = vec![Failure::new(
                "adapter",
                error.clone(),
                "a response dict or string",
                "adapter error",
            )];
            case_result.checks_total = case_result.checks_total.max(1);
        }
    }
    Ok(result)
}

/// Compare two evaluations of the same suite case by case.
pub fn compare_results(base: &EvalResult, head: &EvalResult) -> CompareResult {
    let base_cases: HashMap<&str, &CaseResult> =
        base.cases.iter().map(|c| (c.case_id.as_str(), c)).collect();
    let head_cases: HashMap<&str, &CaseResult> =
        head.cases.iter().map(|c| (c.case_id.as_str(), c)).collect();
    let mut ordered_ids: Vec<String> = head.cases.iter().map(|c| c.case_id.clone()).collect();
    let head_ids: HashSet<&str> = head.cases.iter().map(|c| c.case_id.as_str()).collect();
    for c in &base.cases {
        if !head_ids.contains(c.case_id.as_str()) {
            ordered_ids.push(c.case_id.clone());
        }
    }

    let mut regressions: Vec<CaseDelta> = Vec::new();
    let mut fixes: Vec<CaseDelta> = Vec::new();
    let mut unchanged_pass: Vec<String> = Vec::new();
    let mut unchanged_fail: Vec<CaseDelta> = Vec::new();

    for case_id in &ordered_ids {
        let base_case = base_cases.get(case_id.as_str()).copied();
        let head_case = head_cases.get(case_id.as_str()).copied();
        if base_case.is_none() || head_case.is_none() {
            if base_case.is_none() {
                if let Some(head_case) = head_case {
                    if !head_case.passed {
                        regressions.push(CaseDelta {
                            case_id: case_id.clone(),
                            base_passed: true,
                            head_passed: false,
                            base_failures: Vec::new(),
                            head_failures: head_case.failures.clone(),
                        });
                    }
                }
            }
            continue;
        }
        let base_case = base_case.unwrap();
        let head_case = head_case.unwrap();
        let delta = CaseDelta {
            case_id: case_id.clone(),
            base_passed: base_case.passed,
            head_passed: head_case.passed,
            base_failures: base_case.failures.clone(),
            head_failures: head_case.failures.clone(),
        };
        if base_case.passed && !head_case.passed {
            regressions.push(delta);
        } else if !base_case.passed && head_case.passed {
            fixes.push(delta);
        } else if base_case.passed && head_case.passed {
            unchanged_pass.push(case_id.clone());
        } else {
            unchanged_fail.push(delta);
        }
    }

    let suite_name = if head.suite_name.is_empty() {
        base.suite_name.clone()
    } else {
        head.suite_name.clone()
    };
    CompareResult {
        suite_name,
        base: base.clone(),
        head: head.clone(),
        regressions,
        fixes,
        unchanged_pass,
        unchanged_fail,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::json::{self, JsonValue};
    use crate::models::{Case, Expectation, SchemaKeys};

    fn suite() -> Suite {
        Suite {
            name: "demo".to_string(),
            cases: vec![
                Case {
                    id: "a".to_string(),
                    input: String::new(),
                    description: String::new(),
                    expect: Expectation {
                        regex_match: vec!["hi".into()],
                        ..Expectation::default()
                    },
                    tags: Vec::new(),
                },
                Case {
                    id: "b".to_string(),
                    input: String::new(),
                    description: String::new(),
                    expect: Expectation {
                        must_call_tools: vec!["lookup".into()],
                        ..Expectation::default()
                    },
                    tags: Vec::new(),
                },
            ],
            version: "1".to_string(),
            description: String::new(),
        }
    }

    fn responses(pairs: &[(&str, &str)]) -> RecordMap {
        let mut map = RecordMap::new();
        for (k, v) in pairs {
            map.set(k.to_string(), json::parse(v).unwrap());
        }
        map
    }

    #[test]
    fn evaluate_suite_all_pass() {
        let result = evaluate_suite(
            &suite(),
            &responses(&[
                ("a", r#"{"text": "hi there"}"#),
                ("b", r#"{"tool_calls": ["lookup"]}"#),
            ]),
            "v1",
            "c.jsonl",
        );
        assert_eq!(
            (result.total(), result.passed(), result.failed()),
            (2, 2, 0)
        );
        assert_eq!(result.pass_rate(), 100.0);
        assert_eq!(result.label, "v1");
        assert_eq!(result.failures_count(), 0);
    }

    #[test]
    fn evaluate_suite_missing_record_is_failure() {
        let result = evaluate_suite(
            &suite(),
            &responses(&[("a", r#"{"text": "hi"}"#)]),
            "v1",
            "c.jsonl",
        );
        assert_eq!(
            (result.passed(), result.failed(), result.pass_rate()),
            (1, 1, 50.0)
        );
        let missing = result.cases.iter().find(|c| c.case_id == "b").unwrap();
        assert!(!missing.passed);
        assert_eq!(missing.failures[0].assertion, "cassette");
        assert!(missing.failures[0].message.contains("no recorded response"));
    }

    #[test]
    fn evaluate_suite_extra_records_listed() {
        let result = evaluate_suite(
            &suite(),
            &responses(&[
                ("a", r#"{"text": "hi"}"#),
                ("b", r#"{"tool_calls": ["lookup"]}"#),
                ("zzz", r#"{"text": "unused"}"#),
            ]),
            "v1",
            "c.jsonl",
        );
        assert_eq!(result.extra_case_ids, vec!["zzz"]);
        assert_eq!(result.pass_rate(), 100.0);
    }

    #[test]
    fn pass_rate_rounding() {
        let s = Suite {
            name: "s".to_string(),
            cases: (0..3)
                .map(|i| Case {
                    id: i.to_string(),
                    input: String::new(),
                    description: String::new(),
                    expect: Expectation {
                        max_chars: Some(2),
                        ..Expectation::default()
                    },
                    tags: Vec::new(),
                })
                .collect(),
            version: "1".to_string(),
            description: String::new(),
        };
        let mut map = RecordMap::new();
        for i in 0..3 {
            map.set(
                i.to_string(),
                json::parse(if i == 0 {
                    r#"{"text": "ok"}"#
                } else {
                    r#"{"text": "too long"}"#
                })
                .unwrap(),
            );
        }
        let result = evaluate_suite(&s, &map, "v", "c");
        assert_eq!(result.passed(), 1);
        assert_eq!(result.pass_rate(), 33.3);
    }

    #[test]
    fn evaluate_suite_to_dict() {
        let result = evaluate_suite(
            &suite(),
            &responses(&[
                ("a", r#"{"text": "hi"}"#),
                ("b", r#"{"tool_calls": ["lookup"]}"#),
            ]),
            "v1",
            "c.jsonl",
        );
        let data = result.to_dict();
        assert_eq!(data.get("suite").unwrap().as_str(), Some("demo"));
        assert_eq!(data.get("cassette").unwrap().as_str(), Some("v1"));
        let summary = data.get("summary").unwrap();
        assert_eq!(summary.get("total").unwrap(), &JsonValue::Int(2));
        assert_eq!(summary.get("passed").unwrap(), &JsonValue::Int(2));
        assert_eq!(summary.get("failed").unwrap(), &JsonValue::Int(0));
        assert_eq!(summary.get("pass_rate").unwrap(), &JsonValue::Float(100.0));
        assert_eq!(summary.get("failures").unwrap(), &JsonValue::Int(0));
        assert_eq!(data.get("cases").unwrap().as_array().unwrap().len(), 2);
    }

    #[test]
    fn compare_regression_and_fix() {
        let s = suite();
        let base = evaluate_suite(
            &s,
            &responses(&[
                ("a", r#"{"text": "hi"}"#),
                ("b", r#"{"tool_calls": ["lookup"]}"#),
            ]),
            "v1",
            "v1.jsonl",
        );
        let head = evaluate_suite(
            &s,
            &responses(&[
                ("a", r#"{"text": "nope"}"#),
                ("b", r#"{"tool_calls": ["lookup"]}"#),
            ]),
            "v2",
            "v2.jsonl",
        );
        let compare = compare_results(&base, &head);
        assert_eq!(
            compare
                .regressions
                .iter()
                .map(|d| d.case_id.as_str())
                .collect::<Vec<_>>(),
            vec!["a"]
        );
        assert!(compare.fixes.is_empty());
        assert_eq!(compare.unchanged_pass, vec!["b"]);
        assert!(compare.unchanged_fail.is_empty());
        assert_eq!(compare.pass_rate_delta(), -50.0);
        assert!(!compare.ok());
        let data = compare.to_dict();
        assert_eq!(
            data.get("summary").unwrap().get("regressions").unwrap(),
            &JsonValue::Int(1)
        );
        assert_eq!(
            data.get("summary").unwrap().get("regression").unwrap(),
            &JsonValue::Bool(true)
        );
        assert_eq!(
            data.get("regressions").unwrap().as_array().unwrap()[0]
                .get("head_failures")
                .unwrap()
                .as_array()
                .unwrap()[0]
                .get("assertion")
                .unwrap()
                .as_str(),
            Some("regex_match")
        );
    }

    #[test]
    fn compare_fix_and_no_regression() {
        let s = suite();
        let base = evaluate_suite(
            &s,
            &responses(&[
                ("a", r#"{"text": "no"}"#),
                ("b", r#"{"tool_calls": ["lookup"]}"#),
            ]),
            "v1",
            "v1",
        );
        let head = evaluate_suite(
            &s,
            &responses(&[
                ("a", r#"{"text": "hi"}"#),
                ("b", r#"{"tool_calls": ["lookup"]}"#),
            ]),
            "v2",
            "v2",
        );
        let compare = compare_results(&base, &head);
        assert_eq!(
            compare
                .fixes
                .iter()
                .map(|d| d.case_id.as_str())
                .collect::<Vec<_>>(),
            vec!["a"]
        );
        assert!(compare.regressions.is_empty());
        assert!(compare.ok());
        assert_eq!(compare.pass_rate_delta(), 50.0);
    }

    #[test]
    fn compare_unchanged_failure_and_rate_delta() {
        let s = suite();
        let base = evaluate_suite(
            &s,
            &responses(&[("a", r#"{"text": "hi"}"#), ("b", r#"{"tool_calls": []}"#)]),
            "v1",
            "v1",
        );
        let head = evaluate_suite(
            &s,
            &responses(&[("a", r#"{"text": "hi"}"#), ("b", r#"{"tool_calls": []}"#)]),
            "v2",
            "v2",
        );
        let compare = compare_results(&base, &head);
        assert_eq!(
            compare
                .unchanged_fail
                .iter()
                .map(|d| d.case_id.as_str())
                .collect::<Vec<_>>(),
            vec!["b"]
        );
        assert_eq!(compare.unchanged_pass, vec!["a"]);
        assert!(compare.regressions.is_empty() && compare.fixes.is_empty());
        assert_eq!(compare.pass_rate_delta(), 0.0);
        assert!(compare.ok());
    }

    #[test]
    fn compare_case_only_in_head_failing_is_regression() {
        let base_suite = Suite {
            name: "demo".to_string(),
            cases: vec![Case {
                id: "a".to_string(),
                input: String::new(),
                description: String::new(),
                expect: Expectation::default(),
                tags: Vec::new(),
            }],
            version: "1".to_string(),
            description: String::new(),
        };
        let mut head_suite = base_suite.clone();
        head_suite.cases.push(Case {
            id: "new".to_string(),
            input: String::new(),
            description: String::new(),
            expect: Expectation {
                max_chars: Some(1),
                ..Expectation::default()
            },
            tags: Vec::new(),
        });
        let base = evaluate_suite(
            &base_suite,
            &responses(&[("a", r#"{"text": "x"}"#)]),
            "v1",
            "v1",
        );
        let head = evaluate_suite(
            &head_suite,
            &responses(&[
                ("a", r#"{"text": "x"}"#),
                ("new", r#"{"text": "too long"}"#),
            ]),
            "v2",
            "v2",
        );
        let compare = compare_results(&base, &head);
        assert_eq!(
            compare
                .regressions
                .iter()
                .map(|d| d.case_id.as_str())
                .collect::<Vec<_>>(),
            vec!["new"]
        );
        assert!(!compare.ok());
    }

    #[test]
    fn schema_types_exist() {
        let _ = SchemaKeys::List(Vec::new());
    }
}
