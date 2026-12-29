from __future__ import annotations

import pytest

from prompt_snap.suite import SuiteError, load_suite, load_suite_text, parse_suite


def _base_suite():
    return {
        "name": "demo",
        "cases": [
            {
                "id": "c1",
                "input": "hello",
                "expect": {
                    "must_call_tools": ["lookup"],
                    "forbid_tools": ["delete"],
                    "json_schema_keys": ["answer", "meta.source"],
                    "regex_match": ["hi"],
                    "forbid_regex": ["sorry"],
                    "max_chars": 100,
                },
            }
        ],
    }


def test_parse_suite_full_case():
    suite = parse_suite(_base_suite())
    assert suite.name == "demo"
    case = suite.cases[0]
    assert case.id == "c1"
    assert case.input == "hello"
    assert case.expect.must_call_tools == ["lookup"]
    assert case.expect.forbid_tools == ["delete"]
    assert case.expect.json_schema_keys == ["answer", "meta.source"]
    assert case.expect.regex_match == ["hi"]
    assert case.expect.forbid_regex == ["sorry"]
    assert case.expect.max_chars == 100
    assert case.expect.to_dict()["max_chars"] == 100


def test_parse_suite_defaults_merged():
    data = {
        "name": "d",
        "defaults": {"forbid_regex": ["as an AI"], "max_chars": 50},
        "cases": [{"id": "a", "expect": {"max_chars": 20}}, {"id": "b"}],
    }
    suite = parse_suite(data)
    assert suite.cases[0].expect.max_chars == 20
    assert suite.cases[0].expect.forbid_regex == ["as an AI"]
    assert suite.cases[1].expect.max_chars == 50


def test_parse_suite_typed_json_schema():
    data = {
        "name": "typed",
        "cases": [{"id": "a", "expect": {"json_schema_keys": {"answer": "string", "n": "integer", "ok": "any"}}}],
    }
    suite = parse_suite(data)
    assert suite.cases[0].expect.json_schema_keys == {"answer": "string", "n": "integer", "ok": "any"}


@pytest.mark.parametrize(
    "mutate,message",
    [
        (lambda d: d.pop("cases"), "non-empty 'cases'"),
        (lambda d: d.update(cases=[]), "non-empty 'cases'"),
        (lambda d: d["cases"][0].pop("id"), "id is required"),
        (lambda d: d["cases"].append(dict(d["cases"][0])), "duplicate case id"),
        (lambda d: d["cases"][0].update(input=123), "input must be a string"),
        (lambda d: d["cases"][0].update(expect={"unknown_rule": []}), "unknown assertion"),
        (lambda d: d["cases"][0].update(expect={"must_call_tools": "lookup"}), "list of non-empty strings"),
        (lambda d: d["cases"][0].update(expect={"max_chars": 0}), "positive integer"),
        (lambda d: d["cases"][0].update(expect={"max_chars": True}), "positive integer"),
        (lambda d: d["cases"][0].update(expect={"json_schema_keys": ["ok"], "regex_match": ["("]}), "invalid regex"),
        (lambda d: d["cases"][0].update(expect={"json_schema_keys": {"a": "str"}}), "unknown type"),
        (lambda d: d["cases"][0].update(expect={"json_schema_keys": 5}), "json_schema_keys must be"),
    ],
)
def test_parse_suite_validation_errors(mutate, message):
    data = _base_suite()
    mutate(data)
    with pytest.raises(SuiteError) as exc:
        parse_suite(data)
    assert message in str(exc.value)


def test_parse_suite_rejects_non_object():
    with pytest.raises(SuiteError):
        parse_suite(["not", "an", "object"])  # type: ignore[arg-type]


def test_load_suite_from_file(tmp_path, write_json):
    path = write_json("suite.json", _base_suite())
    suite = load_suite(path)
    assert suite.name == "demo"


def test_load_suite_default_name_from_filename(tmp_path, write_json):
    path = write_json("my-suite.json", {"cases": [{"id": "a"}]})
    suite = load_suite(path)
    assert suite.name == "my-suite"


def test_load_suite_invalid_json(tmp_path):
    path = tmp_path / "bad.json"
    path.write_text("{not json", encoding="utf-8")
    with pytest.raises(SuiteError) as exc:
        load_suite(path)
    assert "invalid JSON" in str(exc.value)


def test_load_suite_missing_file(tmp_path):
    with pytest.raises(SuiteError):
        load_suite(tmp_path / "nope.json")


def test_load_suite_unsupported_suffix(tmp_path):
    path = tmp_path / "suite.yaml"
    path.write_text("name: x", encoding="utf-8")
    with pytest.raises(SuiteError):
        load_suite(path)


def test_load_suite_toml_when_available(tmp_path):
    tomllib = pytest.importorskip("tomllib")
    assert tomllib is not None
    path = tmp_path / "suite.toml"
    path.write_text(
        'name = "toml-suite"\n'
        "[[cases]]\n"
        'id = "a"\n'
        'input = "hi"\n'
        "[cases.expect]\n"
        'regex_match = ["hello"]\n'
        "max_chars = 80\n",
        encoding="utf-8",
    )
    suite = load_suite(path)
    assert suite.name == "toml-suite"
    assert suite.cases[0].expect.max_chars == 80


def test_load_suite_text_helper():
    suite = load_suite_text('{"cases": [{"id": "x"}]}')
    assert suite.cases[0].id == "x"
    with pytest.raises(SuiteError):
        load_suite_text("{")
