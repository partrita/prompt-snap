//! CLI integration tests (ported from tests/test_cli.py, plus argparse edge cases).

mod common;

use common::*;
use prompt_snap::json;

const SUITE: &str = r#"{
  "name": "cli-demo",
  "cases": [
    {"id": "greet", "input": "hi", "expect": {"regex_match": ["hello"], "max_chars": 50}},
    {"id": "tools", "input": "look up", "expect": {"must_call_tools": ["lookup"], "forbid_tools": ["refund"]}}
  ]
}"#;

fn cassette_records(version: &str, greet_text: &str, tools_ok: bool) -> String {
    let tools = if tools_ok {
        r#"[{"name": "lookup"}]"#
    } else {
        "[]"
    };
    let greet_line = format!(
        r#"{{"case_id": "greet", "version": "{}", "response": {{"text": "{}"}}}}"#,
        version, greet_text
    );
    let tools_line = format!(
        r#"{{"case_id": "tools", "version": "{}", "response": {{"text": "done", "tool_calls": {}}}}}"#,
        version, tools
    );
    format!("{greet_line}\n{tools_line}\n")
}

struct Demo {
    dir: TempDir,
    suite: String,
    v1: String,
    v2: String,
}

fn demo(name: &str) -> Demo {
    let dir = TempDir::new(name);
    let suite = write_file(dir.path(), "suite.json", SUITE)
        .to_str()
        .unwrap()
        .to_string();
    let v1 = write_file(
        dir.path(),
        "v1.jsonl",
        &cassette_records("v1", "hello there", true),
    )
    .to_str()
    .unwrap()
    .to_string();
    let v2 = write_file(
        dir.path(),
        "v2.jsonl",
        &cassette_records("v2", "hey", false),
    )
    .to_str()
    .unwrap()
    .to_string();
    Demo { dir, suite, v1, v2 }
}

#[test]
fn test_command_pass() {
    let d = demo("test_pass");
    let out = run_cli(&["test", &d.suite, "--cassette", &d.v1], d.dir.path());
    assert_eq!(code(&out), 0);
    let text = stdout_text(&out);
    assert!(text.contains("PASS  greet") && text.contains("PASS  tools"));
    assert!(text.contains("Summary: 2/2 passed (100.0%)"));
    assert!(text.contains("Result: PASS"));
    assert!(stderr_text(&out).is_empty());
}

#[test]
fn test_command_fail_exit_1() {
    let d = demo("test_fail");
    let out = run_cli(&["test", &d.suite, "--cassette", &d.v2], d.dir.path());
    assert_eq!(code(&out), 1);
    let text = stdout_text(&out);
    assert!(text.contains("FAIL  greet"));
    assert!(text.contains("FAIL  tools"));
    assert!(text.contains("Result: FAIL"));
}

#[test]
fn test_command_min_pass_rate() {
    let d = demo("min_rate");
    let out = run_cli(
        &[
            "test",
            &d.suite,
            "--cassette",
            &d.v2,
            "--min-pass-rate",
            "0",
        ],
        d.dir.path(),
    );
    assert_eq!(code(&out), 0);
    let text = stdout_text(&out);
    assert!(text.contains("Result: PASS"));
    assert!(text.contains("threshold 0.0%"));
}

#[test]
fn test_command_outputs_to_file() {
    let d = demo("out_file");
    let out_md = d.dir.path().join("report.md");
    let out = run_cli(
        &[
            "test",
            &d.suite,
            "--cassette",
            &d.v1,
            "--format",
            "markdown",
            "--out",
            out_md.to_str().unwrap(),
        ],
        d.dir.path(),
    );
    assert_eq!(code(&out), 0);
    let text = stdout_text(&out);
    assert!(text.contains("wrote") && text.contains("2/2 passed"));
    let content = std::fs::read_to_string(&out_md).unwrap();
    assert!(content.contains("# prompt-snap test report"));
    assert!(content.contains("| `greet` | ✅ pass |"));

    let out_json = d.dir.path().join("report.json");
    let out = run_cli(
        &[
            "test",
            &d.suite,
            "--cassette",
            &d.v1,
            "--format",
            "json",
            "--out",
            out_json.to_str().unwrap(),
        ],
        d.dir.path(),
    );
    assert_eq!(code(&out), 0);
    let data = json::parse(&std::fs::read_to_string(&out_json).unwrap()).unwrap();
    assert_eq!(
        data.get("summary").unwrap().get("passed").unwrap(),
        &json::JsonValue::Int(2)
    );
    assert_eq!(
        data.get("summary").unwrap().get("ok").unwrap(),
        &json::JsonValue::Bool(true)
    );
    assert_eq!(data.get("cassette").unwrap().as_str(), Some("v1"));
}

