//! Render prompt-snap test and compare results as text, Markdown or JSON.

use crate::json::{self, obj_set, JsonValue};
use crate::models::{CaseDelta, CaseResult, CompareResult, EvalResult, Failure};

fn fmt_rate(value: f64) -> String {
    if value.is_nan() {
        return "nan%".to_string();
    }
    format!("{:.1}%", value)
}

fn fmt_delta(value: f64) -> String {
    if value.is_nan() {
        return "+nan pp".to_string();
    }
    format!("{:+.1} pp", value)
}

fn escape_cell(text: &str) -> String {
    text.replace('|', "\\|").replace('\n', " ")
}

fn failure_line(failure: &Failure) -> String {
    format!("{}: {}", failure.assertion, failure.message)
}

fn failure_cells(failures: &[Failure]) -> String {
    if failures.is_empty() {
        return String::new();
    }
    failures
        .iter()
        .map(|f| {
            format!(
                "`{}` {}",
                escape_cell(&f.assertion),
                escape_cell(&f.message)
            )
        })
        .collect::<Vec<_>>()
        .join("<br>")
}

// ---------------------------------------------------------------------------
// test (single cassette) renderers

pub fn render_test_text(result: &EvalResult, min_pass_rate: f64) -> String {
    let mut lines: Vec<String> = Vec::new();
    lines.push(format!(
        "prompt-snap test · suite `{}` · cassette `{}` ({})",
        result.suite_name, result.label, result.source
    ));
    lines.push(String::new());
    for case in &result.cases {
        if case.passed {
            lines.push(format!("PASS  {}", case.case_id));
        } else {
            lines.push(format!("FAIL  {}", case.case_id));
            for failure in &case.failures {
                lines.push(format!("      ✗ {}", failure_line(failure)));
            }
        }
    }
    if !result.extra_case_ids.is_empty() {
        lines.push(String::new());
        lines.push(format!(
            "note: {} cassette record(s) not used by the suite: {}",
            result.extra_case_ids.len(),
            result.extra_case_ids.join(", ")
        ));
    }
    lines.push(String::new());
    let ok = result.pass_rate() >= min_pass_rate;
    lines.push(format!(
        "Summary: {}/{} passed ({}) · {} failed assertion(s) · threshold {}",
        result.passed(),
        result.total(),
        fmt_rate(result.pass_rate()),
        result.failures_count(),
        fmt_rate(min_pass_rate)
    ));
    lines.push(format!("Result: {}", if ok { "PASS" } else { "FAIL" }));
    let mut out = lines.join("\n");
    out.push('\n');
    out
}

pub fn render_test_markdown(result: &EvalResult, min_pass_rate: f64) -> String {
    let ok = result.pass_rate() >= min_pass_rate;
    let mut lines: Vec<String> = Vec::new();
    lines.push(format!(
        "# prompt-snap test report · `{}`",
        result.suite_name
    ));
    lines.push(String::new());
    let verdict = if ok { "✅ PASS" } else { "❌ FAIL" };
    lines.push(format!(
        "**Cassette:** `{}` · **Pass rate:** {} ({}/{}) · **Verdict:** {}",
        result.label,
        fmt_rate(result.pass_rate()),
        result.passed(),
        result.total(),
        verdict
    ));
    lines.push(String::new());
    lines.push("| Case | Result | Failed assertions |".to_string());
    lines.push("|---|---|---|".to_string());
    for case in &result.cases {
        let icon = if case.passed { "✅ pass" } else { "❌ fail" };
        lines.push(format!(
            "| `{}` | {} | {} |",
            case.case_id,
            icon,
            failure_cells(&case.failures)
        ));
    }
    lines.push(String::new());
    lines.join("\n")
}

pub fn render_test_json(result: &EvalResult, min_pass_rate: f64) -> String {
    let mut payload = result.to_dict();
    if let JsonValue::Object(entries) = &mut payload {
        if let Some((_, JsonValue::Object(summary))) =
            entries.iter_mut().find(|(k, _)| k == "summary")
        {
            obj_set(summary, "min_pass_rate", JsonValue::Float(min_pass_rate));
            obj_set(
                summary,
                "ok",
                JsonValue::Bool(result.pass_rate() >= min_pass_rate),
            );
        }
    }
    json::dump_pretty(&payload)
}

