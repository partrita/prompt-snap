"""Data models for prompt-snap suites, cassettes and results."""

from __future__ import annotations

from dataclasses import asdict, dataclass, field
from typing import Any

ASSERTION_NAMES: tuple[str, ...] = (
    "must_call_tools",
    "forbid_tools",
    "json_schema_keys",
    "regex_match",
    "forbid_regex",
    "max_chars",
)

JSON_TYPES: tuple[str, ...] = (
    "string",
    "number",
    "integer",
    "boolean",
    "array",
    "object",
    "null",
    "any",
)


@dataclass
class Expectation:
    must_call_tools: list[str] = field(default_factory=list)
    forbid_tools: list[str] = field(default_factory=list)
    json_schema_keys: list[str] | dict[str, str] = field(default_factory=list)
    regex_match: list[str] = field(default_factory=list)
    forbid_regex: list[str] = field(default_factory=list)
    max_chars: int | None = None

    def to_dict(self) -> dict[str, Any]:
        return {
            "must_call_tools": list(self.must_call_tools),
            "forbid_tools": list(self.forbid_tools),
            "json_schema_keys": (
                dict(self.json_schema_keys) if isinstance(self.json_schema_keys, dict) else list(self.json_schema_keys)
            ),
            "regex_match": list(self.regex_match),
            "forbid_regex": list(self.forbid_regex),
            "max_chars": self.max_chars,
        }


@dataclass
class Case:
    id: str
    input: str = ""
    description: str = ""
    expect: Expectation = field(default_factory=Expectation)
    tags: list[str] = field(default_factory=list)

    def to_dict(self) -> dict[str, Any]:
        return {
            "id": self.id,
            "input": self.input,
            "description": self.description,
            "tags": list(self.tags),
            "expect": self.expect.to_dict(),
        }


@dataclass
class Suite:
    name: str
    cases: list[Case]
    version: str = "1"
    description: str = ""

    def case_by_id(self) -> dict[str, Case]:
        return {case.id: case for case in self.cases}


@dataclass
class Failure:
    assertion: str
    message: str
    expected: str = ""
    actual: str = ""

    def to_dict(self) -> dict[str, Any]:
        return asdict(self)


@dataclass
class CaseResult:
    case_id: str
    passed: bool
    failures: list[Failure] = field(default_factory=list)
    checks_total: int = 0
    checks_passed: int = 0

    def to_dict(self) -> dict[str, Any]:
        return {
            "case_id": self.case_id,
            "passed": self.passed,
            "checks_total": self.checks_total,
            "checks_passed": self.checks_passed,
            "failures": [f.to_dict() for f in self.failures],
        }


@dataclass
class EvalResult:
    suite_name: str
    label: str
    source: str
    cases: list[CaseResult]
    extra_case_ids: list[str] = field(default_factory=list)

    @property
    def total(self) -> int:
        return len(self.cases)

    @property
    def passed(self) -> int:
        return sum(1 for c in self.cases if c.passed)

    @property
    def failed(self) -> int:
        return sum(1 for c in self.cases if not c.passed)

    @property
    def pass_rate(self) -> float:
        if not self.cases:
            return 0.0
        return round(100.0 * self.passed / self.total, 1)

    def failures_count(self) -> int:
        return sum(len(c.failures) for c in self.cases)

    def to_dict(self) -> dict[str, Any]:
        return {
            "suite": self.suite_name,
            "cassette": self.label,
            "source": self.source,
            "summary": {
                "total": self.total,
                "passed": self.passed,
                "failed": self.failed,
                "pass_rate": self.pass_rate,
                "failures": self.failures_count(),
            },
            "extra_case_ids": list(self.extra_case_ids),
            "cases": [c.to_dict() for c in self.cases],
        }


@dataclass
class CaseDelta:
    case_id: str
    base_passed: bool
    head_passed: bool
    base_failures: list[Failure] = field(default_factory=list)
    head_failures: list[Failure] = field(default_factory=list)

    def to_dict(self) -> dict[str, Any]:
        return {
            "case_id": self.case_id,
            "base_passed": self.base_passed,
            "head_passed": self.head_passed,
            "base_failures": [f.to_dict() for f in self.base_failures],
            "head_failures": [f.to_dict() for f in self.head_failures],
        }


@dataclass
class CompareResult:
    suite_name: str
    base: EvalResult
    head: EvalResult
    regressions: list[CaseDelta] = field(default_factory=list)
    fixes: list[CaseDelta] = field(default_factory=list)
    unchanged_pass: list[str] = field(default_factory=list)
    unchanged_fail: list[CaseDelta] = field(default_factory=list)

    @property
    def pass_rate_delta(self) -> float:
        return round(self.head.pass_rate - self.base.pass_rate, 1)

    @property
    def ok(self) -> bool:
        return not self.regressions

    def to_dict(self) -> dict[str, Any]:
        return {
            "suite": self.suite_name,
            "base": self.base.to_dict(),
            "head": self.head.to_dict(),
            "summary": {
                "base_pass_rate": self.base.pass_rate,
                "head_pass_rate": self.head.pass_rate,
                "pass_rate_delta": self.pass_rate_delta,
                "base_passed": self.base.passed,
                "head_passed": self.head.passed,
                "total": self.base.total,
                "regressions": len(self.regressions),
                "fixes": len(self.fixes),
                "unchanged_pass": len(self.unchanged_pass),
                "unchanged_fail": len(self.unchanged_fail),
                "regression": not self.ok,
            },
            "regressions": [d.to_dict() for d in self.regressions],
            "fixes": [d.to_dict() for d in self.fixes],
            "unchanged_pass": list(self.unchanged_pass),
            "unchanged_fail": [d.to_dict() for d in self.unchanged_fail],
        }