#[test]
fn test_command_label_override_and_out_dash() {
    let d = demo("label");
    let out = run_cli(
        &[
            "test",
            &d.suite,
            "--cassette",
            &d.v1,
            "--label",
            "release-2026",
            "--format",
            "json",
        ],
        d.dir.path(),
    );
    assert_eq!(code(&out), 0);
    let data = json::parse(&stdout_text(&out)).unwrap();
    assert_eq!(data.get("cassette").unwrap().as_str(), Some("release-2026"));

    let out = run_cli(
        &["test", &d.suite, "--cassette", &d.v1, "--out", "-"],
        d.dir.path(),
    );
    assert_eq!(code(&out), 0);
    let text = stdout_text(&out);
    assert!(text.starts_with("prompt-snap test · suite `cli-demo`"));
    assert!(text.contains("prompt-snap: wrote None · 2/2 passed (100.0%) · PASS"));
}

#[test]
fn test_command_errors_exit_2() {
    let d = demo("test_err");
    assert_eq!(
        code(&run_cli(
            &[
                "test",
                d.dir.path().join("missing.json").to_str().unwrap(),
                "--cassette",
                &d.v1
            ],
            d.dir.path()
        )),
        2
    );
    assert_eq!(
        code(&run_cli(
            &[
                "test",
                &d.suite,
                "--cassette",
                d.dir.path().join("missing.jsonl").to_str().unwrap()
            ],
            d.dir.path()
        )),
        2
    );
    let bad_suite = write_file(
        d.dir.path(),
        "bad.json",
        r#"{"cases": [{"id": "x", "expect": {"nope": []}}]}"#,
    );
    let out = run_cli(
        &["test", bad_suite.to_str().unwrap(), "--cassette", &d.v1],
        d.dir.path(),
    );
    assert_eq!(code(&out), 2);
    assert!(stderr_text(&out).contains("unknown assertion"));
    let bad_cassette = write_file(d.dir.path(), "bad.jsonl", "{not json\n");
    let out = run_cli(
        &[
            "test",
            &d.suite,
            "--cassette",
            bad_cassette.to_str().unwrap(),
        ],
        d.dir.path(),
    );
    assert_eq!(code(&out), 2);
    assert!(stderr_text(&out).contains("invalid JSON"));
}

#[test]
fn test_command_requires_source() {
    let d = demo("requires");
    let out = run_cli(&["test", &d.suite], d.dir.path());
    assert_eq!(code(&out), 2);
    assert!(stderr_text(&out).ends_with(
        "prompt-snap test: error: one of the arguments --cassette/-c --adapter is required\n"
    ));
}

#[test]
fn test_compare_command_regression_exit_1() {
    let d = demo("compare");
    let out = run_cli(
        &["compare", &d.suite, "--base", &d.v1, "--head", &d.v2],
        d.dir.path(),
    );
    assert_eq!(code(&out), 1);
    let text = stdout_text(&out);
    assert!(text.contains("Base  v1: 100.0% (2/2)"));
    assert!(text.contains("Head  v2: 0.0% (0/2)  Δ -100.0 pp"));
    assert!(text.contains("REGRESSION"));

    let out_md = d.dir.path().join("pr-comment.md");
    let out = run_cli(
        &[
            "compare",
            &d.suite,
            "--base",
            &d.v1,
            "--head",
            &d.v2,
            "--format",
            "markdown",
            "--out",
            out_md.to_str().unwrap(),
        ],
        d.dir.path(),
    );
    assert_eq!(code(&out), 1);
    let text = stdout_text(&out);
    assert!(text.contains("wrote") && text.contains("100.0% → 0.0%"));
    let md = std::fs::read_to_string(&out_md).unwrap();
    assert!(md.contains("## prompt-snap report · `cli-demo`"));
    assert!(md.contains("**Verdict:** ❌ Regression — 2 case(s) broke"));
    assert!(md.contains("| `greet` | `regex_match` |"));

    let out_json = d.dir.path().join("cmp.json");
    let out = run_cli(
        &[
            "compare",
            &d.suite,
            "--base",
            &d.v1,
            "--head",
            &d.v2,
            "--format",
            "json",
            "--out",
            out_json.to_str().unwrap(),
        ],
        d.dir.path(),
    );
    assert_eq!(code(&out), 1);
    let data = json::parse(&std::fs::read_to_string(&out_json).unwrap()).unwrap();
    assert_eq!(
        data.get("summary").unwrap().get("regressions").unwrap(),
        &json::JsonValue::Int(2)
    );
    assert_eq!(
        data.get("summary").unwrap().get("base_pass_rate").unwrap(),
        &json::JsonValue::Float(100.0)
    );
    assert_eq!(
        data.get("summary").unwrap().get("head_pass_rate").unwrap(),
        &json::JsonValue::Float(0.0)
    );
}