// ---------------------------------------------------------------------------
// compare renderers

/// Lines describing what failed in head (for regressions) or base (for fixes).
fn delta_detail(delta: &CaseDelta) -> Vec<String> {
    if !delta.head_passed && !delta.head_failures.is_empty() {
        return delta.head_failures.iter().map(failure_line).collect();
    }
    if !delta.base_passed && !delta.base_failures.is_empty() {
        return delta.base_failures.iter().map(failure_line).collect();
    }
    vec!["case failed".to_string()]
}

pub fn render_compare_text(compare: &CompareResult) -> String {
    let base = &compare.base;
    let head = &compare.head;
    let mut lines: Vec<String> = Vec::new();
    lines.push(format!(
        "prompt-snap compare · suite `{}`",
        compare.suite_name
    ));
    lines.push(String::new());
    lines.push(format!(
        "Base  {}: {} ({}/{})",
        base.label,
        fmt_rate(base.pass_rate()),
        base.passed(),
        base.total()
    ));
    lines.push(format!(
        "Head  {}: {} ({}/{})  Δ {}",
        head.label,
        fmt_rate(head.pass_rate()),
        head.passed(),
        head.total(),
        fmt_delta(compare.pass_rate_delta())
    ));
    lines.push(String::new());
    lines.push(format!(
        "Regressions (pass → fail): {}",
        compare.regressions.len()
    ));
    for delta in &compare.regressions {
        lines.push(format!("  ✗ {}", delta.case_id));
        for detail in delta_detail(delta) {
            lines.push(format!("      {}", detail));
        }
    }
    lines.push(format!("Fixed (fail → pass): {}", compare.fixes.len()));
    for delta in &compare.fixes {
        lines.push(format!("  ✓ {}", delta.case_id));
    }
    lines.push(format!(
        "Unchanged: {} passed · {} failed",
        compare.unchanged_pass.len(),
        compare.unchanged_fail.len()
    ));
    lines.push(String::new());
    if compare.ok() {
        lines.push("Verdict: ✅ NO REGRESSION (exit 0)".to_string());
    } else {
        lines.push(format!(
            "Verdict: ❌ REGRESSION — {} case(s) broke (exit 1)",
            compare.regressions.len()
        ));
    }
    let mut out = lines.join("\n");
    out.push('\n');
    out
}

