from __future__ import annotations

import pytest

from prompt_snap.cassette import CassetteError, load_cassette, parse_cassette_lines


def test_parse_cassette_records_and_label():
    lines = [
        "# comment line",
        "",
        '{"case_id": "a", "version": "v2", "response": {"text": "hello"}}',
        '{"case_id": "b", "response": {"text": "world", "tool_calls": [{"name": "t"}]}}',
        '{"case_id": "c", "version": "v2", "response": {"json": {"k": 1}}}',
    ]
    cassette = parse_cassette_lines(lines, source="c.jsonl")
    assert set(cassette.records) == {"a", "b", "c"}
    assert cassette.label == "v2"
    assert cassette.records["a"] == {"text": "hello"}
    assert cassette.records["b"]["tool_calls"] == [{"name": "t"}]


def test_parse_cassette_label_fallbacks():
    assert parse_cassette_lines(['{"case_id": "a", "response": "text"}'], source="x.jsonl").label == "x"
    explicit = parse_cassette_lines(['{"case_id": "a", "response": "t"}'], source="x.jsonl", label="mine")
    assert explicit.label == "mine"


def test_parse_cassette_string_response_is_text():
    cassette = parse_cassette_lines(['{"case_id": "a", "response": "plain string"}'])
    assert cassette.records["a"] == {"text": "plain string"}


def test_parse_cassette_prompt_version_used_as_label():
    cassette = parse_cassette_lines(['{"case_id": "a", "prompt_version": "p3", "response": {"text": "t"}}'])
    assert cassette.label == "p3"


def test_parse_cassette_duplicate_case_id_last_wins():
    cassette = parse_cassette_lines(
        [
            '{"case_id": "a", "response": {"text": "first"}}',
            '{"case_id": "a", "response": {"text": "second"}}',
        ]
    )
    assert cassette.records["a"]["text"] == "second"


@pytest.mark.parametrize(
    "line,message",
    [
        ("{not json", "invalid JSON"),
        ("[1,2,3]", "must be a JSON object"),
        ('{"response": {"text": "x"}}', "case_id"),
        ('{"case_id": "a"}', "response"),
        ('{"case_id": "a", "response": 5}', "must be an object"),
        ('{"case_id": "a", "response": {"text": 5}}', "text"),
        ('{"case_id": "a", "response": {"tool_calls": "lookup"}}', "tool_calls"),
    ],
)
def test_parse_cassette_errors(line, message):
    with pytest.raises(CassetteError) as exc:
        parse_cassette_lines([line], source="c.jsonl")
    assert message in str(exc.value)


def test_load_cassette_from_file(tmp_path, write_jsonl):
    path = write_jsonl(
        "v1.jsonl",
        [
            {"case_id": "a", "version": "v1", "response": {"text": "hi"}},
            {"case_id": "b", "version": "v1", "response": {"text": "yo"}},
        ],
    )
    cassette = load_cassette(path)
    assert cassette.label == "v1"
    assert set(cassette.records) == {"a", "b"}
    assert load_cassette(path, label="custom").label == "custom"


def test_load_cassette_missing_file(tmp_path):
    with pytest.raises(CassetteError):
        load_cassette(tmp_path / "missing.jsonl")