#[test]
fn test_compare_command_no_regression_exit_0() {
    let d = demo("compare_ok");
    let out = run_cli(
        &["compare", &d.suite, "--base", &d.v1, "--head", &d.v2],
        d.dir.path(),
    );
    assert_eq!(code(&out), 1);
    let v2b = write_file(
        d.dir.path(),
        "v2b.jsonl",
        &cassette_records("v2b", "hello again", true),
    );
    let out = run_cli(
        &[
            "compare",
            &d.suite,
            "--base",
            &d.v2,
            "--head",
            v2b.to_str().unwrap(),
        ],
        d.dir.path(),
    );
    assert_eq!(code(&out), 0);
    let text = stdout_text(&out);
    assert!(text.contains("Fixed (fail → pass): 2"));
    assert!(text.contains("NO REGRESSION"));

    let out = run_cli(
        &["compare", &d.suite, "--base", &d.v1, "--head", &d.v1],
        d.dir.path(),
    );
    assert_eq!(code(&out), 0);
    assert!(stdout_text(&out).contains("Δ +0.0 pp"));
}

#[test]
fn test_compare_command_labels_and_errors() {
    let d = demo("compare_labels");
    let out = run_cli(
        &[
            "compare",
            &d.suite,
            "--base",
            &d.v1,
            "--head",
            &d.v2,
            "--base-label",
            "prompt-1.0",
            "--head-label",
            "prompt-1.1",
            "--format",
            "json",
        ],
        d.dir.path(),
    );
    let data = json::parse(&stdout_text(&out)).unwrap();
    assert_eq!(
        data.get("base").unwrap().get("cassette").unwrap().as_str(),
        Some("prompt-1.0")
    );
    assert_eq!(
        data.get("head").unwrap().get("cassette").unwrap().as_str(),
        Some("prompt-1.1")
    );
    assert_eq!(
        code(&run_cli(
            &[
                "compare",
                &d.suite,
                "--base",
                d.dir.path().join("nope.jsonl").to_str().unwrap(),
                "--head",
                &d.v2
            ],
            d.dir.path()
        )),
        2
    );
    assert_eq!(
        code(&run_cli(
            &[
                "compare",
                d.dir.path().join("nope.json").to_str().unwrap(),
                "--base",
                &d.v1,
                "--head",
                &d.v2
            ],
            d.dir.path()
        )),
        2
    );
}

