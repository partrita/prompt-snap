from __future__ import annotations

import json
import sys
import textwrap

import pytest

SUITE = {
    "name": "cli-demo",
    "cases": [
        {"id": "greet", "input": "hi", "expect": {"regex_match": ["hello"], "max_chars": 50}},
        {"id": "tools", "input": "look up", "expect": {"must_call_tools": ["lookup"], "forbid_tools": ["refund"]}},
    ],
}


def _cassette_records(version: str, greet_text: str, tools_ok: bool) -> list[dict]:
    tools = [{"name": "lookup"}] if tools_ok else []
    return [
        {"case_id": "greet", "version": version, "response": {"text": greet_text}},
        {"case_id": "tools", "version": version, "response": {"text": "done", "tool_calls": tools}},
    ]


@pytest.fixture
def demo_files(tmp_path, write_json, write_jsonl):
    suite = write_json("suite.json", SUITE)
    v1 = write_jsonl("v1.jsonl", _cassette_records("v1", "hello there", True))
    v2 = write_jsonl("v2.jsonl", _cassette_records("v2", "hey", False))
    return suite, v1, v2


def test_test_command_pass(run_cli, demo_files):
    suite, v1, _ = demo_files
    code, out, err = run_cli("test", str(suite), "--cassette", str(v1))
    assert code == 0
    assert "PASS  greet" in out and "PASS  tools" in out
    assert "Summary: 2/2 passed (100.0%)" in out
    assert "Result: PASS" in out
    assert err == ""


def test_test_command_fail_exit_1(run_cli, demo_files):
    suite, _, v2 = demo_files
    code, out, _ = run_cli("test", str(suite), "--cassette", str(v2))
    assert code == 1
    assert "FAIL  greet" in out
    assert "FAIL  tools" in out
    assert "Result: FAIL" in out


def test_test_command_min_pass_rate(run_cli, demo_files):
    suite, _, v2 = demo_files
    code, out, _ = run_cli("test", str(suite), "--cassette", str(v2), "--min-pass-rate", "0")
    assert code == 0
    assert "Result: PASS" in out
    assert "threshold 0.0%" in out


def test_test_command_outputs_to_file(run_cli, demo_files, tmp_path):
    suite, v1, _ = demo_files
    out_md = tmp_path / "report.md"
    code, out, _ = run_cli("test", str(suite), "--cassette", str(v1), "--format", "markdown", "--out", str(out_md))
    assert code == 0
    assert "wrote" in out and "2/2 passed" in out
    content = out_md.read_text(encoding="utf-8")
    assert "# prompt-snap test report" in content
    assert "| `greet` | ✅ pass |" in content

    out_json = tmp_path / "report.json"
    code, _, _ = run_cli("test", str(suite), "--cassette", str(v1), "--format", "json", "--out", str(out_json))
    assert code == 0
    data = json.loads(out_json.read_text(encoding="utf-8"))
    assert data["summary"]["passed"] == 2
    assert data["summary"]["ok"] is True
    assert data["cassette"] == "v1"


def test_test_command_label_override(run_cli, demo_files):
    suite, v1, _ = demo_files
    code, out, _ = run_cli("test", str(suite), "--cassette", str(v1), "--label", "release-2026", "--format", "json")
    assert code == 0
    assert json.loads(out)["cassette"] == "release-2026"


def test_test_command_errors_exit_2(run_cli, demo_files, tmp_path, write_json, write_jsonl):
    suite, v1, _ = demo_files
    assert run_cli("test", str(tmp_path / "missing.json"), "--cassette", str(v1))[0] == 2
    assert run_cli("test", str(suite), "--cassette", str(tmp_path / "missing.jsonl"))[0] == 2
    bad_suite = write_json("bad.json", {"cases": [{"id": "x", "expect": {"nope": []}}]})
    code, _, err = run_cli("test", str(bad_suite), "--cassette", str(v1))
    assert code == 2 and "unknown assertion" in err
    bad_cassette = write_jsonl("bad.jsonl", ["{not json"])
    code, _, err = run_cli("test", str(suite), "--cassette", str(bad_cassette))
    assert code == 2 and "invalid JSON" in err


def test_test_command_requires_source(run_cli, demo_files):
    suite, _, _ = demo_files
    code, _, _ = run_cli("test", str(suite))
    assert code == 2


def test_compare_command_regression_exit_1(run_cli, demo_files, tmp_path):
    suite, v1, v2 = demo_files
    code, out, _ = run_cli("compare", str(suite), "--base", str(v1), "--head", str(v2))
    assert code == 1
    assert "Base  v1: 100.0% (2/2)" in out
    assert "Head  v2: 0.0% (0/2)  Δ -100.0 pp" in out
    assert "REGRESSION" in out

    out_md = tmp_path / "pr-comment.md"
    code, out, _ = run_cli(
        "compare", str(suite), "--base", str(v1), "--head", str(v2), "--format", "markdown", "--out", str(out_md)
    )
    assert code == 1
    assert "wrote" in out and "100.0% → 0.0%" in out
    md = out_md.read_text(encoding="utf-8")
    assert "## prompt-snap report · `cli-demo`" in md
    assert "**Verdict:** ❌ Regression — 2 case(s) broke" in md
    assert "| `greet` | `regex_match` |" in md

    out_json = tmp_path / "cmp.json"
    code, _, _ = run_cli(
        "compare", str(suite), "--base", str(v1), "--head", str(v2), "--format", "json", "--out", str(out_json)
    )
    assert code == 1
    data = json.loads(out_json.read_text(encoding="utf-8"))
    assert data["summary"]["regressions"] == 2
    assert data["summary"]["base_pass_rate"] == 100.0
    assert data["summary"]["head_pass_rate"] == 0.0


