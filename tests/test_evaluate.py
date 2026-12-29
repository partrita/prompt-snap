from __future__ import annotations

from prompt_snap.evaluate import compare_results, evaluate_suite, evaluate_with_adapter
from prompt_snap.models import Case, Expectation, Suite


def _suite() -> Suite:
    return Suite(
        name="demo",
        cases=[
            Case(id="a", expect=Expectation(regex_match=["hi"])),
            Case(id="b", expect=Expectation(must_call_tools=["lookup"])),
        ],
    )


def test_evaluate_suite_all_pass():
    result = evaluate_suite(_suite(), {"a": {"text": "hi there"}, "b": {"tool_calls": ["lookup"]}}, "v1", "c.jsonl")
    assert result.total == 2 and result.passed == 2 and result.failed == 0
    assert result.pass_rate == 100.0
    assert result.label == "v1"
    assert result.failures_count() == 0


def test_evaluate_suite_missing_record_is_failure():
    result = evaluate_suite(_suite(), {"a": {"text": "hi"}}, "v1", "c.jsonl")
    assert result.passed == 1 and result.failed == 1
    assert result.pass_rate == 50.0
    missing = next(c for c in result.cases if c.case_id == "b")
    assert missing.passed is False
    assert missing.failures[0].assertion == "cassette"
    assert "no recorded response" in missing.failures[0].message


def test_evaluate_suite_extra_records_ignored_and_listed():
    result = evaluate_suite(
        _suite(),
        {"a": {"text": "hi"}, "b": {"tool_calls": ["lookup"]}, "zzz": {"text": "unused"}},
        "v1",
        "c.jsonl",
    )
    assert result.extra_case_ids == ["zzz"]
    assert result.pass_rate == 100.0


def test_evaluate_suite_pass_rate_rounding():
    suite = Suite(name="s", cases=[Case(id=str(i), expect=Expectation(max_chars=2)) for i in range(3)])
    result = evaluate_suite(suite, {str(i): {"text": "ok" if i == 0 else "too long"} for i in range(3)}, "v", "c")
    assert result.passed == 1
    assert result.pass_rate == 33.3


def test_evaluate_suite_to_dict():
    result = evaluate_suite(_suite(), {"a": {"text": "hi"}, "b": {"tool_calls": ["lookup"]}}, "v1", "c.jsonl")
    data = result.to_dict()
    assert data["suite"] == "demo"
    assert data["cassette"] == "v1"
    assert data["summary"] == {"total": 2, "passed": 2, "failed": 0, "pass_rate": 100.0, "failures": 0}
    assert len(data["cases"]) == 2


def test_evaluate_with_adapter_accepts_str_and_dict():
    def adapter(case):
        if case["id"] == "a":
            return "hi from adapter"
        return {"tool_calls": [{"name": "lookup"}]}

    result = evaluate_with_adapter(_suite(), adapter, label="live")
    assert result.passed == 2
    assert result.label == "live"
    assert result.source == "adapter"


def test_evaluate_with_adapter_error_becomes_case_failure():
    def adapter(case):
        raise RuntimeError("boom")

    result = evaluate_with_adapter(_suite(), adapter)
    assert result.failed == 2
    assert all(c.failures[0].assertion == "adapter" for c in result.cases)
    assert "boom" in result.cases[0].failures[0].message


def test_evaluate_with_adapter_unsupported_return_type():
    result = evaluate_with_adapter(_suite(), lambda case: 123)
    assert result.failed == 2
    assert "unsupported type" in result.cases[0].failures[0].message


def test_compare_results_regression_and_fix():
    suite = _suite()
    base = evaluate_suite(
        suite,
        {"a": {"text": "hi"}, "b": {"tool_calls": ["lookup"]}},
        "v1",
        "v1.jsonl",
    )
    head = evaluate_suite(
        suite,
        {"a": {"text": "nope"}, "b": {"tool_calls": ["lookup"]}},
        "v2",
        "v2.jsonl",
    )
    compare = compare_results(base, head)
    assert [d.case_id for d in compare.regressions] == ["a"]
    assert compare.fixes == []
    assert compare.unchanged_pass == ["b"]
    assert compare.unchanged_fail == []
    assert compare.pass_rate_delta == -50.0
    assert compare.ok is False
    data = compare.to_dict()
    assert data["summary"]["regressions"] == 1
    assert data["summary"]["regression"] is True
    assert data["regressions"][0]["head_failures"][0]["assertion"] == "regex_match"


def test_compare_results_fix_and_no_regression():
    suite = _suite()
    base = evaluate_suite(suite, {"a": {"text": "no"}, "b": {"tool_calls": ["lookup"]}}, "v1", "v1")
    head = evaluate_suite(suite, {"a": {"text": "hi"}, "b": {"tool_calls": ["lookup"]}}, "v2", "v2")
    compare = compare_results(base, head)
    assert [d.case_id for d in compare.fixes] == ["a"]
    assert compare.regressions == []
    assert compare.ok is True
    assert compare.pass_rate_delta == 50.0


def test_compare_results_unchanged_failure_and_rate_delta():
    suite = _suite()
    base = evaluate_suite(suite, {"a": {"text": "hi"}, "b": {"tool_calls": []}}, "v1", "v1")
    head = evaluate_suite(suite, {"a": {"text": "hi"}, "b": {"tool_calls": []}}, "v2", "v2")
    compare = compare_results(base, head)
    assert [d.case_id for d in compare.unchanged_fail] == ["b"]
    assert compare.unchanged_pass == ["a"]
    assert compare.regressions == [] and compare.fixes == []
    assert compare.pass_rate_delta == 0.0
    assert compare.ok is True


def test_compare_results_case_only_in_head_failing_is_regression():
    base = evaluate_suite(Suite(name="demo", cases=[Case(id="a")]), {"a": {"text": "x"}}, "v1", "v1")
    head = evaluate_suite(
        Suite(name="demo", cases=[Case(id="a"), Case(id="new", expect=Expectation(max_chars=1))]),
        {"a": {"text": "x"}, "new": {"text": "too long"}},
        "v2",
        "v2",
    )
    compare = compare_results(base, head)
    assert [d.case_id for d in compare.regressions] == ["new"]
    assert compare.ok is False
