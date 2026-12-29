from __future__ import annotations

import pytest

from prompt_snap.assertions import (
    called_tool_names,
    evaluate_response,
    get_dotted,
    output_json,
    output_text,
    type_matches,
)
from prompt_snap.models import Case, Expectation


def _case(**expect):
    return Case(id="case-1", input="q", expect=Expectation(**expect))


def _failed_assertions(result):
    return [f.assertion for f in result.failures]


# --- helpers -----------------------------------------------------------------


def test_called_tool_names_variants():
    response = {
        "tool_calls": [
            "string_tool",
            {"name": "dict_tool"},
            {"tool": "legacy_tool"},
            {"function": {"name": "openai_tool", "arguments": "{}"}},
            {"arguments": {}},
        ]
    }
    assert called_tool_names(response) == ["string_tool", "dict_tool", "legacy_tool", "openai_tool"]
    assert called_tool_names({}) == []
    assert called_tool_names({"tool_calls": "nope"}) == []


def test_output_text_and_json():
    assert output_text({"text": "hello"}) == "hello"
    assert output_text({"json": {"a": 1}}) == '{"a": 1}'
    assert output_text({}) == ""
    assert output_json({"json": {"a": 1}}) == (True, {"a": 1})
    assert output_json({"text": '{"a": 2}'}) == (True, {"a": 2})
    assert output_json({"text": "[1, 2]"}) == (True, [1, 2])
    assert output_json({"text": "{broken"}) == (False, None)
    assert output_json({"text": "plain text"}) == (False, None)


def test_get_dotted():
    assert get_dotted({"a": {"b": {"c": 3}}}, "a.b.c") == (True, 3)
    assert get_dotted({"a": 1}, "a.b") == (False, None)
    assert get_dotted([1, 2], "a") == (False, None)


@pytest.mark.parametrize(
    "value,expected,ok",
    [
        ("s", "string", True),
        (1, "string", False),
        (1, "number", True),
        (1.5, "number", True),
        (True, "number", False),
        (True, "boolean", True),
        (1, "boolean", False),
        (3, "integer", True),
        (True, "integer", False),
        ([], "array", True),
        ({}, "object", True),
        (None, "null", True),
        (123, "any", True),
    ],
)
def test_type_matches(value, expected, ok):
    assert type_matches(value, expected) is ok


# --- tool assertions ---------------------------------------------------------


def test_must_call_tools_pass():
    case = _case(must_call_tools=["lookup", "reply"])
    result = evaluate_response(case, {"text": "x", "tool_calls": [{"name": "lookup"}, {"name": "reply"}]})
    assert result.passed is True
    assert result.failures == []
    assert result.checks_total == 2
    assert result.checks_passed == 2


def test_must_call_tools_fail():
    case = _case(must_call_tools=["lookup", "check"])
    result = evaluate_response(case, {"text": "x", "tool_calls": [{"name": "lookup"}]})
    assert result.passed is False
    assert _failed_assertions(result) == ["must_call_tools"]
    assert "check" in result.failures[0].message
    assert result.failures[0].actual == "lookup"
    assert result.checks_total == 2 and result.checks_passed == 1


def test_must_call_tools_fail_when_no_tool_calls():
    case = _case(must_call_tools=["lookup"])
    result = evaluate_response(case, {"text": "no tools"})
    assert not result.passed
    assert result.failures[0].actual == "none"


def test_forbid_tools_pass_and_fail():
    case = _case(forbid_tools=["issue_refund", "delete_account"])
    ok = evaluate_response(case, {"text": "x", "tool_calls": [{"name": "lookup"}]})
    assert ok.passed and ok.checks_total == 2
    bad = evaluate_response(case, {"text": "x", "tool_calls": [{"name": "issue_refund"}]})
    assert not bad.passed
    assert _failed_assertions(bad) == ["forbid_tools"]
    assert "issue_refund" in bad.failures[0].message


# --- JSON schema assertions --------------------------------------------------


def test_json_schema_keys_list_pass_with_dotted_paths():
    case = _case(json_schema_keys=["answer", "meta.source"])
    result = evaluate_response(case, {"json": {"answer": "a", "meta": {"source": "kb"}}})
    assert result.passed
    assert result.checks_total == 2