pub fn render_compare_markdown(compare: &CompareResult) -> String {
    let base = &compare.base;
    let head = &compare.head;
    let mut lines: Vec<String> = Vec::new();
    lines.push(format!("## prompt-snap report · `{}`", compare.suite_name));
    lines.push(String::new());
    lines.push(format!(
        "| | Base (`{}`) | Head (`{}`) | Δ |",
        base.label, head.label
    ));
    lines.push("|---|---:|---:|---:|".to_string());
    lines.push(format!(
        "| Pass rate | {} | {} | {} |",
        fmt_rate(base.pass_rate()),
        fmt_rate(head.pass_rate()),
        fmt_delta(compare.pass_rate_delta())
    ));
    lines.push(format!(
        "| Cases passed | {}/{} | {}/{} | {:+} |",
        base.passed(),
        base.total(),
        head.passed(),
        head.total(),
        head.passed() - base.passed()
    ));
    lines.push(format!(
        "| Failed assertions | {} | {} | {:+} |",
        base.failures_count(),
        head.failures_count(),
        head.failures_count() - base.failures_count()
    ));
    lines.push(String::new());
    if compare.ok() {
        lines.push("**Verdict:** ✅ No regression".to_string());
    } else {
        lines.push(format!(
            "**Verdict:** ❌ Regression — {} case(s) broke",
            compare.regressions.len()
        ));
    }
    lines.push(String::new());

    lines.push("### ❌ Regressions (pass → fail)".to_string());
    lines.push(String::new());
    if !compare.regressions.is_empty() {
        lines.push("| Case | Failed assertion | Detail |".to_string());
        lines.push("|---|---|---|".to_string());
        for delta in &compare.regressions {
            let fallback = [Failure::new("case", "case failed without detail", "", "")];
            let failures: &[Failure] = if delta.head_failures.is_empty() {
                &fallback
            } else {
                &delta.head_failures
            };
            for (i, failure) in failures.iter().enumerate() {
                let case_cell = if i == 0 {
                    format!("`{}`", delta.case_id)
                } else {
                    String::new()
                };
                lines.push(format!(
                    "| {} | `{}` | {} |",
                    case_cell,
                    escape_cell(&failure.assertion),
                    escape_cell(&failure.message)
                ));
            }
        }
    } else {
        lines.push("_None_".to_string());
    }
    lines.push(String::new());

    lines.push("### ✅ Fixed (fail → pass)".to_string());
    lines.push(String::new());
    if !compare.fixes.is_empty() {
        lines.push("| Case | Previously failing |".to_string());
        lines.push("|---|---|".to_string());
        for delta in &compare.fixes {
            let joined = delta
                .base_failures
                .iter()
                .map(|f| {
                    format!(
                        "`{}` {}",
                        escape_cell(&f.assertion),
                        escape_cell(&f.message)
                    )
                })
                .collect::<Vec<_>>()
                .join("<br>");
            let prev = if joined.is_empty() {
                "case failed".to_string()
            } else {
                joined
            };
            lines.push(format!("| `{}` | {} |", delta.case_id, prev));
        }
    } else {
        lines.push("_None_".to_string());
    }
    lines.push(String::new());

    lines.push(format!(
        "### Unchanged ({} passed · {} failed)",
        compare.unchanged_pass.len(),
        compare.unchanged_fail.len()
    ));
    lines.push(String::new());
    if !compare.unchanged_pass.is_empty() {
        lines.push("<details><summary>Passing cases</summary>".to_string());
        lines.push(String::new());
        let cases: Vec<String> = compare
            .unchanged_pass
            .iter()
            .map(|id| format!("`{}`", id))
            .collect();
        lines.push(cases.join(", "));
        lines.push(String::new());
        lines.push("</details>".to_string());
        lines.push(String::new());
    }
    if !compare.unchanged_fail.is_empty() {
        lines.push("| Still failing | Detail |".to_string());
        lines.push("|---|---|".to_string());
        for delta in &compare.unchanged_fail {
            let joined = delta
                .head_failures
                .iter()
                .map(|f| {
                    format!(
                        "`{}` {}",
                        escape_cell(&f.assertion),
                        escape_cell(&f.message)
                    )
                })
                .collect::<Vec<_>>()
                .join("<br>");
            let detail = if joined.is_empty() {
                "case failed".to_string()
            } else {
                joined
            };
            lines.push(format!("| `{}` | {} |", delta.case_id, detail));
        }
        lines.push(String::new());
    }
    lines.join("\n")
}

pub fn render_compare_json(compare: &CompareResult) -> String {
    json::dump_pretty(&compare.to_dict())
}

pub fn render_test(result: &EvalResult, fmt: &str, min_pass_rate: f64) -> String {
    if fmt == "json" {
        return render_test_json(result, min_pass_rate);
    }
    if fmt == "markdown" {
        return render_test_markdown(result, min_pass_rate);
    }
    render_test_text(result, min_pass_rate)
}

pub fn render_compare(compare: &CompareResult, fmt: &str) -> String {
    if fmt == "json" {
        return render_compare_json(compare);
    }
    if fmt == "markdown" {
        return render_compare_markdown(compare);
    }
    render_compare_text(compare)
}

pub fn failed_case_ids(result: &EvalResult) -> Vec<String> {
    result
        .cases
        .iter()
        .filter(|c| !c.passed)
        .map(|c| c.case_id.clone())
        .collect()
}

