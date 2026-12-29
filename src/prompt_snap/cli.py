"""Command line interface for prompt-snap."""

from __future__ import annotations

import argparse
import sys
from pathlib import Path
from typing import Sequence

from . import __version__
from .adapter import AdapterError, load_adapter
from .cassette import CassetteError, load_cassette
from .evaluate import compare_results, evaluate_suite, evaluate_with_adapter
from .init_cmd import InitError, init_project
from .report import render_compare, render_test
from .suite import SuiteError, load_suite


def build_parser() -> argparse.ArgumentParser:
    parser = argparse.ArgumentParser(
        prog="prompt-snap",
        description="Regression tests for prompts and tool-using agents from recorded cassettes. Zero dependencies.",
    )
    parser.add_argument("--version", action="version", version=f"prompt-snap {__version__}")
    sub = parser.add_subparsers(dest="command")

    test = sub.add_parser("test", help="Replay a suite against one cassette (or adapter) and assert expectations")
    test.add_argument("suite", help="Suite JSON (or TOML on Python 3.11+)")
    source = test.add_mutually_exclusive_group(required=True)
    source.add_argument("--cassette", "-c", help="Recorded responses (JSON Lines)")
    source.add_argument("--adapter", help="Live adapter: path/to/file.py:function or module:function")
    test.add_argument("--label", help="Override the cassette label shown in reports")
    test.add_argument("--format", "-f", choices=["text", "markdown", "md", "json"], default="text")
    test.add_argument("--out", "-o", help="Write the report to a file")
    test.add_argument("--min-pass-rate", type=float, default=100.0, metavar="PCT",
                      help="Minimum pass rate (0-100) required for exit 0 (default: 100).")

    compare = sub.add_parser("compare", help="Compare two cassette versions of the same suite (base vs head)")
    compare.add_argument("suite", help="Suite JSON (or TOML on Python 3.11+)")
    compare.add_argument("--base", "-b", required=True, help="Base cassette (JSON Lines); e.g. v1.jsonl")
    compare.add_argument("--head", "-H", required=True, help="Head cassette (JSON Lines); e.g. v2.jsonl")
    compare.add_argument("--base-label", help="Override base label")
    compare.add_argument("--head-label", help="Override head label")
    compare.add_argument("--format", "-f", choices=["text", "markdown", "md", "json"], default="text")
    compare.add_argument("--out", "-o", help="Write the report to a file (markdown is PR-comment ready)")

    init = sub.add_parser("init", help="Create a starter suite.json + cassettes in a directory")
    init.add_argument("target", nargs="?", default="prompt-snap", help="Directory to create (default: ./prompt-snap)")
    init.add_argument("--force", action="store_true", help="Overwrite starter files in a non-empty directory")

    sub.add_parser("version", help="Print the version")
    return parser


def _write_output(text: str, out: str | None) -> str | None:
    if out is None or out == "-":
        sys.stdout.write(text if text.endswith("\n") else text + "\n")
        return None
    target = Path(out)
    target.parent.mkdir(parents=True, exist_ok=True)
    target.write_text(text if text.endswith("\n") else text + "\n", encoding="utf-8")
    return str(target)


def cmd_test(args: argparse.Namespace) -> int:
    try:
        suite = load_suite(args.suite)
        if args.cassette:
            cassette = load_cassette(args.cassette, label=args.label)
            result = evaluate_suite(suite, cassette.records, label=cassette.label, source=str(cassette.source))
        else:
            adapter = load_adapter(args.adapter)
            result = evaluate_with_adapter(suite, adapter, label=args.label or "adapter")
    except (SuiteError, CassetteError, AdapterError) as exc:
        print(f"prompt-snap: {exc}", file=sys.stderr)
        return 2

    fmt = "markdown" if args.format == "md" else args.format
    ok = result.pass_rate >= args.min_pass_rate
    rendered = render_test(result, fmt, min_pass_rate=args.min_pass_rate)
    if args.out:
        written = _write_output(rendered, args.out)
        print(
            f"prompt-snap: wrote {written} · {result.passed}/{result.total} passed "
            f"({result.pass_rate:.1f}%) · {'PASS' if ok else 'FAIL'}"
        )
    else:
        _write_output(rendered, None)
    return 0 if ok else 1


def cmd_compare(args: argparse.Namespace) -> int:
    try:
        suite = load_suite(args.suite)
        base_cassette = load_cassette(args.base, label=args.base_label)
        head_cassette = load_cassette(args.head, label=args.head_label)
    except (SuiteError, CassetteError) as exc:
        print(f"prompt-snap: {exc}", file=sys.stderr)
        return 2
    base = evaluate_suite(suite, base_cassette.records, label=base_cassette.label, source=str(base_cassette.source))
    head = evaluate_suite(suite, head_cassette.records, label=head_cassette.label, source=str(head_cassette.source))
    compare = compare_results(base, head)

    fmt = "markdown" if args.format == "md" else args.format
    rendered = render_compare(compare, fmt)
    if args.out:
        written = _write_output(rendered, args.out)
        verdict = "NO REGRESSION" if compare.ok else f"REGRESSION ({len(compare.regressions)} case(s) broke)"
        print(
            f"prompt-snap: wrote {written} · {compare.base.pass_rate:.1f}% → {compare.head.pass_rate:.1f}% · {verdict}"
        )
    else:
        _write_output(rendered, None)
    return 0 if compare.ok else 1


def cmd_init(args: argparse.Namespace) -> int:
    try:
        created = init_project(args.target, force=args.force)
    except InitError as exc:
        print(f"prompt-snap: {exc}", file=sys.stderr)
        return 2
    target = Path(args.target)
    print("prompt-snap: created " + ", ".join(str(p) for p in created))
    print("Next:")
    print(f"  prompt-snap test {target / 'suite.json'} --cassette {target / 'cassette_v1.jsonl'}")
    print(
        f"  prompt-snap compare {target / 'suite.json'} "
        f"--base {target / 'cassette_v1.jsonl'} --head {target / 'cassette_v2.jsonl'} --format markdown"
    )
    return 0


def main(argv: Sequence[str] | None = None) -> int:
    parser = build_parser()
    args = parser.parse_args(argv)
    if args.command == "test":
        return cmd_test(args)
    if args.command == "compare":
        return cmd_compare(args)
    if args.command == "init":
        return cmd_init(args)
    if args.command == "version":
        print(f"prompt-snap {__version__}")
        return 0
    parser.print_help()
    return 0


if __name__ == "__main__":  # pragma: no cover
    sys.exit(main())
