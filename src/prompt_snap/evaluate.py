"""Evaluate a whole suite against a response source and compare two runs."""

from __future__ import annotations

from typing import Any, Callable

from .assertions import evaluate_response
from .models import CaseDelta, CaseResult, CompareResult, EvalResult, Failure, Suite


def evaluate_suite(suite: Suite, responses: dict[str, dict[str, Any]], label: str, source: str) -> EvalResult:
    """Evaluate every suite case against ``responses`` keyed by case id."""
    known_ids = {case.id for case in suite.cases}
    results: list[CaseResult] = []
    for case in suite.cases:
        response = responses.get(case.id)
        if response is None:
            results.append(
                CaseResult(
                    case_id=case.id,
                    passed=False,
                    failures=[
                        Failure(
                            assertion="cassette",
                            message=f"no recorded response for case '{case.id}' in {label}",
                            expected="a cassette record",
                            actual="missing",
                        )
                    ],
                    checks_total=1,
                    checks_passed=0,
                )
            )
            continue
        results.append(evaluate_response(case, response))
    extra = sorted(set(responses) - known_ids)
    return EvalResult(suite_name=suite.name, label=label, source=source, cases=results, extra_case_ids=extra)


def evaluate_with_adapter(
    suite: Suite,
    adapter: Callable[[dict[str, Any]], Any],
    label: str = "adapter",
) -> EvalResult:
    """Evaluate a suite by calling a user-supplied adapter function per case."""
    responses: dict[str, dict[str, Any]] = {}
    adapter_errors: dict[str, str] = {}
    for case in suite.cases:
        try:
            raw = adapter(case.to_dict())
        except Exception as exc:  # user adapter failures become case failures
            adapter_errors[case.id] = f"adapter error: {type(exc).__name__}: {exc}"
            continue
        if isinstance(raw, str):
            responses[case.id] = {"text": raw}
        elif isinstance(raw, dict):
            responses[case.id] = dict(raw)
        else:
            adapter_errors[case.id] = f"adapter returned unsupported type {type(raw).__name__}"

    result = evaluate_suite(suite, responses, label=label, source="adapter")
    for case_result in result.cases:
        error = adapter_errors.get(case_result.case_id)
        if error:
            case_result.passed = False
            case_result.checks_passed = 0
            case_result.failures = [
                Failure(
                    assertion="adapter",
                    message=error,
                    expected="a response dict or string",
                    actual="adapter error",
                )
            ]
            case_result.checks_total = max(case_result.checks_total, 1)
    return result


def compare_results(base: EvalResult, head: EvalResult) -> CompareResult:
    """Compare two evaluations of the same suite case by case."""
    base_cases = {c.case_id: c for c in base.cases}
    head_cases = {c.case_id: c for c in head.cases}
    ordered_ids = [c.case_id for c in head.cases] + [c.case_id for c in base.cases if c.case_id not in head_cases]
    regressions: list[CaseDelta] = []
    fixes: list[CaseDelta] = []
    unchanged_pass: list[str] = []
    unchanged_fail: list[CaseDelta] = []

    for case_id in ordered_ids:
        base_case = base_cases.get(case_id)
        head_case = head_cases.get(case_id)
        if base_case is None or head_case is None:
            # Case only present on one side: treat as a regression if it only exists in head and fails.
            if base_case is None and head_case is not None and not head_case.passed:
                regressions.append(
                    CaseDelta(case_id, True, False, [], list(head_case.failures))
                )
            continue
        delta = CaseDelta(
            case_id=case_id,
            base_passed=base_case.passed,
            head_passed=head_case.passed,
            base_failures=list(base_case.failures),
            head_failures=list(head_case.failures),
        )
        if base_case.passed and not head_case.passed:
            regressions.append(delta)
        elif not base_case.passed and head_case.passed:
            fixes.append(delta)
        elif base_case.passed and head_case.passed:
            unchanged_pass.append(case_id)
        else:
            unchanged_fail.append(delta)

    return CompareResult(
        suite_name=head.suite_name or base.suite_name,
        base=base,
        head=head,
        regressions=regressions,
        fixes=fixes,
        unchanged_pass=unchanged_pass,
        unchanged_fail=unchanged_fail,
    )