#[test]
fn test_init_command_and_flow() {
    let d = TempDir::new("init");
    let target = d.path().join("starter");
    let out = run_cli(&["init", target.to_str().unwrap()], d.path());
    assert_eq!(code(&out), 0);
    let text = stdout_text(&out);
    assert!(text.contains("created") && text.contains("Next:"));
    assert!(target.join("suite.json").is_file());
    assert!(target.join("cassette_v1.jsonl").is_file());
    assert!(target.join("cassette_v2.jsonl").is_file());
    let out = run_cli(&["init", target.to_str().unwrap()], d.path());
    assert_eq!(code(&out), 2);
    let out = run_cli(&["init", target.to_str().unwrap(), "--force"], d.path());
    assert_eq!(code(&out), 0);

    let flow = d.path().join("flow");
    assert_eq!(
        code(&run_cli(&["init", flow.to_str().unwrap()], d.path())),
        0
    );
    let out = run_cli(
        &[
            "test",
            flow.join("suite.json").to_str().unwrap(),
            "--cassette",
            flow.join("cassette_v1.jsonl").to_str().unwrap(),
        ],
        d.path(),
    );
    assert_eq!(code(&out), 0);
    assert!(stdout_text(&out).contains("3/3 passed (100.0%)"));
    let out = run_cli(
        &[
            "compare",
            flow.join("suite.json").to_str().unwrap(),
            "--base",
            flow.join("cassette_v1.jsonl").to_str().unwrap(),
            "--head",
            flow.join("cassette_v2.jsonl").to_str().unwrap(),
        ],
        d.path(),
    );
    assert_eq!(code(&out), 1);
    assert!(stdout_text(&out).contains("Regressions (pass → fail): 1"));
}

#[test]
fn test_adapter_option() {
    let d = TempDir::new("adapter");
    let suite = write_file(d.path(), "suite.json", SUITE);
    let adapter = write_file(
        d.path(),
        "adapter.py",
        "def run(case):\n    if case[\"id\"] == \"greet\":\n        return \"hello from adapter\"\n    return {\"text\": \"looked up\", \"tool_calls\": [{\"name\": \"lookup\"}]}\n",
    );
    let spec = format!("{}:run", adapter.to_str().unwrap());
    let out = run_cli(
        &["test", suite.to_str().unwrap(), "--adapter", &spec],
        d.path(),
    );
    assert_eq!(code(&out), 0, "{}", stderr_text(&out));
    let text = stdout_text(&out);
    assert!(text.contains("2/2 passed (100.0%)"));
    assert!(text.contains("adapter"));

    let broken = write_file(
        d.path(),
        "broken_adapter.py",
        "def run(case):\n    raise RuntimeError('rate limited')\n",
    );
    let spec = format!("{}:run", broken.to_str().unwrap());
    let out = run_cli(
        &[
            "test",
            suite.to_str().unwrap(),
            "--adapter",
            &spec,
            "--format",
            "json",
        ],
        d.path(),
    );
    assert_eq!(code(&out), 1, "{}", stderr_text(&out));
    let data = json::parse(&stdout_text(&out)).unwrap();
    let failure = &data.get("cases").unwrap().as_array().unwrap()[0]
        .get("failures")
        .unwrap()
        .as_array()
        .unwrap()[0];
    assert_eq!(failure.get("assertion").unwrap().as_str(), Some("adapter"));
    assert!(failure
        .get("message")
        .unwrap()
        .as_str()
        .unwrap()
        .contains("rate limited"));

    let out = run_cli(
        &[
            "test",
            suite.to_str().unwrap(),
            "--adapter",
            &format!("{}:run", d.path().join("missing.py").to_str().unwrap()),
        ],
        d.path(),
    );
    assert_eq!(code(&out), 2);
    assert!(stderr_text(&out).contains("adapter file not found"));
    let out = run_cli(
        &[
            "test",
            suite.to_str().unwrap(),
            "--adapter",
            "no_colon_here",
        ],
        d.path(),
    );
    assert_eq!(code(&out), 2);
    assert!(stderr_text(&out).contains("adapter must be"));
    let out = run_cli(
        &[
            "test",
            suite.to_str().unwrap(),
            "--adapter",
            &format!("{}:missing_func", adapter.to_str().unwrap()),
        ],
        d.path(),
    );
    assert_eq!(code(&out), 2);
    assert!(stderr_text(&out).contains("not found"));
}

#[test]
fn test_toml_suite_via_cli() {
    let d = TempDir::new("toml");
    let suite = write_file(
        d.path(),
        "suite.toml",
        "name = \"toml-cli\"\n[[cases]]\nid = \"greet\"\n[cases.expect]\nregex_match = [\"hello\"]\n",
    );
    let cassette = write_file(
        d.path(),
        "c.jsonl",
        "{\"case_id\": \"greet\", \"response\": {\"text\": \"hello\"}}\n",
    );
    let out = run_cli(
        &[
            "test",
            suite.to_str().unwrap(),
            "--cassette",
            cassette.to_str().unwrap(),
            "--format",
            "json",
        ],
        d.path(),
    );
    assert_eq!(code(&out), 0, "{}", stderr_text(&out));
    let data = json::parse(&stdout_text(&out)).unwrap();
    assert_eq!(data.get("suite").unwrap().as_str(), Some("toml-cli"));
}