def test_compare_command_no_regression_exit_0(run_cli, demo_files, write_jsonl):
    suite, v1, v2 = demo_files
    code, out, _ = run_cli("compare", str(suite), "--base", str(v1), "--head", str(v2))
    assert code == 1
    # v2b fixes both cases relative to v2
    v2b = write_jsonl("v2b.jsonl", _cassette_records("v2b", "hello again", True))
    code, out, _ = run_cli("compare", str(suite), "--base", str(v2), "--head", str(v2b))
    assert code == 0
    assert "Fixed (fail → pass): 2" in out
    assert "NO REGRESSION" in out

    code, out, _ = run_cli("compare", str(suite), "--base", str(v1), "--head", str(v1))
    assert code == 0
    assert "Δ +0.0 pp" in out


def test_compare_command_labels_and_errors(run_cli, demo_files, tmp_path):
    suite, v1, v2 = demo_files
    code, out, _ = run_cli(
        "compare", str(suite), "--base", str(v1), "--head", str(v2),
        "--base-label", "prompt-1.0", "--head-label", "prompt-1.1", "--format", "json",
    )
    data = json.loads(out)
    assert data["base"]["cassette"] == "prompt-1.0"
    assert data["head"]["cassette"] == "prompt-1.1"
    assert run_cli("compare", str(suite), "--base", str(tmp_path / "nope.jsonl"), "--head", str(v2))[0] == 2
    assert run_cli("compare", str(tmp_path / "nope.json"), "--base", str(v1), "--head", str(v2))[0] == 2


def test_init_command(run_cli, tmp_path):
    target = tmp_path / "starter"
    code, out, _ = run_cli("init", str(target))
    assert code == 0
    assert "created" in out and "Next:" in out
    assert (target / "suite.json").is_file()
    assert (target / "cassette_v1.jsonl").is_file()
    assert (target / "cassette_v2.jsonl").is_file()
    code, out, _ = run_cli("init", str(target))
    assert code == 2
    code, out, _ = run_cli("init", str(target), "--force")
    assert code == 0


def test_init_then_test_and_compare_flow(run_cli, tmp_path):
    target = tmp_path / "flow"
    assert run_cli("init", str(target))[0] == 0
    code, out, _ = run_cli("test", str(target / "suite.json"), "--cassette", str(target / "cassette_v1.jsonl"))
    assert code == 0 and "3/3 passed (100.0%)" in out
    code, out, _ = run_cli(
        "compare", str(target / "suite.json"),
        "--base", str(target / "cassette_v1.jsonl"), "--head", str(target / "cassette_v2.jsonl"),
    )
    assert code == 1
    assert "Regressions (pass → fail): 1" in out


def test_adapter_option(run_cli, tmp_path, write_json):
    suite = write_json("suite.json", SUITE)
    adapter = tmp_path / "adapter.py"
    adapter.write_text(
        textwrap.dedent(
            """
            def run(case):
                if case["id"] == "greet":
                    return "hello from adapter"
                return {"text": "looked up", "tool_calls": [{"name": "lookup"}]}
            """
        ),
        encoding="utf-8",
    )
    code, out, _ = run_cli("test", str(suite), "--adapter", f"{adapter}:run")
    assert code == 0
    assert "2/2 passed (100.0%)" in out
    assert "adapter" in out

    broken = tmp_path / "broken_adapter.py"
    broken.write_text("def run(case):\n    raise RuntimeError('rate limited')\n", encoding="utf-8")
    code, out, _ = run_cli("test", str(suite), "--adapter", f"{broken}:run", "--format", "json")
    assert code == 1
    data = json.loads(out)
    assert data["cases"][0]["failures"][0]["assertion"] == "adapter"
    assert "rate limited" in data["cases"][0]["failures"][0]["message"]

    code, _, err = run_cli("test", str(suite), "--adapter", f"{tmp_path / 'missing.py'}:run")
    assert code == 2 and "adapter file not found" in err
    code, _, err = run_cli("test", str(suite), "--adapter", "no_colon_here")
    assert code == 2 and "adapter must be" in err
    code, _, err = run_cli("test", str(suite), "--adapter", f"{adapter}:missing_func")
    assert code == 2 and "not found" in err


def test_toml_suite_via_cli(run_cli, tmp_path, write_jsonl):
    pytest.importorskip("tomllib")
    suite = tmp_path / "suite.toml"
    suite.write_text(
        'name = "toml-cli"\n'
        "[[cases]]\n"
        'id = "greet"\n'
        "[cases.expect]\n"
        'regex_match = ["hello"]\n',
        encoding="utf-8",
    )
    cassette = write_jsonl("c.jsonl", [{"case_id": "greet", "response": {"text": "hello"}}])
    code, out, _ = run_cli("test", str(suite), "--cassette", str(cassette), "--format", "json")
    assert code == 0
    assert json.loads(out)["suite"] == "toml-cli"


def test_version(run_cli):
    code, out, _ = run_cli("version")
    assert code == 0 and out.strip() == "prompt-snap 0.1.0"
    code, out, _ = run_cli("--version")
    assert "prompt-snap 0.1.0" in out


def test_python_executable_hint_in_adapter_doc():
    assert sys.version_info >= (3, 10)
