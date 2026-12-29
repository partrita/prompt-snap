from __future__ import annotations

import json
from pathlib import Path

import pytest

from prompt_snap.cli import main


@pytest.fixture
def run_cli(capsys):
    def _run(*args: str) -> tuple[int, str, str]:
        try:
            code = main(list(args))
        except SystemExit as exc:  # argparse --version / --help
            code = int(exc.code or 0)
        captured = capsys.readouterr()
        return code, captured.out, captured.err

    return _run


@pytest.fixture
def write_json(tmp_path: Path):
    def _write(rel: str, data: object) -> Path:
        path = tmp_path / rel
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(json.dumps(data, ensure_ascii=False, indent=2), encoding="utf-8")
        return path

    return _write


@pytest.fixture
def write_jsonl(tmp_path: Path):
    def _write(rel: str, records: list[dict]) -> Path:
        path = tmp_path / rel
        path.parent.mkdir(parents=True, exist_ok=True)
        lines = []
        for record in records:
            if isinstance(record, str):
                lines.append(record)
            else:
                lines.append(json.dumps(record, ensure_ascii=False))
        path.write_text("\n".join(lines) + "\n", encoding="utf-8")
        return path

    return _write
