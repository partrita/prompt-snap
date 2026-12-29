from __future__ import annotations

import json

import pytest

from prompt_snap.cassette import load_cassette
from prompt_snap.evaluate import compare_results, evaluate_suite
from prompt_snap.init_cmd import InitError, init_project
from prompt_snap.suite import load_suite


def test_init_project_creates_starter_files(tmp_path):
    created = init_project(tmp_path / "starter")
    assert [p.name for p in created] == ["suite.json", "cassette_v1.jsonl", "cassette_v2.jsonl"]
    for path in created:
        assert path.is_file()
    suite = load_suite(tmp_path / "starter" / "suite.json")
    assert suite.name == "prompt-snap-starter"
    assert [c.id for c in suite.cases] == ["greeting", "weather-tool", "structured-answer"]
    v1 = load_cassette(tmp_path / "starter" / "cassette_v1.jsonl")
    v2 = load_cassette(tmp_path / "starter" / "cassette_v2.jsonl")
    assert v1.label == "v1" and v2.label == "v2"
    assert set(v1.records) == set(v2.records) == {c.id for c in suite.cases}


def test_init_project_starter_v1_passes_and_v2_regresses(tmp_path):
    init_project(tmp_path / "starter")
    suite = load_suite(tmp_path / "starter" / "suite.json")
    v1 = load_cassette(tmp_path / "starter" / "cassette_v1.jsonl")
    v2 = load_cassette(tmp_path / "starter" / "cassette_v2.jsonl")
    res1 = evaluate_suite(suite, v1.records, v1.label, v1.source)
    res2 = evaluate_suite(suite, v2.records, v2.label, v2.source)
    assert res1.pass_rate == 100.0
    assert res2.pass_rate < 100.0
    compare = compare_results(res1, res2)
    assert [d.case_id for d in compare.regressions] == ["weather-tool"]


def test_init_project_refuses_non_empty_directory(tmp_path):
    target = tmp_path / "busy"
    target.mkdir()
    (target / "something.txt").write_text("keep me", encoding="utf-8")
    with pytest.raises(InitError):
        init_project(target)
    assert (target / "something.txt").exists()
    assert not (target / "suite.json").exists()


def test_init_project_force_overwrites(tmp_path):
    target = tmp_path / "busy"
    target.mkdir()
    (target / "suite.json").write_text("old", encoding="utf-8")
    init_project(target, force=True)
    data = json.loads((target / "suite.json").read_text(encoding="utf-8"))
    assert data["name"] == "prompt-snap-starter"


def test_init_project_target_is_file(tmp_path):
    path = tmp_path / "file.txt"
    path.write_text("x", encoding="utf-8")
    with pytest.raises(InitError):
        init_project(path)
