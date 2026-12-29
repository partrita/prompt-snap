from __future__ import annotations

import json

from prompt_snap.evaluate import compare_results, evaluate_suite
from prompt_snap.models import Case, Expectation, Failure, Suite
from prompt_snap.report import (
    case_result_map,
    failed_case_ids,
    render_compare,
    render_compare_json,
    render_compare_markdown,
    render_compare_text,
    render_test,
    render_test_json,
    render_test_markdown,
    render_test_text,
)


def _suite():
    return Suite(
        name="demo-suite",
        cases=[
            Case(id="ok-case", expect=Expectation(regex_match=["hi"], forbid_regex=["sorry"], max_chars=50)),
            Case(
                id="broken-case",
                expect=Expectation(must_call_tools=["lookup", "check"], json_schema_keys={"k": "string"}),
            ),
        ],
    )


def _results():
    base = evaluate_suite(
        _suite(),
        {
            "ok-case": {"text": "hi there"},
            "broken-case": {"tool_calls": ["lookup", "check"], "json": {"k": "v"}},
        },
        "v1",
        "v1.jsonl",
    )
    head = evaluate_suite(
        _suite(),
        {
            "ok-case": {"text": "sorry, hi"},
            "broken-case": {"tool_calls": ["lookup"], "json": {"k": 5}},
        },
        "v2",
        "v2.jsonl",
    )
    return base, head


def test_render_test_text_pass():
    base, _ = _results()
    text = render_test_text(base)
    assert "prompt-snap test · suite `demo-suite` · cassette `v1` (v1.jsonl)" in text
    assert "PASS  ok-case" in text
    assert "Summary: 2/2 passed (100.0%) · 0 failed assertion(s) · threshold 100.0%" in text
    assert "Result: PASS" in text


def test_render_test_text_fail_lists_failures():
    _, head = _results()
    text = render_test_text(head)
    assert "FAIL  ok-case" in text
    assert "✗ forbid_regex: text matches forbidden pattern /sorry/" in text
    assert "FAIL  broken-case" in text
    assert "✗ must_call_tools: missing required tool call 'check' (called: lookup)" in text
    assert "✗ json_schema_keys: JSON key 'k' has type integer, expected string" in text
    assert "Summary: 0/2 passed (0.0%)" in text
    assert "Result: FAIL" in text


def test_render_test_text_threshold_and_extra_note():
    base, _ = _results()
    base.extra_case_ids = ["aaa", "zzz"]
    text = render_test_text(base, min_pass_rate=100.0)
    assert "2 cassette record(s) not used by the suite: aaa, zzz" in text
    assert "threshold 100.0%" in text


def test_render_test_markdown():
    _, head = _results()
    md = render_test_markdown(head, min_pass_rate=50.0)
    assert md.startswith("# prompt-snap test report · `demo-suite`")
    assert "**Cassette:** `v2` · **Pass rate:** 0.0% (0/2) · **Verdict:** ❌ FAIL" in md
    assert "| `ok-case` | ❌ fail |" in md
    assert "`forbid_regex` text matches forbidden pattern /sorry/" in md
    passing = render_test_markdown(_results()[0])
    assert "✅ PASS" in passing and "| `ok-case` | ✅ pass |  |" in passing


def test_render_test_json():
    _, head = _results()
    data = json.loads(render_test_json(head, min_pass_rate=50.0))
    assert data["suite"] == "demo-suite"
    assert data["cassette"] == "v2"
    assert data["summary"]["total"] == 2
    assert data["summary"]["failed"] == 2
    assert data["summary"]["ok"] is False
    assert data["summary"]["min_pass_rate"] == 50.0
    assert data["cases"][0]["failures"][0]["assertion"] == "forbid_regex"


def test_render_compare_text_regression():
    base, head = _results()
    compare = compare_results(base, head)
    text = render_compare_text(compare)
    assert "Base  v1: 100.0% (2/2)" in text
    assert "Head  v2: 0.0% (0/2)  Δ -100.0 pp" in text
    assert "Regressions (pass → fail): 2" in text
    assert "  ✗ ok-case" in text
    assert "Fixed (fail → pass): 0" in text
    assert "Unchanged: 0 passed · 0 failed" in text
    assert "Verdict: ❌ REGRESSION — 2 case(s) broke (exit 1)" in text


