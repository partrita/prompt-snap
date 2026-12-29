"""Load and validate prompt-snap test suites (JSON, or TOML on Python 3.11+)."""

from __future__ import annotations

import json
import re
from pathlib import Path
from typing import Any

from .models import ASSERTION_NAMES, JSON_TYPES, Case, Expectation, Suite


class SuiteError(ValueError):
    """Raised when a suite file is missing, malformed or has invalid assertions."""


LIST_ASSERTIONS = ("must_call_tools", "forbid_tools", "regex_match", "forbid_regex")


def _string_list(value: Any, where: str) -> list[str]:
    if value is None:
        return []
    if not isinstance(value, list) or not all(isinstance(item, str) and item for item in value):
        raise SuiteError(f"{where} must be a list of non-empty strings")
    return list(value)


def _parse_expect(raw: Any, where: str) -> Expectation:
    if raw is None:
        raw = {}
    if not isinstance(raw, dict):
        raise SuiteError(f"{where} must be an object")
    unknown = sorted(set(raw) - set(ASSERTION_NAMES))
    if unknown:
        allowed = ", ".join(ASSERTION_NAMES)
        raise SuiteError(f"{where} has unknown assertion(s): {', '.join(unknown)} (allowed: {allowed})")

    expect = Expectation()
    for key in LIST_ASSERTIONS:
        setattr(expect, key, _string_list(raw.get(key), f"{where}.{key}"))

    schema = raw.get("json_schema_keys")
    if schema is None:
        expect.json_schema_keys = []
    elif isinstance(schema, list):
        expect.json_schema_keys = _string_list(schema, f"{where}.json_schema_keys")
    elif isinstance(schema, dict):
        if not schema:
            raise SuiteError(f"{where}.json_schema_keys must not be empty")
        cleaned: dict[str, str] = {}
        for key, type_name in schema.items():
            if not isinstance(key, str) or not key:
                raise SuiteError(f"{where}.json_schema_keys has an empty key")
            if not isinstance(type_name, str) or type_name not in JSON_TYPES:
                raise SuiteError(
                    f"{where}.json_schema_keys['{key}'] has unknown type {type_name!r} "
                    f"(allowed: {', '.join(JSON_TYPES)})"
                )
            cleaned[key] = type_name
        expect.json_schema_keys = cleaned
    else:
        raise SuiteError(f"{where}.json_schema_keys must be a list of keys or a {{key: type}} object")

    max_chars = raw.get("max_chars")
    if max_chars is not None:
        if isinstance(max_chars, bool) or not isinstance(max_chars, int) or max_chars <= 0:
            raise SuiteError(f"{where}.max_chars must be a positive integer")
        expect.max_chars = max_chars

    for pattern in [*expect.regex_match, *expect.forbid_regex]:
        try:
            re.compile(pattern)
        except re.error as exc:
            raise SuiteError(f"{where} has an invalid regex {pattern!r}: {exc}") from exc
    return expect


def _merge_defaults(defaults: dict[str, Any], expect_raw: dict[str, Any]) -> dict[str, Any]:
    merged = dict(defaults)
    merged.update(expect_raw)
    return merged


def parse_suite(data: dict[str, Any], default_name: str = "suite") -> Suite:
    if not isinstance(data, dict):
        raise SuiteError("suite must be a JSON object")
    raw_cases = data.get("cases")
    if not isinstance(raw_cases, list) or not raw_cases:
        raise SuiteError("suite must contain a non-empty 'cases' list")
    defaults = data.get("defaults") or {}
    if not isinstance(defaults, dict):
        raise SuiteError("'defaults' must be an object")
    if defaults:
        unknown = sorted(set(defaults) - set(ASSERTION_NAMES))
        if unknown:
            raise SuiteError(f"'defaults' has unknown assertion(s): {', '.join(unknown)}")

    cases: list[Case] = []
    seen: set[str] = set()
    for index, raw_case in enumerate(raw_cases):
        where = f"cases[{index}]"
        if not isinstance(raw_case, dict):
            raise SuiteError(f"{where} must be an object")
        case_id = raw_case.get("id")
        if not isinstance(case_id, str) or not case_id.strip():
            raise SuiteError(f"{where}.id is required and must be a non-empty string")
        if case_id in seen:
            raise SuiteError(f"duplicate case id: {case_id!r}")
        seen.add(case_id)
        input_text = raw_case.get("input", "")
        if not isinstance(input_text, str):
            raise SuiteError(f"{where}.input must be a string")
        description = raw_case.get("description", "")
        if not isinstance(description, str):
            raise SuiteError(f"{where}.description must be a string")
        tags = _string_list(raw_case.get("tags", []), f"{where}.tags")
        expect_raw = raw_case.get("expect", {})
        if expect_raw is None:
            expect_raw = {}
        if not isinstance(expect_raw, dict):
            raise SuiteError(f"{where}.expect must be an object")
        if defaults:
            unknown = sorted(set(expect_raw) - set(ASSERTION_NAMES))
            if unknown:
                raise SuiteError(
                    f"{where}.expect has unknown assertion(s): {', '.join(unknown)}"
                )
            expect_raw = _merge_defaults(defaults, expect_raw)
        expect = _parse_expect(expect_raw, f"{where}.expect")
        cases.append(
            Case(id=case_id, input=input_text, description=description, expect=expect, tags=tags)
        )

    name = data.get("name", default_name)
    version = str(data.get("version", "1"))
    description = str(data.get("description", ""))
    return Suite(name=str(name), cases=cases, version=version, description=description)


def load_suite_text(text: str, source: str = "<suite>", default_name: str = "suite") -> Suite:
    try:
        data = json.loads(text)
    except json.JSONDecodeError as exc:
        raise SuiteError(f"{source}: invalid JSON at line {exc.lineno}, column {exc.colno}: {exc.msg}") from exc
    return parse_suite(data, default_name=default_name)


def load_suite(path: Path | str) -> Suite:
    target = Path(path)
    if not target.is_file():
        raise SuiteError(f"suite file not found: {target}")
    suffix = target.suffix.lower()
    if suffix == ".toml":
        try:
            import tomllib  # Python 3.11+
        except ModuleNotFoundError as exc:  # pragma: no cover - depends on interpreter
            raise SuiteError(
                "TOML suites need Python 3.11+ (tomllib); convert the suite to JSON on Python 3.10"
            ) from exc
        try:
            data = tomllib.loads(target.read_text(encoding="utf-8"))
        except Exception as exc:  # tomllib.TOMLDecodeError / ValueError
            raise SuiteError(f"{target}: invalid TOML: {exc}") from exc
        return parse_suite(data, default_name=target.stem)
    if suffix not in (".json", ""):
        raise SuiteError(f"unsupported suite format {suffix!r}; use .json (or .toml on Python 3.11+)")
    try:
        text = target.read_text(encoding="utf-8")
    except OSError as exc:
        raise SuiteError(f"cannot read suite {target}: {exc}") from exc
    return load_suite_text(text, source=str(target), default_name=target.stem)
