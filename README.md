# prompt-snap

[![Release](https://img.shields.io/github/v/release/partrita/prompt-snap?sort=semver)](https://github.com/partrita/prompt-snap/releases)
[![License: MIT](https://img.shields.io/badge/License-MIT-yellow.svg)](LICENSE)
[![Rust 1.80+](https://img.shields.io/badge/rust-1.80%2B-orange.svg?logo=rust&logoColor=white)](Cargo.toml)
[![pure Rust](https://img.shields.io/badge/pure%20Rust-single%20binary-brightgreen.svg)](Cargo.toml)

**Snapshot-style regression tests for prompts and tool-using LLM agents — from recorded cassettes, at zero cost.**

When you change a system prompt, swap a model, or bump an SDK, the question is always the same: *did anything that used to work break?* `prompt-snap` answers it offline. Define a suite of cases with expected behavior (required/forbidden tool calls, JSON schema keys, regexes, length caps), record the model's responses once, and replay:

- **`prompt-snap test`** — replay one cassette against a suite, list exactly which assertions broke.
- **`prompt-snap compare`** — diff two cassette versions: pass-rate change (`100.0% → 75.0%`, `-25.0 pp`), regressions (pass → fail), fixes (fail → pass), ready-to-paste PR comment Markdown, JSON for dashboards. **Exit 1 on any regression.**
- **`prompt-snap init`** — a starter suite + two cassettes in 5 seconds.
- **Zero runtime dependencies** — one static binary (only crate dependency: pure-Rust `regex`). Cassettes mean no API calls and no API keys in CI. Bring your own live model call via an optional `--adapter file.py:function` when you want to.

> Every response in `examples/` is synthetic demo data. No real API keys, no real customer data.

`prompt-snap` **v0.2.0 is a pure Rust rewrite (single static binary)**: same commands, same reports, same exit codes and
byte-identical output to v0.1.0 (version string aside), verified by a 267-case Python-vs-Rust parity harness (267/267
byte-identical). The v0.1.0 Python implementation is preserved at git tag `v0.1.0`.

<sub>v0.2.0 drops the Python runtime (2.03 MB stripped x86_64 Linux musl static binary; 6 packages in `Cargo.lock`: the
binary + `regex` 1.13.2 and its pure-Rust dependencies). JSON, a TOML suite parser and Python-compatible formatting are
in-crate. `--adapter` keeps loading your Python adapter by invoking `python3`.</sub>

## Install

**Prebuilt static binary (Linux x86_64, musl — no libc, no Python):** download the
`prompt-snap-x86_64-unknown-linux-musl` asset from the
[v0.2.0 release](https://github.com/partrita/prompt-snap/releases/tag/v0.2.0), `chmod +x` it and run it:

```bash
curl -LO https://github.com/partrita/prompt-snap/releases/download/v0.2.0/prompt-snap-x86_64-unknown-linux-musl
chmod +x prompt-snap-x86_64-unknown-linux-musl
mv prompt-snap-x86_64-unknown-linux-musl ~/.local/bin/prompt-snap
prompt-snap version
```

**From source** (Rust 1.80+):

```bash
git clone https://github.com/partrita/prompt-snap && cd prompt-snap
cargo build --release                                   # target/release/prompt-snap
# or install into ~/.cargo/bin:
cargo install --path .
# or a static musl build:
rustup target add x86_64-unknown-linux-musl
cargo build --release --target x86_64-unknown-linux-musl
```

---

## Quick start

```bash
# 1) create a starter suite + cassettes
prompt-snap init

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

A suite is a JSON file (`.toml` suites work too — parsed by the built-in TOML parser):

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
| `regex_match` | each pattern matches the output text (`re.search` semantics) | Rust `regex` engine |
| `forbid_regex` | none of the patterns matches the output text | Rust `regex` engine |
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

`--cassette` covers offline replay. If you want to hit your own model while iterating, pass `--adapter path/to/adapter.py:function` (or `module:function`). The adapter is Python code: the binary runs it through `python3` (the same `importlib` loading v0.1.0 used, so `python3` must be on `PATH` for this option), imports it once and calls it once per case with the serialised case dict; return a response dict (`text` / `tool_calls` / `json`) or a plain string. Any exception becomes an `adapter` failure for that case; **prompt-snap itself never makes network calls.**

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
    prompt-snap compare \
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
src/
  cli.rs         # test / compare / init / version (argparse-compatible CLI)
  suite.rs       # suite loading + validation (JSON; TOML via src/toml.rs)
  cassette.rs    # cassette JSONL loading, labels
  assertions.rs  # must_call_tools, forbid_tools, json_schema_keys, regex_match, forbid_regex, max_chars
  evaluate.rs    # suite evaluation, adapter mode, base-vs-head comparison
  report.rs      # text / markdown / json renderers
  init_cmd.rs    # starter suite + cassettes
  adapter.rs     # optional pluggable live adapter (Python bridge via python3)
  models.rs      # Suite, Case, Expectation, Failure, EvalResult, CompareResult
  toml.rs        # TOML subset parser for .toml suites
  json.rs        # Python-compatible JSON parser/serializer
  pytext.rs, pyfmt.rs, helptext.rs
tests/           # 90 Rust tests (72 unit + 16 CLI + 2 example dogfood)
examples/        # support-agent suite, v1/v2 cassettes, generated reports
```

## Benchmark (Python v0.1.0 vs Rust v0.2.0)

Warm median of 3 runs after one warm-up, stdout/stderr/exit code verified byte-identical on every case. Synthetic
dataset: a 5,000-case suite (2.0 MB, tool / regex / typed-JSON-schema / length assertions) and three 5,000-line cassettes
(~2.3 MB each) where `cassette_v2` regresses ~17% of cases and `cassette_v3` fixes half of them while introducing a few
new regressions.

| Workload | Python v0.1.0 | Rust v0.2.0 | Speed-up |
|---|---:|---:|---:|
| `test` 5,000 cases vs v1 cassette (text) | 0.1663 s | 0.0803 s | **2.07×** |
| `test` 5,000 cases vs v1 cassette (markdown) | 0.1456 s | 0.0815 s | **1.79×** |
| `test` 5,000 cases vs v1 cassette (json, 887 KB out) | 0.1706 s | 0.0934 s | **1.83×** |
| `test` 5,000 cases vs v2 cassette `--min-pass-rate 50` (json) | 0.1902 s | 0.0921 s | **2.07×** |
| `test` 5,000 cases vs v3 cassette (markdown) | 0.1542 s | 0.0834 s | **1.85×** |
| `test` 5,000 cases `--out report.md` (markdown) | 0.1622 s | 0.0808 s | **2.01×** |
| `compare` v1 → v2 (text) | 0.2088 s | 0.1170 s | **1.78×** |
| `compare` v1 → v2 (markdown) | 0.2159 s | 0.1218 s | **1.77×** |
| `compare` v1 → v2 (json, 3.0 MB out) | 0.2943 s | 0.1391 s | **2.12×** |
| `compare` v2 → v3 `--out pr.md` (markdown) | 0.2174 s | 0.1239 s | **1.75×** |
| `version` (process startup) | 0.0382 s | 0.0007 s | **55.58×** |

## Parity with v0.1.0

- A Python-vs-Rust parity harness (`parity_results_prompt_snap.json`, kept with the migration notes) ran **267 cases**
  comparing stdout, stderr, exit code and every generated file: **267/267 identical, 0 mismatches**. Cases cover the
  full argparse surface (help texts, `--version`, invalid choices, required `suite`, required `--cassette`/`--adapter`
  group and `--base`/`--head`, expected-one-argument, invalid float values, short options `-c/-f/-o/-b/-H` attached and
  `=`-joined, unknown arguments, `--`), `test`/`compare`/`init` across text/markdown/md/json, `--out`/`--out -`/`--out=`,
  `--label`/`--base-label`/`--head-label`, missing/extra/duplicate cassette records, string responses, every assertion
  type and failure message, 39 invalid-suite cases, 23 cassette-parse cases, TOML suites (arrays of tables, dotted keys,
  inline tables, multiline strings, comments), every adapter path (Python adapter, broken adapter, unsupported return
  type, missing file/function, import error, module spec) and 25 seeded fuzz suites × test/compare.
- In-crate CPython-compatible components: JSON parser/serializer with `JSONDecodeError` positions, `repr(float)` and
  unbounded ints (`src/json.rs`), `str.strip`/`splitlines`/`repr`/`str()` and `Path.stem`/`Path.read_text()` universal
  newlines (`src/pytext.rs`), Neumaier `sum`, `round(x, 1)` and `float()` parsing (`src/pyfmt.rs`), a TOML subset parser
  (`src/toml.rs`) and verbatim argparse help/usage texts (`src/helptext.rs`).
- Deliberate differences: long options must be spelled out in full (argparse's unambiguous-prefix abbreviation is
  reported as `unrecognized arguments`); patterns are compiled by the Rust `regex` crate (no lookaround/backreferences),
  so invalid-regex error text differs from Python `re.error` (same message prefix and exit code 2) and `$` does not match
  before a trailing newline as in Python; invalid TOML error wording differs from `tomllib` (exit code 2 either way); an
  unwritable `--out` path prints `IsADirectoryError: [Errno 21] ...` instead of a Python traceback (exit code 1 either
  way); TOML date/time literals are not supported.
- `--adapter` runs the user's Python adapter through `python3` (one subprocess per `test` run, module imported once,
  exceptions captured per case exactly as v0.1.0 did). All other features are in-binary.

## CI

A ready-to-use GitHub Actions workflow lives at [`ci/ci.yml`](ci/ci.yml) (Rust: `cargo fmt --check`, `clippy -D warnings`,
`cargo test`, release build, CLI exit-code smoke tests, example dogfood diff, static x86_64-musl build + artifact).
GitHub Apps without `workflows` permission cannot push `.github/workflows/`, so copy it from the GitHub web UI:

```bash
mkdir -p .github/workflows && cp ci/ci.yml .github/workflows/ci.yml
```

## Development

```bash
cargo fmt --check
cargo clippy --all-targets --locked -- -D warnings
cargo test --locked        # 90 tests (72 unit + 16 CLI integration + 2 example dogfood)
cargo build --release
```

## How this project is tested

- Suite validation: defaults merging, every assertion type and type check, unknown assertion names, duplicate ids, bad
  types, invalid regexes, `.toml` suites.
- Cassettes: JSONL comments/blank lines, string responses, duplicate ids (last wins), version/prompt_version labels
  (most-common, first on ties, filename stem fallback), every malformed-record error.
- Assertions: tool-call variants (string, `name`, `tool`, OpenAI `function.name`), dotted JSON keys, typed schema checks
  (integer vs number vs boolean), regex searches and forbidden patterns, `max_chars` boundaries, 120-char failure
  truncation.
- Evaluation & compare: missing records fail loudly, extra records listed, pass-rate rounding, regression / fix /
  unchanged-pass / unchanged-fail classification, `pass_rate_delta`.
- Rendering: text, Markdown and JSON renderers for `test` and `compare` (exact strings, escaping, fallbacks).
- CLI (real binary): exit codes (`0`/`1`/`2`), `--out` files, `--label`, `--min-pass-rate`, adapter mode (valid, raising,
  unsupported type, missing file/function, bad spec), TOML suites, `init` flow, argparse error texts.
- Dogfood: the committed `examples/compare-report.{txt,md,json}`, `examples/test-v1.txt` and `examples/test-v2.md` must
  match fresh runs byte-for-byte.

## Roadmap

- [ ] Recorder helper: capture live responses into a cassette file (`prompt-snap record --adapter …`)
- [ ] `--only-tag` / `--skip-tag` filtering and per-tag pass rates
- [ ] Token/latency budgets per case (`max_tokens`, `max_latency_ms`)
- [ ] JSON Schema (subset) assertion for richer structured outputs
- [ ] GitHub Action that posts/updates the Markdown report as a PR comment

## License

MIT © 2026 Taeyoon Kim — see [LICENSE](LICENSE).