pub fn case_result_map(result: &EvalResult) -> Vec<(String, &CaseResult)> {
    result
        .cases
        .iter()
        .map(|c| (c.case_id.clone(), c))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::evaluate::{compare_results, evaluate_suite};
    use crate::json;
    use crate::models::{Case, Expectation, RecordMap, SchemaKeys, Suite};

    fn suite() -> Suite {
        Suite {
            name: "demo-suite".to_string(),
            cases: vec![
                Case {
                    id: "ok-case".to_string(),
                    input: String::new(),
                    description: String::new(),
                    expect: Expectation {
                        regex_match: vec!["hi".into()],
                        forbid_regex: vec!["sorry".into()],
                        max_chars: Some(50),
                        ..Expectation::default()
                    },
                    tags: Vec::new(),
                },
                Case {
                    id: "broken-case".to_string(),
                    input: String::new(),
                    description: String::new(),
                    expect: Expectation {
                        must_call_tools: vec!["lookup".into(), "check".into()],
                        json_schema_keys: SchemaKeys::Typed(vec![("k".into(), "string".into())]),
                        ..Expectation::default()
                    },
                    tags: Vec::new(),
                },
            ],
            version: "1".to_string(),
            description: String::new(),
        }
    }

    fn map(pairs: &[(&str, &str)]) -> RecordMap {
        let mut m = RecordMap::new();
        for (k, v) in pairs {
            m.set(k.to_string(), json::parse(v).unwrap());
        }
        m
    }

    fn results() -> (EvalResult, EvalResult) {
        let base = evaluate_suite(
            &suite(),
            &map(&[
                ("ok-case", r#"{"text": "hi there"}"#),
                (
                    "broken-case",
                    r#"{"tool_calls": ["lookup", "check"], "json": {"k": "v"}}"#,
                ),
            ]),
            "v1",
            "v1.jsonl",
        );
        let head = evaluate_suite(
            &suite(),
            &map(&[
                ("ok-case", r#"{"text": "sorry, hi"}"#),
                (
                    "broken-case",
                    r#"{"tool_calls": ["lookup"], "json": {"k": 5}}"#,
                ),
            ]),
            "v2",
            "v2.jsonl",
        );
        (base, head)
    }

    #[test]
    fn test_text_pass_and_fail() {
        let (base, head) = results();
        let text = render_test_text(&base, 100.0);
        assert!(text.contains("prompt-snap test · suite `demo-suite` · cassette `v1` (v1.jsonl)"));
        assert!(text.contains("PASS  ok-case"));
        assert!(text
            .contains("Summary: 2/2 passed (100.0%) · 0 failed assertion(s) · threshold 100.0%"));
        assert!(text.contains("Result: PASS"));

        let text = render_test_text(&head, 100.0);
        assert!(text.contains("FAIL  ok-case"));
        assert!(text.contains("✗ forbid_regex: text matches forbidden pattern /sorry/"));
        assert!(
            text.contains("✗ must_call_tools: missing required tool call 'check' (called: lookup)")
        );
        assert!(text.contains("✗ json_schema_keys: JSON key 'k' has type integer, expected string"));
        assert!(text.contains("Summary: 0/2 passed (0.0%)"));
        assert!(text.contains("Result: FAIL"));
    }

    #[test]
    fn test_text_threshold_and_extra_note() {
        let (mut base, _) = results();
        base.extra_case_ids = vec!["aaa".into(), "zzz".into()];
        let text = render_test_text(&base, 100.0);
        assert!(text.contains("2 cassette record(s) not used by the suite: aaa, zzz"));
        assert!(text.contains("threshold 100.0%"));
    }

    #[test]
    fn test_markdown_and_json() {
        let (base, head) = results();
        let md = render_test_markdown(&head, 50.0);
        assert!(md.starts_with("# prompt-snap test report · `demo-suite`"));
        assert!(
            md.contains("**Cassette:** `v2` · **Pass rate:** 0.0% (0/2) · **Verdict:** ❌ FAIL")
        );
        assert!(md.contains("| `ok-case` | ❌ fail |"));
        assert!(md.contains("`forbid_regex` text matches forbidden pattern /sorry/"));
        let passing = render_test_markdown(&base, 100.0);
        assert!(passing.contains("✅ PASS") && passing.contains("| `ok-case` | ✅ pass |  |"));

        let data = json::parse(&render_test_json(&head, 50.0)).unwrap();
        assert_eq!(data.get("suite").unwrap().as_str(), Some("demo-suite"));
        assert_eq!(data.get("cassette").unwrap().as_str(), Some("v2"));
        assert_eq!(
            data.get("summary").unwrap().get("total").unwrap(),
            &json::JsonValue::Int(2)
        );
        assert_eq!(
            data.get("summary").unwrap().get("failed").unwrap(),
            &json::JsonValue::Int(2)
        );
        assert_eq!(
            data.get("summary").unwrap().get("ok").unwrap(),
            &json::JsonValue::Bool(false)
        );
        assert_eq!(
            data.get("summary").unwrap().get("min_pass_rate").unwrap(),
            &json::JsonValue::Float(50.0)
        );
        assert_eq!(
            data.get("cases").unwrap().as_array().unwrap()[0]
                .get("failures")
                .unwrap()
                .as_array()
                .unwrap()[0]
                .get("assertion")
                .unwrap()
                .as_str(),
            Some("forbid_regex")
        );
    }

    #[test]
    fn compare_text_and_markdown() {
        let (base, head) = results();
        let compare = compare_results(&base, &head);
        let text = render_compare_text(&compare);
        assert!(text.contains("Base  v1: 100.0% (2/2)"));
        assert!(text.contains("Head  v2: 0.0% (0/2)  Δ -100.0 pp"));
        assert!(text.contains("Regressions (pass → fail): 2"));
        assert!(text.contains("  ✗ ok-case"));
        assert!(text.contains("Fixed (fail → pass): 0"));
        assert!(text.contains("Unchanged: 0 passed · 0 failed"));
        assert!(text.contains("Verdict: ❌ REGRESSION — 2 case(s) broke (exit 1)"));

        let ok = compare_results(&base, &base);
        let text = render_compare_text(&ok);
        assert!(text.contains("Regressions (pass → fail): 0"));
        assert!(text.contains("Unchanged: 2 passed · 0 failed"));
        assert!(text.contains("Verdict: ✅ NO REGRESSION (exit 0)"));

        let md = render_compare_markdown(&compare);
        assert!(md.starts_with("## prompt-snap report · `demo-suite`"));
        assert!(md.contains("| Pass rate | 100.0% | 0.0% | -100.0 pp |"));
        assert!(md.contains("| Cases passed | 2/2 | 0/2 | -2 |"));
        assert!(md.contains("| Failed assertions | 0 | 3 | +3 |"));
        assert!(md.contains("**Verdict:** ❌ Regression — 2 case(s) broke"));
        assert!(
            md.contains("| `ok-case` | `forbid_regex` | text matches forbidden pattern /sorry/ |")
        );
        assert!(md.contains("### ✅ Fixed (fail → pass)"));
        assert!(md.contains("_None_"));
        assert!(!md.contains("<details><summary>Passing cases</summary>"));

        let ok_md = render_compare_markdown(&ok);
        assert!(ok_md.contains("**Verdict:** ✅ No regression"));
        assert!(ok_md.contains("### ❌ Regressions (pass → fail)"));
        assert!(ok_md.contains("<summary>Passing cases</summary>"));
        assert!(ok_md.contains("`ok-case`, `broken-case`"));
    }

    #[test]
    fn compare_markdown_fixes_and_unchanged_fail() {
        let s = Suite {
            name: "s".to_string(),
            cases: vec![
                Case {
                    id: "fixed".to_string(),
                    input: String::new(),
                    description: String::new(),
                    expect: Expectation {
                        regex_match: vec!["yes".into()],
                        ..Expectation::default()
                    },
                    tags: Vec::new(),
                },
                Case {
                    id: "still-bad".to_string(),
                    input: String::new(),
                    description: String::new(),
                    expect: Expectation {
                        regex_match: vec!["never".into()],
                        ..Expectation::default()
                    },
                    tags: Vec::new(),
                },
            ],
            version: "1".to_string(),
            description: String::new(),
        };
        let base = evaluate_suite(
            &s,
            &map(&[
                ("fixed", r#"{"text": "no"}"#),
                ("still-bad", r#"{"text": "nope"}"#),
            ]),
            "v1",
            "v1",
        );
        let head = evaluate_suite(
            &s,
            &map(&[
                ("fixed", r#"{"text": "yes"}"#),
                ("still-bad", r#"{"text": "nope"}"#),
            ]),
            "v2",
            "v2",
        );
        let md = render_compare_markdown(&compare_results(&base, &head));
        assert!(md.contains("| `fixed` | `regex_match` text does not match /yes/ |"));
        assert!(md.contains("| Still failing | Detail |"));
        assert!(md.contains("| `still-bad` |"));
        assert!(md.contains("**Verdict:** ✅ No regression"));
    }

    #[test]
    fn compare_markdown_escapes_pipes_and_dispatch() {
        let s = Suite {
            name: "s".to_string(),
            cases: vec![Case {
                id: "x".to_string(),
                input: String::new(),
                description: String::new(),
                expect: Expectation {
                    regex_match: vec!["a|b".into()],
                    ..Expectation::default()
                },
                tags: Vec::new(),
            }],
            version: "1".to_string(),
            description: String::new(),
        };
        let base = evaluate_suite(&s, &map(&[("x", r#"{"text": "zzz"}"#)]), "v1", "v1");
        let head = evaluate_suite(&s, &map(&[("x", r#"{"text": "zzz"}"#)]), "v2", "v2");
        let compare = compare_results(&base, &head);
        let md = render_compare_markdown(&compare);
        assert!(md.contains("a\\|b"));

        let (b2, h2) = results();
        let cmp2 = compare_results(&b2, &h2);
        let data = json::parse(&render_compare_json(&cmp2)).unwrap();
        assert_eq!(
            data.get("summary").unwrap().get("regression").unwrap(),
            &json::JsonValue::Bool(true)
        );
        assert_eq!(
            data.get("summary").unwrap().get("regressions").unwrap(),
            &json::JsonValue::Int(2)
        );
        assert_eq!(
            data.get("base")
                .unwrap()
                .get("summary")
                .unwrap()
                .get("pass_rate")
                .unwrap(),
            &json::JsonValue::Float(100.0)
        );
        assert_eq!(
            data.get("head")
                .unwrap()
                .get("summary")
                .unwrap()
                .get("pass_rate")
                .unwrap(),
            &json::JsonValue::Float(0.0)
        );

        assert!(render_test(&b2, "text", 100.0).starts_with("prompt-snap test"));
        assert!(render_test(&b2, "markdown", 100.0).starts_with("# prompt-snap"));
        assert_eq!(
            json::parse(&render_test(&b2, "json", 100.0))
                .unwrap()
                .get("suite")
                .unwrap()
                .as_str(),
            Some("demo-suite")
        );
        assert!(render_compare(&cmp2, "text").starts_with("prompt-snap compare"));
        assert!(render_compare(&cmp2, "markdown").starts_with("## prompt-snap report"));
        assert_eq!(
            json::parse(&render_compare(&cmp2, "json"))
                .unwrap()
                .get("suite")
                .unwrap()
                .as_str(),
            Some("demo-suite")
        );
        assert!(failed_case_ids(&b2).is_empty());
        assert_eq!(failed_case_ids(&h2), vec!["ok-case", "broken-case"]);
        assert_eq!(case_result_map(&b2).len(), 2);
        let failure = Failure::blank("a", "b");
        assert_eq!(
            failure.to_dict(),
            json::parse(r#"{"assertion": "a", "message": "b", "expected": "", "actual": ""}"#)
                .unwrap()
        );
    }
}
