//! Verbatim argparse help and usage texts (generated from the v0.1.0 baseline at COLUMNS=80).

pub const TOP_HELP: &str = r##"usage: prompt-snap [-h] [--version] {test,compare,init,version} ...

Regression tests for prompts and tool-using agents from recorded cassettes.
Zero dependencies.

positional arguments:
  {test,compare,init,version}
    test                Replay a suite against one cassette (or adapter) and
                        assert expectations
    compare             Compare two cassette versions of the same suite (base
                        vs head)
    init                Create a starter suite.json + cassettes in a directory
    version             Print the version

options:
  -h, --help            show this help message and exit
  --version             show program's version number and exit
"##;

pub const TOP_USAGE: &str = r##"usage: prompt-snap [-h] [--version] {test,compare,init,version} ...
"##;

pub const TEST_HELP: &str = r##"usage: prompt-snap test [-h] (--cassette CASSETTE | --adapter ADAPTER)
                        [--label LABEL] [--format {text,markdown,md,json}]
                        [--out OUT] [--min-pass-rate PCT]
                        suite

positional arguments:
  suite                 Suite JSON (or TOML on Python 3.11+)

options:
  -h, --help            show this help message and exit
  --cassette CASSETTE, -c CASSETTE
                        Recorded responses (JSON Lines)
  --adapter ADAPTER     Live adapter: path/to/file.py:function or
                        module:function
  --label LABEL         Override the cassette label shown in reports
  --format {text,markdown,md,json}, -f {text,markdown,md,json}
  --out OUT, -o OUT     Write the report to a file
  --min-pass-rate PCT   Minimum pass rate (0-100) required for exit 0
                        (default: 100).
"##;

pub const TEST_USAGE: &str = r##"usage: prompt-snap test [-h] (--cassette CASSETTE | --adapter ADAPTER)
                        [--label LABEL] [--format {text,markdown,md,json}]
                        [--out OUT] [--min-pass-rate PCT]
                        suite
"##;

pub const COMPARE_HELP: &str = r##"usage: prompt-snap compare [-h] --base BASE --head HEAD
                           [--base-label BASE_LABEL] [--head-label HEAD_LABEL]
                           [--format {text,markdown,md,json}] [--out OUT]
                           suite

positional arguments:
  suite                 Suite JSON (or TOML on Python 3.11+)

options:
  -h, --help            show this help message and exit
  --base BASE, -b BASE  Base cassette (JSON Lines); e.g. v1.jsonl
  --head HEAD, -H HEAD  Head cassette (JSON Lines); e.g. v2.jsonl
  --base-label BASE_LABEL
                        Override base label
  --head-label HEAD_LABEL
                        Override head label
  --format {text,markdown,md,json}, -f {text,markdown,md,json}
  --out OUT, -o OUT     Write the report to a file (markdown is PR-comment
                        ready)
"##;

pub const COMPARE_USAGE: &str = r##"usage: prompt-snap compare [-h] --base BASE --head HEAD
                           [--base-label BASE_LABEL] [--head-label HEAD_LABEL]
                           [--format {text,markdown,md,json}] [--out OUT]
                           suite
"##;

pub const INIT_HELP: &str = r##"usage: prompt-snap init [-h] [--force] [target]

positional arguments:
  target      Directory to create (default: ./prompt-snap)

options:
  -h, --help  show this help message and exit
  --force     Overwrite starter files in a non-empty directory
"##;

pub const INIT_USAGE: &str = r##"usage: prompt-snap init [-h] [--force] [target]
"##;

pub const VERSION_HELP: &str = r##"usage: prompt-snap version [-h]

options:
  -h, --help  show this help message and exit
"##;

pub const VERSION_USAGE: &str = r##"usage: prompt-snap version [-h]
"##;
