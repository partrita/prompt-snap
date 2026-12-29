"""Load recorded response cassettes (JSON Lines)."""

from __future__ import annotations

import json
from collections import Counter
from dataclasses import dataclass, field
from pathlib import Path
from typing import Any


class CassetteError(ValueError):
    """Raised when a cassette file cannot be read or has invalid records."""


@dataclass
class Cassette:
    records: dict[str, dict[str, Any]] = field(default_factory=dict)
    label: str = "cassette"
    source: str = "<cassette>"
    raw_versions: list[str] = field(default_factory=list)


def _normalise_response(value: Any, where: str) -> dict[str, Any]:
    if isinstance(value, str):
        return {"text": value}
    if not isinstance(value, dict):
        raise CassetteError(f"{where}: 'response' must be an object (or a string)")
    response = dict(value)
    if "tool_calls" in response and response["tool_calls"] is not None and not isinstance(response["tool_calls"], list):
        raise CassetteError(f"{where}: 'response.tool_calls' must be a list")
    if "text" in response and response["text"] is not None and not isinstance(response["text"], str):
        raise CassetteError(f"{where}: 'response.text' must be a string")
    return response


def parse_cassette_lines(lines: list[str], source: str = "<cassette>", label: str | None = None) -> Cassette:
    records: dict[str, dict[str, Any]] = {}
    versions: list[str] = []
    for line_no, raw_line in enumerate(lines, start=1):
        line = raw_line.strip()
        if not line or line.startswith("#"):
            continue
        try:
            record = json.loads(line)
        except json.JSONDecodeError as exc:
            raise CassetteError(f"{source}:{line_no}: invalid JSON: {exc.msg}") from exc
        if not isinstance(record, dict):
            raise CassetteError(f"{source}:{line_no}: record must be a JSON object")
        case_id = record.get("case_id")
        if not isinstance(case_id, str) or not case_id:
            raise CassetteError(f"{source}:{line_no}: 'case_id' is required")
        if "response" not in record:
            raise CassetteError(f"{source}:{line_no}: 'response' is required for case {case_id!r}")
        records[case_id] = _normalise_response(record["response"], f"{source}:{line_no}")
        version = record.get("version") or record.get("prompt_version")
        if isinstance(version, str) and version:
            versions.append(version)
    resolved_label = label or (Counter(versions).most_common(1)[0][0] if versions else Path(source).stem)
    return Cassette(records=records, label=resolved_label, source=source, raw_versions=versions)


def load_cassette(path: Path | str, label: str | None = None) -> Cassette:
    target = Path(path)
    if not target.is_file():
        raise CassetteError(f"cassette file not found: {target}")
    try:
        text = target.read_text(encoding="utf-8")
    except OSError as exc:
        raise CassetteError(f"cannot read cassette {target}: {exc}") from exc
    return parse_cassette_lines(text.splitlines(), source=str(target), label=label)