#[test]
fn test_version() {
    let d = TempDir::new("version");
    let out = run_cli(&["version"], d.path());
    assert_eq!(code(&out), 0);
    assert_eq!(stdout_text(&out).trim(), "prompt-snap 0.2.0");
    let out = run_cli(&["--version"], d.path());
    assert_eq!(code(&out), 0);
    assert!(stdout_text(&out).contains("prompt-snap 0.2.0"));
}

#[test]
fn test_no_command_prints_help_exit_0() {
    let d = TempDir::new("nocmd");
    let out = run_cli(&[], d.path());
    assert_eq!(code(&out), 0);
    assert!(stdout_text(&out).starts_with("usage: prompt-snap"));
    assert!(stderr_text(&out).is_empty());
}

#[test]
fn test_argparse_errors() {
    let d = TempDir::new("argparse");
    let out = run_cli(&["bogus"], d.path());
    assert_eq!(code(&out), 2);
    assert_eq!(
        stderr_text(&out),
        "usage: prompt-snap [-h] [--version] {test,compare,init,version} ...\nprompt-snap: error: argument command: invalid choice: 'bogus' (choose from test, compare, init, version)\n"
    );

    let out = run_cli(&["--bogus"], d.path());
    assert_eq!(code(&out), 2);
    assert!(stderr_text(&out).ends_with("prompt-snap: error: unrecognized arguments: --bogus\n"));

    let out = run_cli(&["test"], d.path());
    assert_eq!(code(&out), 2);
    assert!(stderr_text(&out)
        .ends_with("prompt-snap test: error: the following arguments are required: suite\n"));

    let out = run_cli(
        &["test", "s.json", "--cassette", "a", "--adapter", "b"],
        d.path(),
    );
    assert_eq!(code(&out), 2);
    assert!(stderr_text(&out).contains(
        "prompt-snap test: error: argument --adapter: not allowed with argument --cassette/-c"
    ));

    let out = run_cli(&["test", "s.json", "--cassette"], d.path());
    assert_eq!(code(&out), 2);
    assert!(stderr_text(&out)
        .contains("prompt-snap test: error: argument --cassette/-c: expected one argument"));

    let out = run_cli(
        &["test", "s.json", "--cassette", "a", "--format", "yaml"],
        d.path(),
    );
    assert_eq!(code(&out), 2);
    assert!(stderr_text(&out).contains(
        "prompt-snap test: error: argument --format/-f: invalid choice: 'yaml' (choose from text, markdown, md, json)"
    ));

    let out = run_cli(
        &[
            "test",
            "s.json",
            "--cassette",
            "a",
            "--min-pass-rate",
            "abc",
        ],
        d.path(),
    );
    assert_eq!(code(&out), 2);
    assert!(stderr_text(&out)
        .contains("prompt-snap test: error: argument --min-pass-rate: invalid float value: 'abc'"));

    let out = run_cli(&["compare", "s.json"], d.path());
    assert_eq!(code(&out), 2);
    assert!(stderr_text(&out).contains(
        "prompt-snap compare: error: the following arguments are required: --base/-b, --head/-H"
    ));

    let out = run_cli(&["compare", "s.json", "--base", "a"], d.path());
    assert_eq!(code(&out), 2);
    assert!(stderr_text(&out)
        .contains("prompt-snap compare: error: the following arguments are required: --head/-H"));

    let out = run_cli(&["init", "a", "b"], d.path());
    assert_eq!(code(&out), 2);
    assert!(stderr_text(&out).contains("prompt-snap: error: unrecognized arguments: b"));

    let out = run_cli(&["test", "--cassette", "a", "s.json", "extra"], d.path());
    assert_eq!(code(&out), 2);
    assert!(stderr_text(&out).contains("prompt-snap: error: unrecognized arguments: extra"));

    let out = run_cli(&["-h", "extra"], d.path());
    assert_eq!(code(&out), 0);
    assert!(stdout_text(&out).starts_with("usage: prompt-snap"));
}