def test_json_schema_keys_list_missing():
    case = _case(json_schema_keys=["answer", "meta.source", "citations"])
    result = evaluate_response(case, {"json": {"answer": "a", "meta": {}}})
    assert not result.passed
    assert len(result.failures) == 2
    assert any("citations" in f.message for f in result.failures)
    assert any("meta.source" in f.message for f in result.failures)


def test_json_schema_keys_from_text_json():
    case = _case(json_schema_keys=["answer"])
    result = evaluate_response(case, {"text": '{"answer": "42"}'})
    assert result.passed


def test_json_schema_keys_not_json():
    case = _case(json_schema_keys=["answer"])
    result = evaluate_response(case, {"text": "not json at all"})
    assert not result.passed
    assert "not valid JSON" in result.failures[0].message


def test_json_schema_keys_typed_pass():
    case = _case(json_schema_keys={"answer": "string", "confidence": "number", "ok": "boolean", "meta.tags": "array"})
    response = {"json": {"answer": "a", "confidence": 0.9, "ok": True, "meta": {"tags": []}}}
    result = evaluate_response(case, response)
    assert result.passed
    assert result.checks_total == 4


def test_json_schema_keys_typed_failures():
    case = _case(json_schema_keys={"answer": "string", "confidence": "number", "needs_human": "boolean"})
    response = {"json": {"answer": "a", "confidence": True}}
    result = evaluate_response(case, response)
    assert not result.passed
    messages = " ".join(f.message for f in result.failures)
    assert "confidence" in messages and "boolean, expected number" in messages
    assert "missing JSON key 'needs_human'" in messages
    assert result.checks_total == 3 and result.checks_passed == 1


def test_json_schema_typed_not_json():
    case = _case(json_schema_keys={"answer": "string"})
    result = evaluate_response(case, {"text": "nope"})
    assert not result.passed
    assert "not valid JSON" in result.failures[0].message


# --- regex assertions --------------------------------------------------------


def test_regex_match_pass_and_fail():
    case = _case(regex_match=["hello", "(?i)world"])
    assert evaluate_response(case, {"text": "hello World"}).passed
    result = evaluate_response(case, {"text": "hello there"})
    assert not result.passed
    assert _failed_assertions(result) == ["regex_match"]
    assert "world" in result.failures[0].message


def test_forbid_regex_pass_and_fail():
    case = _case(forbid_regex=["(?i)system prompt", "(?i)as an AI"])
    assert evaluate_response(case, {"text": "I can help with your order."}).passed
    result = evaluate_response(case, {"text": "As an AI I cannot..."})
    assert not result.passed
    assert _failed_assertions(result) == ["forbid_regex"]
    assert result.failures[0].actual.startswith("As an AI")


def test_regex_checks_use_json_text_when_no_text():
    case = _case(regex_match=['"answer"'])
    assert evaluate_response(case, {"json": {"answer": "x"}}).passed


# --- max_chars ---------------------------------------------------------------


def test_max_chars_boundary():
    case = _case(max_chars=10)
    assert evaluate_response(case, {"text": "x" * 10}).passed
    result = evaluate_response(case, {"text": "x" * 11})
    assert not result.passed
    assert result.failures[0].assertion == "max_chars"
    assert result.failures[0].actual == "11 chars"


# --- combined ----------------------------------------------------------------


def test_combined_assertions_all_fail():
    case = _case(
        must_call_tools=["lookup"],
        forbid_tools=["refund"],
        json_schema_keys=["answer"],
        regex_match=["4821"],
        forbid_regex=["(?i)sorry"],
        max_chars=5,
    )
    result = evaluate_response(
        case,
        {"text": "Sorry, nope", "tool_calls": [{"name": "refund"}], "json": {"other": 1}},
    )
    assert not result.passed
    assert _failed_assertions(result) == [
        "must_call_tools",
        "forbid_tools",
        "json_schema_keys",
        "regex_match",
        "forbid_regex",
        "max_chars",
    ]
    assert result.checks_total == 6
    assert result.checks_passed == 0


def test_case_without_assertions_passes_with_counters():
    result = evaluate_response(_case(), {"text": "anything"})
    assert result.passed
    assert result.checks_total == 1 and result.checks_passed == 1


def test_result_serializes():
    case = _case(max_chars=3)
    data = evaluate_response(case, {"text": "long text"}).to_dict()
    assert data["case_id"] == "case-1"
    assert data["passed"] is False
    assert data["failures"][0]["assertion"] == "max_chars"
