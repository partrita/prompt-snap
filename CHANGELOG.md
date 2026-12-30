# Changelog

All notable changes to this project are documented here. The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/) and this project adheres to [Semantic Versioning](https://semver.org/).

## [0.2.0] - 2026-12-30

### Changed

- **Rewritten in pure Rust** — the CLI is now a single statically linked binary (x86_64 Linux musl, 2,129,408 B / 2.03 MB,
  stripped, static-pie). The only crate dependency is the pure-Rust `regex` engine (6 packages in `Cargo.lock`); JSON, the
  TOML suite parser and Python-compatible formatting are in-crate. The v0.1.0 Python implementation remains in git history
  at tag `v0.1.0`.
- CLI parity preserved 1:1: `test`, `compare`, `init`, `version`, `--version`, `--help`, verbatim argparse help/usage
  texts, argparse error messages (required `suite`, the required `--cassette | --adapter` group, required `--base`/`--head`,
  invalid choices, invalid float values, expected-one-argument, short options, unrecognized arguments), report text,
  Markdown and JSON structure/ordering, `--out` notes and exit codes (`0` ok · `1` pass-rate/regression · `2` bad
  suite/cassette/adapter). Verified by a **267-case Python-vs-Rust parity harness: 267/267 identical** (stdout, stderr,
  exit code and generated files; 0 mismatches) covering the CLI surface, every assertion and failure message, 39 invalid
  suites, 23 cassette-parse cases, TOML suites, every adapter path and 25 seeded fuzz suites × test/compare.
- `--adapter` keeps v0.1.0 behaviour: the user's Python adapter (`path/to/file.py:function` or `module:function`) is loaded
  through `python3` (one subprocess per run, module imported once, exceptions captured per case). All other features run
  inside the binary with no Python involved.
- In-crate CPython-compatible components: JSON parser/serializer with `JSONDecodeError` positions, `repr(float)` and
  unbounded ints (`src/json.rs`), `str.strip`/`splitlines`/`repr`/`str()` plus `PurePosixPath.stem` and
  `Path.read_text()` universal newlines (`src/pytext.rs`), Neumaier `sum`, `round(x, 1)` and `float()` parsing
  (`src/pyfmt.rs`), a TOML subset parser for `.toml` suites (`src/toml.rs`) and verbatim help texts (`src/helptext.rs`).
- Deliberate differences: long options must be spelled out in full (argparse's unambiguous-prefix abbreviation is
  reported as `unrecognized arguments`); patterns are compiled by the Rust `regex` crate, so invalid-regex error text
  differs from Python `re.error` (same message prefix, exit code 2) and `$` does not match before a trailing newline as in
  Python; invalid TOML error wording differs from `tomllib` (exit code 2 either way); an unwritable `--out` path prints
  `IsADirectoryError: [Errno 21] ...` instead of a Python traceback (exit code 1 either way); TOML date/time literals are
  not supported.
- Performance: 1.8×–2.1× faster than v0.1.0 on 5,000-case suites and cassette comparisons; ~56× faster on `version`
  startup (warm median of 3 runs, parity-checked on every case). Suite validation and evaluation now share one regex cache,
  which cut suite loading from ~320 ms to ~10 ms on a 5,000-case suite.
- Python packaging removed (`pyproject.toml`, `src/prompt_snap/`, pytest suite, `dist/`); the pytest suite (118 cases) was
  ported to Rust unit + integration tests (**90 tests**: 72 unit, 16 CLI, 2 example dogfood). Example reports regenerated
  and verified unchanged with the v0.2.0 binary. `ci/ci.yml` is now a Rust CI workflow; README updated with Rust install,
  benchmark table and parity notes.

## [0.1.0] - 2026-12-29

### Added

- `prompt-snap test SUITE (--cassette FILE | --adapter SPEC) [--label LABEL] [--format text|markdown|json] [--out FILE]
  [--min-pass-rate PCT]` — replay recorded cassette responses against a suite, report each case's failed assertions, and
  exit `1` below the pass-rate threshold (default `100`).
- `prompt-snap compare SUITE --base FILE --head FILE [--base-label L] [--head-label H] [--format text|markdown|json]
  [--out FILE]` — diff two cassette versions: pass-rate change in percentage points, regressions (pass → fail), fixes
  (fail → pass), unchanged pass/fail, PR-comment-ready Markdown and JSON; exit `1` on any regression.
- `prompt-snap init [DIR] [--force]` — starter suite plus `cassette_v1.jsonl` / `cassette_v2.jsonl` (v2 regresses one
  case); refuses non-empty directories unless `--force`.
- Suite format: JSON (`.json`) and TOML (`.toml`); `name`, `version`, `description`, suite-level `defaults` merged into
  every case, `cases` with `id`, `input`, `description`, `tags`, `expect`.
- Assertions: `must_call_tools` (string, `{"name"}`, `{"tool"}`, OpenAI `{"function": {"name"}}` tool entries),
  `forbid_tools`, `json_schema_keys` (key list with dotted paths, or `{key: type}` with `string`, `number`, `integer`,
  `boolean`, `array`, `object`, `null`, `any`), `regex_match` (`re.search` semantics), `forbid_regex`, `max_chars`.
- Cassettes: JSON Lines keyed by `case_id`, string shorthands for `{"text": ...}`, `version`/`prompt_version` labels
  (most common value, filename stem fallback), `#` comments and blank lines, duplicate `case_id` last-record-wins, unused
  records reported, missing records failing loudly.
- Optional live adapters: `--adapter path/to/adapter.py:function` or `module:function`, called once per case with the
  serialised case dict; exceptions become per-case `adapter` failures. prompt-snap itself never makes network calls.
- Reports: terminal text, GitHub-ready Markdown, and JSON for dashboards; `--out FILE` writes the report and prints a
  one-line summary.
- Exit codes: `0` ok, `1` pass rate below threshold or any regression, `2` bad suite/cassette/adapter or invalid option.
- Demo assets: `examples/support-agent/` (8-case suite, v1/v2 cassettes) and committed reports
  `compare-report.{txt,md,json}`, `test-v1.txt`, `test-v2.md`.
- 118 pytest cases and a CI workflow template in `ci/ci.yml`.

[0.1.0]: https://github.com/partrita/prompt-snap/releases/tag/v0.1.0
