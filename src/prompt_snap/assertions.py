"""Run a case's expectations against a single recorded/adaptive response."""

from __future__ import annotations

import json
import re
from typing import Any

from .models import Case, CaseResult, Failure


def called_tool_names(response: dict[str, Any]) -> list[str]:
    """Extract tool names from a response's ``tool_calls`` list."""
    calls = response.get("tool_calls") or []
    names: list[str] = []
    if not isinstance(calls, list):
        return names
    for call in calls:
        if isinstance(call, str):
            names.append(call)
        elif isinstance(call, dict):
            name = call.get("name") or call.get("tool")
            if not name and isinstance(call.get("function"), dict):
                name = call["function"].get("name")
            if isinstance(name, str) and name:
                names.append(name)
    return names


def output_text(response: dict[str, Any]) -> str:
    text = response.get("text")
    if isinstance(text, str):
        return text
    if "json" in response and response["json"] is not None:
        return json.dumps(response["json"], ensure_ascii=False)
    return ""


def output_json(response: dict[str, Any]) -> tuple[bool, Any]:
    """Return (is_json, value) for the response's structured output."""
    if "json" in response and response["json"] is not None:
        return True, response["json"]
    text = response.get("text")
    if isinstance(text, str):
        stripped = text.strip()
        if stripped[:1] in ("{", "["):
            try:
                return True, json.loads(stripped)
            except json.JSONDecodeError:
                return False, None
    return False, None


def get_dotted(obj: Any, dotted: str) -> tuple[bool, Any]:
    current = obj
    for part in dotted.split("."):
        if isinstance(current, dict) and part in current:
            current = current[part]
        else:
            return False, None
    return True, current


def json_type_name(value: Any) -> str:
    """Human/JSON name for a Python value's type."""
    if value is None:
        return "null"
    if isinstance(value, bool):
        return "boolean"
    if isinstance(value, int):
        return "integer"
    if isinstance(value, float):
        return "number"
    if isinstance(value, str):
        return "string"
    if isinstance(value, list):
        return "array"
    if isinstance(value, dict):
        return "object"
    return type(value).__name__


def type_matches(value: Any, expected: str) -> bool:
    if expected == "any":
        return True
    if expected == "string":
        return isinstance(value, str)
    if expected == "number":
        return isinstance(value, (int, float)) and not isinstance(value, bool)
    if expected == "integer":
        return isinstance(value, int) and not isinstance(value, bool)
    if expected == "boolean":
        return isinstance(value, bool)
    if expected == "array":
        return isinstance(value, list)
    if expected == "object":
        return isinstance(value, dict)
    if expected == "null":
        return value is None
    return False


def _truncate(text: str, limit: int = 120) -> str:
    return text if len(text) <= limit else text[: limit - 1] + "…"


def evaluate_response(case: Case, response: dict[str, Any]) -> CaseResult:
    """Evaluate every expectation in ``case.expect`` against ``response``."""
    expect = case.expect
    failures: list[Failure] = []
    checks_total = 0
    checks_failed = 0

    # 1) tool calls ----------------------------------------------------------
    called = called_tool_names(response)
    for tool in expect.must_call_tools:
        checks_total += 1
        if tool not in called:
            checks_failed += 1
            failures.append(
                Failure(
                    assertion="must_call_tools",
                    message=f"missing required tool call '{tool}' (called: {', '.join(called) or 'none'})",
                    expected=tool,
                    actual=", ".join(called) or "none",
                )
            )
    for tool in expect.forbid_tools:
        checks_total += 1
        if tool in called:
            checks_failed += 1
            failures.append(
                Failure(
                    assertion="forbid_tools",
                    message=f"forbidden tool '{tool}' was called",
                    expected=f"not {tool}",
                    actual=", ".join(called) or "none",
                )
            )

    # 2) JSON schema keys -----------------------------------------------------
    schema = expect.json_schema_keys
    if schema:
        is_json, payload = output_json(response)
        if isinstance(schema, list):
            for key in schema:
                checks_total += 1
                if not is_json:
                    checks_failed += 1
                    failures.append(
                        Failure(
                            assertion="json_schema_keys",
                            message=f"response is not valid JSON; expected key '{key}'",
                            expected=key,
                            actual=_truncate(output_text(response)),
                        )
                    )
                    continue
                found, _ = get_dotted(payload, key)
                if not found:
                    checks_failed += 1
                    failures.append(
                        Failure(
                            assertion="json_schema_keys",
                            message=f"missing JSON key '{key}'",
                            expected=key,
                            actual=_truncate(output_text(response)),
                        )
                    )
        else:
            for key, expected_type in schema.items():
                checks_total += 1
                if not is_json:
                    checks_failed += 1
                    failures.append(
                        Failure(
                            assertion="json_schema_keys",
                            message=f"response is not valid JSON; expected key '{key}' ({expected_type})",
                            expected=f"{key}: {expected_type}",
                            actual=_truncate(output_text(response)),
                        )
                    )
                    continue
                found, value = get_dotted(payload, key)
                if not found:
                    checks_failed += 1
                    failures.append(
                        Failure(
                            assertion="json_schema_keys",
                            message=f"missing JSON key '{key}'",
                            expected=f"{key}: {expected_type}",
                            actual=_truncate(output_text(response)),
                        )
                    )
                elif not type_matches(value, expected_type):
                    checks_failed += 1
                    actual_type = json_type_name(value)
                    failures.append(
                        Failure(
                            assertion="json_schema_keys",
                            message=f"JSON key '{key}' has type {actual_type}, expected {expected_type}",
                            expected=f"{key}: {expected_type}",
                            actual=f"{key}: {actual_type}",
                        )
                    )

    # 3) regex checks ---------------------------------------------------------
    text = output_text(response)
    for pattern in expect.regex_match:
        checks_total += 1
        if not re.search(pattern, text):
            checks_failed += 1
            failures.append(
                Failure(
                    assertion="regex_match",
                    message=f"text does not match /{pattern}/",
                    expected=f"/{pattern}/",
                    actual=_truncate(text),
                )
            )
    for pattern in expect.forbid_regex:
        checks_total += 1
        if re.search(pattern, text):
            checks_failed += 1
            failures.append(
                Failure(
                    assertion="forbid_regex",
                    message=f"text matches forbidden pattern /{pattern}/",
                    expected=f"no /{pattern}/",
                    actual=_truncate(text),
                )
            )

    # 4) length ---------------------------------------------------------------
    if expect.max_chars is not None:
        checks_total += 1
        if len(text) > expect.max_chars:
            checks_failed += 1
            failures.append(
                Failure(
                    assertion="max_chars",
                    message=f"response is {len(text)} chars, limit is {expect.max_chars}",
                    expected=f"<= {expect.max_chars} chars",
                    actual=f"{len(text)} chars",
                )
            )

    if checks_total == 0:
        # A case with no assertions still needs a recorded response.
        checks_total = 1
        checks_passed = 1
    else:
        checks_passed = checks_total - checks_failed
    return CaseResult(
        case_id=case.id,
        passed=not failures,
        failures=failures,
        checks_total=checks_total,
        checks_passed=checks_passed,
    )
