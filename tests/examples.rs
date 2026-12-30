//! The committed example reports must reproduce byte-for-byte from fresh runs.

mod common;

use common::*;
use std::fs;
use std::path::PathBuf;

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

#[test]
fn test_committed_reports_match_fresh_runs() {
    let root = repo_root();
    let suite = "examples/support-agent/suite.json";
    let v1 = "examples/support-agent/v1.jsonl";
    let v2 = "examples/support-agent/v2.jsonl";
    let cases: &[(&[&str], &str, i32)] = &[
        (
            &["compare", suite, "--base", v1, "--head", v2],
            "compare-report.txt",
            1,
        ),
        (
            &[
                "compare", suite, "--base", v1, "--head", v2, "--format", "markdown",
            ],
            "compare-report.md",
            1,
        ),
        (
            &[
                "compare", suite, "--base", v1, "--head", v2, "--format", "json",
            ],
            "compare-report.json",
            1,
        ),
        (&["test", suite, "--cassette", v1], "test-v1.txt", 0),
        (
            &["test", suite, "--cassette", v2, "--format", "markdown"],
            "test-v2.md",
            1,
        ),
    ];
    for (argv, filename, expected_code) in cases {
        let out = run_cli(argv, &root);
        assert_eq!(
            code(&out),
            *expected_code,
            "{filename}: {}",
            stderr_text(&out)
        );
        let committed = fs::read_to_string(root.join("examples").join(filename)).unwrap();
        assert_eq!(stdout_text(&out), committed, "examples/{filename} is stale");
    }
}

#[test]
fn test_example_report_values() {
    let root = repo_root();
    let out = run_cli(
        &[
            "compare",
            "examples/support-agent/suite.json",
            "--base",
            "examples/support-agent/v1.jsonl",
            "--head",
            "examples/support-agent/v2.jsonl",
            "--format",
            "json",
        ],
        &root,
    );
    let data = prompt_snap::json::parse(&stdout_text(&out)).unwrap();
    let summary = data.get("summary").unwrap();
    assert_eq!(
        summary.get("base_pass_rate").unwrap(),
        &prompt_snap::json::JsonValue::Float(100.0)
    );
    assert_eq!(
        summary.get("head_pass_rate").unwrap(),
        &prompt_snap::json::JsonValue::Float(75.0)
    );
    assert_eq!(
        summary.get("regressions").unwrap(),
        &prompt_snap::json::JsonValue::Int(2)
    );
    assert_eq!(
        summary.get("regression").unwrap(),
        &prompt_snap::json::JsonValue::Bool(true)
    );
}
