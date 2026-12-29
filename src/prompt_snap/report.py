"""Render prompt-snap test and compare results as text, Markdown or JSON."""

from __future__ import annotations

import json

from .models import CaseDelta, CaseResult, CompareResult, EvalResult, Failure


def _fmt_rate(value: float) -> str:
    return f"{value:.1f}%"


def _fmt_delta(value: float) -> str:
    return f"{value:+.1f} pp"


def _escape_cell(text: str) -> str:
    return str(text).replace("|", "\\|").replace("\n", " ")


def _failure_line(failure: Failure) -> str:
    return f"{failure.assertion}: {failure.message}"


def _failure_cells(failures: list[Failure]) -> str:
    if not failures:
        return ""
    return "<br>".join(f"`{_escape_cell(f.assertion)}` {_escape_cell(f.message)}" for f in failures)


# ---------------------------------------------------------------------------
# test (single cassette) renderers


def render_test_text(result: EvalResult, min_pass_rate: float = 100.0) -> str:
    lines: list[str] = []
    lines.append(f"prompt-snap test · suite `{result.suite_name}` · cassette `{result.label}` ({result.source})")
    lines.append("")
    for case in result.cases:
        if case.passed:
            lines.append(f"PASS  {case.case_id}")
        else:
            lines.append(f"FAIL  {case.case_id}")
            for failure in case.failures:
                lines.append(f"      ✗ {_failure_line(failure)}")
    if result.extra_case_ids:
        lines.append("")
        lines.append(f"note: {len(result.extra_case_ids)} cassette record(s) not used by the suite: "
                     + ", ".join(result.extra_case_ids))
    lines.append("")
    ok = result.pass_rate >= min_pass_rate
    lines.append(
        f"Summary: {result.passed}/{result.total} passed ({_fmt_rate(result.pass_rate)}) · "
        f"{result.failures_count()} failed assertion(s) · threshold {_fmt_rate(min_pass_rate)}"
    )
    lines.append(f"Result: {'PASS' if ok else 'FAIL'}")
    return "\n".join(lines) + "\n"


def render_test_markdown(result: EvalResult, min_pass_rate: float = 100.0) -> str:
    ok = result.pass_rate >= min_pass_rate
    lines: list[str] = []
    lines.append(f"# prompt-snap test report · `{result.suite_name}`")
    lines.append("")
    verdict = "✅ PASS" if ok else "❌ FAIL"
    lines.append(
        f"**Cassette:** `{result.label}` · **Pass rate:** {_fmt_rate(result.pass_rate)} "
        f"({result.passed}/{result.total}) · **Verdict:** {verdict}"
    )
    lines.append("")
    lines.append("| Case | Result | Failed assertions |")
    lines.append("|---|---|---|")
    for case in result.cases:
        icon = "✅ pass" if case.passed else "❌ fail"
        lines.append(f"| `{case.case_id}` | {icon} | {_failure_cells(case.failures)} |")
    lines.append("")
    return "\n".join(lines)


def render_test_json(result: EvalResult, min_pass_rate: float = 100.0) -> str:
    payload = result.to_dict()
    payload["summary"]["min_pass_rate"] = min_pass_rate
    payload["summary"]["ok"] = result.pass_rate >= min_pass_rate
    return json.dumps(payload, indent=2, ensure_ascii=False)


# ---------------------------------------------------------------------------
# compare renderers


def _delta_detail(delta: CaseDelta) -> list[str]:
    """Lines describing what failed in head (for regressions) or base (for fixes)."""
    if not delta.head_passed and delta.head_failures:
        return [_failure_line(f) for f in delta.head_failures]
    if delta.base_passed is False and delta.base_failures:
        return [_failure_line(f) for f in delta.base_failures]
    return ["case failed"]


def render_compare_text(compare: CompareResult) -> str:
    base, head = compare.base, compare.head
    lines: list[str] = []
    lines.append(f"prompt-snap compare · suite `{compare.suite_name}`")
    lines.append("")
    lines.append(f"Base  {base.label}: {_fmt_rate(base.pass_rate)} ({base.passed}/{base.total})")
    lines.append(
        f"Head  {head.label}: {_fmt_rate(head.pass_rate)} ({head.passed}/{head.total})  "
        f"Δ {_fmt_delta(compare.pass_rate_delta)}"
    )
    lines.append("")
    lines.append(f"Regressions (pass → fail): {len(compare.regressions)}")
    for delta in compare.regressions:
        lines.append(f"  ✗ {delta.case_id}")
        for detail in _delta_detail(delta):
            lines.append(f"      {detail}")
    lines.append(f"Fixed (fail → pass): {len(compare.fixes)}")
    for delta in compare.fixes:
        lines.append(f"  ✓ {delta.case_id}")
    lines.append(f"Unchanged: {len(compare.unchanged_pass)} passed · {len(compare.unchanged_fail)} failed")
    lines.append("")
    if compare.ok:
        lines.append("Verdict: ✅ NO REGRESSION (exit 0)")
    else:
        lines.append(f"Verdict: ❌ REGRESSION — {len(compare.regressions)} case(s) broke (exit 1)")
    return "\n".join(lines) + "\n"