def test_render_compare_text_ok():
    base, _ = _results()
    compare = compare_results(base, base)
    text = render_compare_text(compare)
    assert "Regressions (pass → fail): 0" in text
    assert "Unchanged: 2 passed · 0 failed" in text
    assert "Verdict: ✅ NO REGRESSION (exit 0)" in text


def test_render_compare_markdown_regression():
    base, head = _results()
    compare = compare_results(base, head)
    md = render_compare_markdown(compare)
    assert md.startswith("## prompt-snap report · `demo-suite`")
    assert "| Pass rate | 100.0% | 0.0% | -100.0 pp |" in md
    assert "| Cases passed | 2/2 | 0/2 | -2 |" in md
    assert "| Failed assertions | 0 | 3 | +3 |" in md
    assert "**Verdict:** ❌ Regression — 2 case(s) broke" in md
    assert "| `ok-case` | `forbid_regex` | text matches forbidden pattern /sorry/ |" in md
    assert "### ✅ Fixed (fail → pass)" in md
    assert "_None_" in md
    assert "<details><summary>Passing cases</summary>" not in md


def test_render_compare_markdown_ok_with_passing_details():
    base, _ = _results()
    compare = compare_results(base, base)
    md = render_compare_markdown(compare)
    assert "**Verdict:** ✅ No regression" in md
    assert "### ❌ Regressions (pass → fail)" in md
    assert "<summary>Passing cases</summary>" in md
    assert "`ok-case`, `broken-case`" in md


def test_render_compare_markdown_fixes_and_unchanged_fail():
    suite = Suite(
        name="s",
        cases=[
            Case(id="fixed", expect=Expectation(regex_match=["yes"])),
            Case(id="still-bad", expect=Expectation(regex_match=["never"])),
        ],
    )
    base = evaluate_suite(suite, {"fixed": {"text": "no"}, "still-bad": {"text": "nope"}}, "v1", "v1")
    head = evaluate_suite(suite, {"fixed": {"text": "yes"}, "still-bad": {"text": "nope"}}, "v2", "v2")
    md = render_compare_markdown(compare_results(base, head))
    assert "| `fixed` | `regex_match` text does not match /yes/ |" in md
    assert "| Still failing | Detail |" in md
    assert "| `still-bad` |" in md
    assert "**Verdict:** ✅ No regression" in md


def test_render_compare_markdown_escapes_pipes():
    suite = Suite(name="s", cases=[Case(id="x", expect=Expectation(regex_match=["a|b"]))])
    base = evaluate_suite(suite, {"x": {"text": "zzz"}}, "v1", "v1")
    head = evaluate_suite(suite, {"x": {"text": "zzz"}}, "v2", "v2")
    md = render_compare_markdown(compare_results(base, head))
    assert "a\\|b" in md


def test_render_compare_json():
    base, head = _results()
    data = json.loads(render_compare_json(compare_results(base, head)))
    assert data["summary"]["regression"] is True
    assert data["summary"]["regressions"] == 2
    assert data["base"]["summary"]["pass_rate"] == 100.0
    assert data["head"]["summary"]["pass_rate"] == 0.0


def test_render_dispatch():
    base, head = _results()
    assert render_test(base, "text").startswith("prompt-snap test")
    assert render_test(base, "markdown").startswith("# prompt-snap")
    assert json.loads(render_test(base, "json"))["suite"] == "demo-suite"
    compare = compare_results(base, head)
    assert render_compare(compare, "text").startswith("prompt-snap compare")
    assert render_compare(compare, "markdown").startswith("## prompt-snap report")
    assert json.loads(render_compare(compare, "json"))["suite"] == "demo-suite"


def test_helpers():
    base, head = _results()
    assert failed_case_ids(base) == []
    assert failed_case_ids(head) == ["ok-case", "broken-case"]
    assert set(case_result_map(base)) == {"ok-case", "broken-case"}
    failure = Failure("a", "b")
    assert failure.to_dict() == {"assertion": "a", "message": "b", "expected": "", "actual": ""}
