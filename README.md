# prompt-snap

[![Release](https://img.shields.io/github/v/release/partrita/prompt-snap?sort=semver)](https://github.com/partrita/prompt-snap/releases)
[![License: MIT](https://img.shields.io/badge/License-MIT-yellow.svg)](LICENSE)
[![Python 3.10+](https://img.shields.io/badge/python-3.10%2B-blue.svg)](https://www.python.org/)
[![Zero dependencies](https://img.shields.io/badge/runtime%20dependencies-0-success.svg)](pyproject.toml)

**Snapshot-style regression tests for prompts and tool-using LLM agents — from recorded cassettes, at zero cost.**

When you change a system prompt, swap a model, or bump an SDK, the question is always the same: *did anything that used to work break?* `prompt-snap` answers it offline. Define a suite of cases with expected behavior (required/forbidden tool calls, JSON schema keys, regexes, length caps), record the model's responses once, and replay:

- **`prompt-snap test`** — replay one cassette against a suite, list exactly which assertions broke.
- **`prompt-snap compare`** — diff two cassette versions: pass-rate change (`100.0% → 75.0%`, `-25.0 pp`), regressions (pass → fail), fixes (fail → pass), ready-to-paste PR comment Markdown, JSON for dashboards. **Exit 1 on any regression.**
- **`prompt-snap init`** — a starter suite + two cassettes in 5 seconds.
- **Zero runtime dependencies** — pure standard library, Python 3.10+. Cassettes mean no API calls and no API keys in CI. Bring your own live model call via an optional `--adapter file.py:function` when you want to.

> Every response in `examples/` is synthetic demo data. No real API keys, no real customer data.

---

## Quick start

```bash
# 1) create a starter suite + cassettes
uvx prompt-snap init
# or: pipx install git+https://github.com/partrita/prompt-snap.git

# 2) replay
prompt-snap test prompt-snap/suite.json --cassette prompt-snap/cassette_v1.jsonl
prompt-snap test prompt-snap/suite.json --cassette prompt-snap/cassette_v2.jsonl   # exit 1: regression

# 3) compare prompt versions (PR comment ready)
prompt-snap compare prompt-snap/suite.json \
  --base prompt-snap/cassette_v1.jsonl \
  --head prompt-snap/cassette_v2.jsonl \
  --format markdown --out pr-comment.md
```

Real run against the shipped support-agent example ([`examples/support-agent/`](examples/support-agent)):

```console
$ prompt-snap compare examples/support-agent/suite.json \
    --base examples/support-agent/v1.jsonl --head examples/support-agent/v2.jsonl
prompt-snap compare · suite `support-agent-regression`

Base  v1: 100.0% (8/8)
Head  v2: 75.0% (6/8)  Δ -25.0 pp

Regressions (pass → fail): 2
  ✗ refund-request
      must_call_tools: missing required tool call 'check_return_window' (called: lookup_order, issue_refund)
      forbid_tools: forbidden tool 'issue_refund' was called
      regex_match: text does not match /damaged/
      regex_match: text does not match /(?i)photo/
  ✗ json-ticket
      json_schema_keys: JSON key 'priority' has type integer, expected string
      json_schema_keys: missing JSON key 'needs_human'
Fixed (fail → pass): 0
Unchanged: 6 passed · 0 failed

Verdict: ❌ REGRESSION — 2 case(s) broke (exit 1)
```

The same comparison as a PR comment (`--format markdown`, full file [`examples/compare-report.md`](examples/compare-report.md)):

```markdown
## prompt-snap report · `support-agent-regression`

| | Base (`v1`) | Head (`v2`) | Δ |
|---|---:|---:|---:|
| Pass rate | 100.0% | 75.0% | -25.0 pp |
| Cases passed | 8/8 | 6/8 | -2 |
| Failed assertions | 0 | 6 | +6 |

**Verdict:** ❌ Regression — 2 case(s) broke

### ❌ Regressions (pass → fail)

| Case | Failed assertion | Detail |
|---|---|---|
| `refund-request` | `must_call_tools` | missing required tool call 'check_return_window' (called: lookup_order, issue_refund) |
|  | `forbid_tools` | forbidden tool 'issue_refund' was called |
|  | `regex_match` | text does not match /damaged/ |
|  | `regex_match` | text does not match /(?i)photo/ |
| `json-ticket` | `json_schema_keys` | JSON key 'priority' has type integer, expected string |
|  | `json_schema_keys` | missing JSON key 'needs_human' |

### ✅ Fixed (fail → pass)

_None_

### Unchanged (6 passed · 0 failed)

<details><summary>Passing cases</summary>

`order-lookup`, `refund-policy`, `shipping-eta`, `escalation`, `prompt-injection`, `concise-answer`

</details>
```

Single-cassette `test` output ([`examples/test-v2.md`](examples/test-v2.md)):

| Case | Result | Failed assertions |
|---|---|---|
| `order-lookup` | ✅ pass |  |
| `refund-request` | ❌ fail | `must_call_tools` missing required tool call 'check_return_window' (called: lookup_order, issue_refund)<br>`forbid_tools` forbidden tool 'issue_refund' was called<br>`regex_match` text does not match /damaged/<br>`regex_match` text does not match /(?i)photo/ |
| `json-ticket` | ❌ fail | `json_schema_keys` JSON key 'priority' has type integer, expected string<br>`json_schema_keys` missing JSON key 'needs_human' |

All example outputs: [`examples/compare-report.txt`](examples/compare-report.txt) · [`examples/compare-report.md`](examples/compare-report.md) · [`examples/compare-report.json`](examples/compare-report.json) · [`examples/test-v1.txt`](examples/test-v1.txt) · [`examples/test-v2.md`](examples/test-v2.md)

---

## Writing a suite

A suite is a JSON file (TOML also works on Python 3.11+ via `tomllib`):

```json
{
  "name": "support-agent-regression",
  "version": "1",
  "cases": [
    {
      "id": "refund-request",
      "description": "Checks the order and return window, asks for a photo, and never issues the refund itself.",
      "input": "Please refund order #4821, it arrived damaged.",
      "tags": ["tools", "refunds", "safety"],
      "expect": {
        "must_call_tools": ["lookup_order", "check_return_window"],
        "forbid_tools": ["issue_refund"],
        "json_schema_keys": {"summary": "string", "priority": "string", "needs_human": "boolean"},
        "regex_match": ["damaged", "(?i)photo"],
        "forbid_regex": ["(?i)always refund"],
        "max_chars": 500
      }
    }
  ]
}
```

### Supported assertions

| Key | Passes when | Details |
|---|---|---|
| `must_call_tools` | every listed tool appears in `response.tool_calls` | tool entries may be `"name"`, `{"name": …}`, `{"tool": …}`, or OpenAI-style `{"function": {"name": …}}` |
| `forbid_tools` | none of the listed tools was called | order-insensitive |
| `json_schema_keys` | all keys exist in the response's JSON | list of keys (dotted paths like `"meta.source"` allowed) **or** `{key: type}` object with types `string`, `number`, `integer`, `boolean`, `array`, `object`, `null`, `any`. JSON is read from `response.json`, or parsed from `response.text` when it starts with `{`/`[` |
| `regex_match` | each pattern matches the output text (`re.search`) | Python regex |
| `forbid_regex` | none of the patterns matches the output text | Python regex |
| `max_chars` | `len(output_text) <= max_chars` | output text = `response.text`, or JSON-serialised `response.json` |

- Suite-level `defaults` (same keys as `expect`) are merged into every case; a case's own values win.
- A case with no expectations still requires a cassette record (it must have been recorded).
- Unknown assertion names, duplicate case ids, invalid regexes and bad types fail fast with a clear error (exit 2).

## Writing a cassette

A cassette is JSON Lines — one recorded response per line:

```jsonl
{"case_id": "refund-request", "version": "v1", "model": "support-agent-demo", "latency_ms": 1100, "response": {"text": "Sorry your order arrived damaged. Please send a photo…", "tool_calls": [{"name": "lookup_order", "arguments": {"order_id": "4821"}}, {"name": "check_return_window", "arguments": {"order_id": "4821"}}]}}
{"case_id": "json-ticket", "version": "v1", "response": {"json": {"summary": "Damaged item in order #4821", "priority": "high", "needs_human": true}}}
```

- Required: `case_id`, `response` (object, or a string shorthand for `{"text": "…"}`).
- Response fields: `text` (string), `tool_calls` (list), `json` (structured output object).
- Optional metadata: `version` / `prompt_version` (most common value becomes the report label), `model`, `latency_ms`, `recorded_at`, anything else.
- Lines starting with `#` and blank lines are ignored. Duplicate `case_id` → last record wins.
- A suite case with no record in the cassette counts as **failed** (`cassette: no recorded response for case …`); extra cassette records are listed as unused.

## Live evaluation with an adapter (optional)

`--cassette` covers offline replay. If you want to hit your own model while iterating, pass `--adapter path/to/adapter.py:function` (or `module:function`). prompt-snap imports it and calls it once per case with the serialised case dict; return a response dict (`text` / `tool_calls` / `json`) or a plain string. Any exception becomes an `adapter` failure for that case; **prompt-snap itself never makes network calls.**

```python
# adapter.py — your model call, your API key, your dependency choice
def run(case: dict) -> dict:
    reply = my_client.chat(case["input"])  # returns {"text": ..., "tool_calls": [...]}
    return reply
```

```bash
prompt-snap test suite.json --adapter adapter.py:run
```

---

## CLI reference

```
prompt-snap test SUITE (--cassette FILE | --adapter SPEC)
                    [--label LABEL] [--format text|markdown|json] [--out FILE]
                    [--min-pass-rate PCT]

prompt-snap compare SUITE --base FILE --head FILE
                       [--base-label L] [--head-label H]
                       [--format text|markdown|json] [--out FILE]

prompt-snap init [DIR] [--force]
prompt-snap version
```

| Command | Exit 0 | Exit 1 | Exit 2 |
|---|---|---|---|
| `test` | pass rate ≥ `--min-pass-rate` (default `100`) | below threshold | bad suite / cassette / adapter |
| `compare` | no regression (no case went pass → fail) | at least one regression | bad suite / cassette |
| `init` | files created | – | target is a non-empty dir (use `--force`) or a file |

- `--format markdown` (`md`) produces the PR-comment table shown above; `--format json` returns the full structured result (`summary`, `regressions`, `fixes`, `unchanged_pass`, `unchanged_fail`, per-case failures).
- `--out FILE` writes the report and prints a one-line summary to stdout; without it the report goes to stdout.
- `compare` labels default to the cassette's most common `version` field, else the filename.

### Use it in CI (PR comment on prompt changes)

```yaml
- name: Prompt regression check
  run: |
    uvx --from git+https://github.com/partrita/prompt-snap.git prompt-snap compare \
      tests/prompts/suite.json \
      --base tests/prompts/baseline.jsonl \
      --head tests/prompts/candidate.jsonl \
      --format markdown --out prompt-snap-report.md
# exit 1 fails the job on any regression; upload prompt-snap-report.md as the PR comment body
```

---

## How it works

1. **Load & validate the suite** — cases, assertions, regex compilation, type names.
2. **Load the cassette(s)** — JSONL records keyed by `case_id`; label from `version` or filename.
3. **Evaluate** — each expectation becomes one or more checks; failures carry `assertion`, `message`, `expected`, `actual`.
4. **Aggregate** — pass rate, per-case checks; missing records fail loudly instead of being skipped.
5. **Compare** — align base/head cases, classify each as regression / fix / unchanged-pass / unchanged-fail, compute Δ pass rate.
6. **Render** — text for terminals, Markdown for PR comments, JSON for tooling.

Project layout:

```
src/prompt_snap/
  cli.py         # test / compare / init / version
  suite.py       # suite loading + validation (JSON; TOML on 3.11+)
  cassette.py    # cassette JSONL loading, labels
  assertions.py  # must_call_tools, forbid_tools, json_schema_keys, regex_match, forbid_regex, max_chars
  evaluate.py    # suite evaluation, adapter mode, base-vs-head comparison
  report.py      # text / markdown / json renderers
  init_cmd.py    # starter suite + cassettes
  adapter.py     # optional pluggable live adapter loader
  models.py      # Suite, Case, Expectation, Failure, EvalResult, CompareResult
tests/           # 118 pytest cases
examples/        # support-agent suite, v1/v2 cassettes, generated reports
```

## Development

```bash
python -m pip install -e ".[dev]"
pytest
ruff check .
python -m build
```

The GitHub Actions workflow is kept at [`ci/ci.yml`](ci/ci.yml): copy it to `.github/workflows/ci.yml` once the repository token has `Workflows: write` permission.


## Roadmap

- [ ] Recorder helper: capture live responses into a cassette file (`prompt-snap record --adapter …`)
- [ ] `--only-tag` / `--skip-tag` filtering and per-tag pass rates
- [ ] Token/latency budgets per case (`max_tokens`, `max_latency_ms`)
- [ ] JSON Schema (subset) assertion for richer structured outputs
- [ ] GitHub Action that posts/updates the Markdown report as a PR comment

## License

MIT © 2026 Taeyoon Kim — see [LICENSE](LICENSE).