def render_compare_markdown(compare: CompareResult) -> str:
    base, head = compare.base, compare.head
    lines: list[str] = []
    lines.append(f"## prompt-snap report · `{compare.suite_name}`")
    lines.append("")
    lines.append(f"| | Base (`{base.label}`) | Head (`{head.label}`) | Δ |")
    lines.append("|---|---:|---:|---:|")
    lines.append(
        f"| Pass rate | {_fmt_rate(base.pass_rate)} | {_fmt_rate(head.pass_rate)} "
        f"| {_fmt_delta(compare.pass_rate_delta)} |"
    )
    lines.append(
        f"| Cases passed | {base.passed}/{base.total} | {head.passed}/{head.total} "
        f"| {head.passed - base.passed:+d} |"
    )
    lines.append(
        f"| Failed assertions | {base.failures_count()} | {head.failures_count()} "
        f"| {head.failures_count() - base.failures_count():+d} |"
    )
    lines.append("")
    if compare.ok:
        lines.append("**Verdict:** ✅ No regression")
    else:
        lines.append(f"**Verdict:** ❌ Regression — {len(compare.regressions)} case(s) broke")
    lines.append("")

    lines.append("### ❌ Regressions (pass → fail)")
    lines.append("")
    if compare.regressions:
        lines.append("| Case | Failed assertion | Detail |")
        lines.append("|---|---|---|")
        for delta in compare.regressions:
            first = True
            for failure in delta.head_failures or [Failure("case", "case failed without detail")]:
                case_cell = f"`{delta.case_id}`" if first else ""
                first = False
                lines.append(
                    f"| {case_cell} | `{_escape_cell(failure.assertion)}` | {_escape_cell(failure.message)} |"
                )
    else:
        lines.append("_None_")
    lines.append("")

    lines.append("### ✅ Fixed (fail → pass)")
    lines.append("")
    if compare.fixes:
        lines.append("| Case | Previously failing |")
        lines.append("|---|---|")
        for delta in compare.fixes:
            prev = "<br>".join(
                f"`{_escape_cell(f.assertion)}` {_escape_cell(f.message)}" for f in delta.base_failures
            ) or "case failed"
            lines.append(f"| `{delta.case_id}` | {prev} |")
    else:
        lines.append("_None_")
    lines.append("")

    lines.append(
        f"### Unchanged ({len(compare.unchanged_pass)} passed · {len(compare.unchanged_fail)} failed)"
    )
    lines.append("")
    if compare.unchanged_pass:
        lines.append("<details><summary>Passing cases</summary>")
        lines.append("")
        lines.append(", ".join(f"`{case_id}`" for case_id in compare.unchanged_pass))
        lines.append("")
        lines.append("</details>")
        lines.append("")
    if compare.unchanged_fail:
        lines.append("| Still failing | Detail |")
        lines.append("|---|---|")
        for delta in compare.unchanged_fail:
            detail = "<br>".join(
                f"`{_escape_cell(f.assertion)}` {_escape_cell(f.message)}" for f in delta.head_failures
            ) or "case failed"
            lines.append(f"| `{delta.case_id}` | {detail} |")
        lines.append("")
    return "\n".join(lines)


def render_compare_json(compare: CompareResult) -> str:
    return json.dumps(compare.to_dict(), indent=2, ensure_ascii=False)


def render_test(result: EvalResult, fmt: str, min_pass_rate: float = 100.0) -> str:
    if fmt == "json":
        return render_test_json(result, min_pass_rate)
    if fmt == "markdown":
        return render_test_markdown(result, min_pass_rate)
    return render_test_text(result, min_pass_rate)


def render_compare(compare: CompareResult, fmt: str) -> str:
    if fmt == "json":
        return render_compare_json(compare)
    if fmt == "markdown":
        return render_compare_markdown(compare)
    return render_compare_text(compare)


def failed_case_ids(result: EvalResult) -> list[str]:
    return [case.case_id for case in result.cases if not case.passed]


def case_result_map(result: EvalResult) -> dict[str, CaseResult]:
    return {case.case_id: case for case in result.cases}
