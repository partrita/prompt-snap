//! Command-line interface: `prompt-snap test|compare|init|version`.
//!
//! Argparse-compatible behaviour: same options, verbatim help texts, error messages and
//! exit codes as v0.1.0.
//! Deliberate difference: long options must be spelled out in full (argparse's
//! unambiguous-prefix abbreviation is not supported).

use std::fs;
use std::io::Write;

use crate::adapter::load_adapter;
use crate::cassette::{load_cassette, CassetteError};
use crate::evaluate::{compare_results, evaluate_suite, evaluate_with_adapter};
use crate::helptext::{
    COMPARE_HELP, COMPARE_USAGE, INIT_HELP, INIT_USAGE, TEST_HELP, TEST_USAGE, TOP_HELP, TOP_USAGE,
    VERSION_HELP, VERSION_USAGE,
};
use crate::init_cmd::{init_project, InitError};
use crate::pyfmt::parse_py_float;
use crate::pytext::{join_display, normalise_path, py_repr_str};
use crate::report::{render_compare, render_test};
use crate::suite::{load_suite, SuiteError};
use crate::{TOOL_NAME, VERSION};

pub const EXIT_OK: i32 = 0;
pub const EXIT_FAIL: i32 = 1;
pub const EXIT_USAGE: i32 = 2;

const FORMAT_CHOICES: &[&str] = &["text", "markdown", "md", "json"];

fn write_stdout(text: &str) {
    let mut stdout = std::io::stdout();
    let _ = stdout.write_all(text.as_bytes());
    let _ = stdout.flush();
}

fn write_stderr(text: &str) {
    let mut stderr = std::io::stderr();
    let _ = stderr.write_all(text.as_bytes());
    let _ = stderr.flush();
}

fn top_error(msg: &str) -> i32 {
    write_stderr(&format!("{TOP_USAGE}{TOOL_NAME}: error: {msg}\n"));
    EXIT_USAGE
}

fn sub_error(usage: &str, prog: &str, msg: &str) -> i32 {
    write_stderr(&format!("{usage}{prog}: error: {msg}\n"));
    EXIT_USAGE
}

fn run_error(msg: &str) -> i32 {
    write_stderr(&format!("{TOOL_NAME}: {msg}\n"));
    EXIT_USAGE
}

fn is_negative_number(tok: &str) -> bool {
    let Some(body) = tok.strip_prefix('-') else {
        return false;
    };
    if !body.is_empty() && body.bytes().all(|b| b.is_ascii_digit()) {
        return true;
    }
    if let Some((int_part, frac)) = body.split_once('.') {
        return int_part.bytes().all(|b| b.is_ascii_digit())
            && !frac.is_empty()
            && frac.bytes().all(|b| b.is_ascii_digit());
    }
    false
}

fn is_option_like(tok: &str) -> bool {
    tok.starts_with('-') && tok != "-" && !is_negative_number(tok) && !tok.contains(' ')
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum OptKind {
    Flag,
    Value,
    Float,
    Choice(&'static [&'static str]),
}

struct OptSpec {
    name: &'static str,
    display: &'static str,
    kind: OptKind,
    id: usize,
    group: Option<usize>,
}

const TEST_OPTS: &[OptSpec] = &[
    OptSpec {
        name: "--cassette",
        display: "--cassette/-c",
        kind: OptKind::Value,
        id: 0,
        group: Some(0),
    },
    OptSpec {
        name: "-c",
        display: "--cassette/-c",
        kind: OptKind::Value,
        id: 0,
        group: Some(0),
    },
    OptSpec {
        name: "--adapter",
        display: "--adapter",
        kind: OptKind::Value,
        id: 1,
        group: Some(0),
    },
    OptSpec {
        name: "--label",
        display: "--label",
        kind: OptKind::Value,
        id: 2,
        group: None,
    },
    OptSpec {
        name: "--format",
        display: "--format/-f",
        kind: OptKind::Choice(FORMAT_CHOICES),
        id: 3,
        group: None,
    },
    OptSpec {
        name: "-f",
        display: "--format/-f",
        kind: OptKind::Choice(FORMAT_CHOICES),
        id: 3,
        group: None,
    },
    OptSpec {
        name: "--out",
        display: "--out/-o",
        kind: OptKind::Value,
        id: 4,
        group: None,
    },
    OptSpec {
        name: "-o",
        display: "--out/-o",
        kind: OptKind::Value,
        id: 4,
        group: None,
    },
    OptSpec {
        name: "--min-pass-rate",
        display: "--min-pass-rate",
        kind: OptKind::Float,
        id: 5,
        group: None,
    },
];

const COMPARE_OPTS: &[OptSpec] = &[
    OptSpec {
        name: "--base",
        display: "--base/-b",
        kind: OptKind::Value,
        id: 0,
        group: None,
    },
    OptSpec {
        name: "-b",
        display: "--base/-b",
        kind: OptKind::Value,
        id: 0,
        group: None,
    },
    OptSpec {
        name: "--head",
        display: "--head/-H",
        kind: OptKind::Value,
        id: 1,
        group: None,
    },
    OptSpec {
        name: "-H",
        display: "--head/-H",
        kind: OptKind::Value,
        id: 1,
        group: None,
    },
    OptSpec {
        name: "--base-label",
        display: "--base-label",
        kind: OptKind::Value,
        id: 2,
        group: None,
    },
    OptSpec {
        name: "--head-label",
        display: "--head-label",
        kind: OptKind::Value,
        id: 3,
        group: None,
    },
    OptSpec {
        name: "--format",
        display: "--format/-f",
        kind: OptKind::Choice(FORMAT_CHOICES),
        id: 4,
        group: None,
    },
    OptSpec {
        name: "-f",
        display: "--format/-f",
        kind: OptKind::Choice(FORMAT_CHOICES),
        id: 4,
        group: None,
    },
    OptSpec {
        name: "--out",
        display: "--out/-o",
        kind: OptKind::Value,
        id: 5,
        group: None,
    },
    OptSpec {
        name: "-o",
        display: "--out/-o",
        kind: OptKind::Value,
        id: 5,
        group: None,
    },
];

const INIT_OPTS: &[OptSpec] = &[OptSpec {
    name: "--force",
    display: "--force",
    kind: OptKind::Flag,
    id: 0,
    group: None,
}];

struct SubSpec {
    prog: &'static str,
    usage: &'static str,
    help: &'static str,
    opts: &'static [OptSpec],
    has_positional: bool,
}

const TEST_SPEC: SubSpec = SubSpec {
    prog: "prompt-snap test",
    usage: TEST_USAGE,
    help: TEST_HELP,
    opts: TEST_OPTS,
    has_positional: true,
};

const COMPARE_SPEC: SubSpec = SubSpec {
    prog: "prompt-snap compare",
    usage: COMPARE_USAGE,
    help: COMPARE_HELP,
    opts: COMPARE_OPTS,
    has_positional: true,
};

const INIT_SPEC: SubSpec = SubSpec {
    prog: "prompt-snap init",
    usage: INIT_USAGE,
    help: INIT_HELP,
    opts: INIT_OPTS,
    has_positional: true,
};

const VERSION_SPEC: SubSpec = SubSpec {
    prog: "prompt-snap version",
    usage: VERSION_USAGE,
    help: VERSION_HELP,
    opts: &[],
    has_positional: false,
};

fn find_option<'a>(spec: &'a SubSpec, name: &str) -> Option<&'a OptSpec> {
    spec.opts.iter().find(|o| o.name == name)
}

enum SubOutcome<T> {
    Parsed { state: T, extras: Vec<String> },
    Help(&'static str),
    Error(String),
}

fn parse_sub<T>(
    spec: &SubSpec,
    args: &[String],
    mut state: T,
    mut apply: impl FnMut(&mut T, usize, Option<String>) -> Result<(), String>,
    mut positional: impl FnMut(&mut T, String) -> bool,
    required_check: impl Fn(&T) -> Result<(), String>,
) -> SubOutcome<T> {
    let mut extras: Vec<String> = Vec::new();
    let mut after_dd = false;
    let mut first_in_group: [Option<&OptSpec>; 4] = [None; 4];
    let mut i = 0usize;
    while i < args.len() {
        let tok = args[i].as_str();
        if after_dd {
            if !positional(&mut state, tok.to_string()) {
                extras.push(tok.to_string());
            }
            i += 1;
            continue;
        }
        if tok == "--" {
            if !spec.has_positional {
                extras.extend(args[i..].iter().cloned());
                break;
            }
            after_dd = true;
            i += 1;
            continue;
        }
        if tok == "-h" || tok == "--help" {
            return SubOutcome::Help(spec.help);
        }
        if let Some(rest) = tok.strip_prefix("--help=") {
            return SubOutcome::Error(format!(
                "argument -h/--help: ignored explicit argument {}",
                py_repr_str(rest)
            ));
        }
        if !tok.starts_with("--") && tok.starts_with("-h") && tok.len() > 2 {
            return SubOutcome::Help(spec.help);
        }

        let mut matched: Option<(&OptSpec, Option<String>)> = None;
        if tok.starts_with("--") {
            let (name, explicit) = match tok.split_once('=') {
                Some((left, right)) => (left, Some(right.to_string())),
                None => (tok, None),
            };
            if let Some(opt) = find_option(spec, name) {
                matched = Some((opt, explicit));
            }
        } else if tok.starts_with('-') && tok.len() > 2 && tok.is_char_boundary(2) {
            let name = &tok[..2];
            if let Some(opt) = find_option(spec, name) {
                let rest = &tok[2..];
                let explicit = rest.strip_prefix('=').unwrap_or(rest);
                matched = Some((opt, Some(explicit.to_string())));
            }
        } else if let Some(opt) = find_option(spec, tok) {
            matched = Some((opt, None));
        }

        if let Some((opt, explicit)) = matched {
            if opt.kind == OptKind::Flag {
                if let Some(v) = explicit {
                    return SubOutcome::Error(format!(
                        "argument {}: ignored explicit argument {}",
                        opt.display,
                        py_repr_str(&v)
                    ));
                }
            }
            if let Some(g) = opt.group {
                if let Some(prev) = first_in_group[g] {
                    if prev.id != opt.id {
                        return SubOutcome::Error(format!(
                            "argument {}: not allowed with argument {}",
                            opt.display, prev.display
                        ));
                    }
                } else {
                    first_in_group[g] = Some(opt);
                }
            }
            let (value, next_i) = if opt.kind == OptKind::Flag {
                (None, i + 1)
            } else {
                match explicit {
                    Some(v) => (Some(v), i + 1),
                    None => match args.get(i + 1) {
                        Some(next) if !is_option_like(next) => (Some(next.clone()), i + 2),
                        _ => {
                            return SubOutcome::Error(format!(
                                "argument {}: expected one argument",
                                opt.display
                            ));
                        }
                    },
                }
            };
            match opt.kind {
                OptKind::Choice(choices) => {
                    if let Some(v) = &value {
                        if !choices.contains(&v.as_str()) {
                            return SubOutcome::Error(format!(
                                "argument {}: invalid choice: {} (choose from {})",
                                opt.display,
                                py_repr_str(v),
                                choices.join(", ")
                            ));
                        }
                    }
                }
                OptKind::Float => {
                    if let Some(v) = &value {
                        if parse_py_float(v).is_none() {
                            return SubOutcome::Error(format!(
                                "argument {}: invalid float value: {}",
                                opt.display,
                                py_repr_str(v)
                            ));
                        }
                    }
                }
                _ => {}
            }
            if let Err(msg) = apply(&mut state, opt.id, value) {
                return SubOutcome::Error(msg);
            }
            i = next_i;
            continue;
        }
        if is_option_like(tok) {
            extras.push(tok.to_string());
            i += 1;
            continue;
        }
        if !positional(&mut state, tok.to_string()) {
            extras.push(tok.to_string());
        }
        i += 1;
    }
    if let Err(msg) = required_check(&state) {
        return SubOutcome::Error(msg);
    }
    SubOutcome::Parsed { state, extras }
}

struct TestArgs {
    suite: Option<String>,
    cassette: Option<String>,
    adapter: Option<String>,
    label: Option<String>,
    format: String,
    out: Option<String>,
    min_pass_rate: f64,
}

struct CompareArgs {
    suite: Option<String>,
    base: Option<String>,
    head: Option<String>,
    base_label: Option<String>,
    head_label: Option<String>,
    format: String,
    out: Option<String>,
}

struct InitArgs {
    target: String,
    force: bool,
}

// --------------------------------------------------------------------------- output helpers

fn normalized_output(text: &str) -> String {
    if text.ends_with('\n') {
        text.to_string()
    } else {
        format!("{}\n", text)
    }
}

fn write_output(text: &str, out: Option<&str>) -> Result<Option<String>, std::io::Error> {
    let body = normalized_output(text);
    match out {
        None | Some("-") => {
            write_stdout(&body);
            Ok(None)
        }
        Some(out) => {
            let target = normalise_path(out);
            let parent = match target.rfind('/') {
                Some(0) => "/".to_string(),
                Some(idx) => target[..idx].to_string(),
                None => String::new(),
            };
            if !parent.is_empty() && parent != "." && parent != "/" {
                fs::create_dir_all(&parent)?;
            }
            fs::write(&target, body.as_bytes())?;
            Ok(Some(target))
        }
    }
}

fn strerror_text(errno: i32) -> Option<&'static str> {
    Some(match errno {
        1 => "Operation not permitted",
        2 => "No such file or directory",
        5 => "Input/output error",
        13 => "Permission denied",
        17 => "File exists",
        20 => "Not a directory",
        21 => "Is a directory",
        22 => "Invalid argument",
        28 => "No space left on device",
        30 => "Read-only file system",
        36 => "File name too long",
        40 => "Too many levels of symbolic links",
        _ => return None,
    })
}

fn exception_name(errno: i32) -> &'static str {
    match errno {
        2 => "FileNotFoundError",
        13 => "PermissionError",
        17 => "FileExistsError",
        20 => "NotADirectoryError",
        21 => "IsADirectoryError",
        _ => "OSError",
    }
}

/// Print an uncaught `OSError` like Python's traceback tail and return exit code 1.
fn uncaught_os_error(exc: &std::io::Error, target: &str) -> i32 {
    match exc.raw_os_error() {
        Some(code) => {
            let text = strerror_text(code)
                .map(|s| s.to_string())
                .unwrap_or_else(|| exc.to_string());
            write_stderr(&format!(
                "{}: [Errno {}] {}: {}\n",
                exception_name(code),
                code,
                text,
                py_repr_str(target)
            ));
        }
        None => write_stderr(&format!("OSError: {}\n", exc)),
    }
    EXIT_FAIL
}

// --------------------------------------------------------------------------- commands

fn cmd_test(args: &TestArgs) -> i32 {
    let suite_path = args.suite.as_deref().unwrap_or_default();
    let suite = match load_suite(suite_path) {
        Ok(s) => s,
        Err(SuiteError(msg)) => return run_error(&msg),
    };
    let result = if let Some(cassette_path) = args.cassette.as_deref().filter(|s| !s.is_empty()) {
        let cassette = match load_cassette(cassette_path, args.label.as_deref()) {
            Ok(c) => c,
            Err(CassetteError(msg)) => return run_error(&msg),
        };
        evaluate_suite(&suite, &cassette.records, &cassette.label, &cassette.source)
    } else {
        let spec = args.adapter.as_deref().unwrap_or_default();
        let adapter = match load_adapter(spec) {
            Ok(a) => a,
            Err(exc) => return run_error(&exc.0),
        };
        let label = match args.label.as_deref() {
            Some(l) if !l.is_empty() => l,
            _ => "adapter",
        };
        match evaluate_with_adapter(&suite, &adapter, label) {
            Ok(r) => r,
            Err(exc) => return run_error(&exc.0),
        }
    };

    let fmt = if args.format == "md" {
        "markdown"
    } else {
        args.format.as_str()
    };
    let ok = result.pass_rate() >= args.min_pass_rate;
    let rendered = render_test(&result, fmt, args.min_pass_rate);
    if let Some(out) = args.out.as_deref().filter(|s| !s.is_empty()) {
        let written = match write_output(&rendered, Some(out)) {
            Ok(w) => w,
            Err(exc) => return uncaught_os_error(&exc, out),
        };
        write_stdout(&format!(
            "{TOOL_NAME}: wrote {} · {}/{} passed ({:.1}%) · {}\n",
            written.as_deref().unwrap_or("None"),
            result.passed(),
            result.total(),
            result.pass_rate(),
            if ok { "PASS" } else { "FAIL" }
        ));
    } else if let Err(exc) = write_output(&rendered, None) {
        return uncaught_os_error(&exc, "-");
    }
    if ok {
        EXIT_OK
    } else {
        EXIT_FAIL
    }
}

fn cmd_compare(args: &CompareArgs) -> i32 {
    let suite_path = args.suite.as_deref().unwrap_or_default();
    let suite = match load_suite(suite_path) {
        Ok(s) => s,
        Err(SuiteError(msg)) => return run_error(&msg),
    };
    let base_cassette = match load_cassette(
        args.base.as_deref().unwrap_or_default(),
        args.base_label.as_deref(),
    ) {
        Ok(c) => c,
        Err(CassetteError(msg)) => return run_error(&msg),
    };
    let head_cassette = match load_cassette(
        args.head.as_deref().unwrap_or_default(),
        args.head_label.as_deref(),
    ) {
        Ok(c) => c,
        Err(CassetteError(msg)) => return run_error(&msg),
    };
    let base = evaluate_suite(
        &suite,
        &base_cassette.records,
        &base_cassette.label,
        &base_cassette.source,
    );
    let head = evaluate_suite(
        &suite,
        &head_cassette.records,
        &head_cassette.label,
        &head_cassette.source,
    );
    let compare = compare_results(&base, &head);
    let fmt = if args.format == "md" {
        "markdown"
    } else {
        args.format.as_str()
    };
    let rendered = render_compare(&compare, fmt);
    if let Some(out) = args.out.as_deref().filter(|s| !s.is_empty()) {
        let written = match write_output(&rendered, Some(out)) {
            Ok(w) => w,
            Err(exc) => return uncaught_os_error(&exc, out),
        };
        let verdict = if compare.ok() {
            "NO REGRESSION".to_string()
        } else {
            format!("REGRESSION ({} case(s) broke)", compare.regressions.len())
        };
        write_stdout(&format!(
            "{TOOL_NAME}: wrote {} · {:.1}% → {:.1}% · {}\n",
            written.as_deref().unwrap_or("None"),
            compare.base.pass_rate(),
            compare.head.pass_rate(),
            verdict
        ));
    } else if let Err(exc) = write_output(&rendered, None) {
        return uncaught_os_error(&exc, "-");
    }
    if compare.ok() {
        EXIT_OK
    } else {
        EXIT_FAIL
    }
}

fn cmd_init(args: &InitArgs) -> i32 {
    let created = match init_project(&args.target, args.force) {
        Ok(c) => c,
        Err(InitError(msg)) => return run_error(&msg),
    };
    write_stdout(&format!("{TOOL_NAME}: created {}\n", created.join(", ")));
    write_stdout("Next:\n");
    let target = normalise_path(&args.target);
    write_stdout(&format!(
        "  prompt-snap test {} --cassette {}\n",
        join_display(&target, "suite.json"),
        join_display(&target, "cassette_v1.jsonl")
    ));
    write_stdout(&format!(
        "  prompt-snap compare {} --base {} --head {} --format markdown\n",
        join_display(&target, "suite.json"),
        join_display(&target, "cassette_v1.jsonl"),
        join_display(&target, "cassette_v2.jsonl")
    ));
    EXIT_OK
}

fn finish<T>(outcome: SubOutcome<T>, spec: &SubSpec, top_extras: Vec<String>) -> Result<T, i32> {
    match outcome {
        SubOutcome::Help(text) => {
            write_stdout(text);
            Err(EXIT_OK)
        }
        SubOutcome::Error(msg) => Err(sub_error(spec.usage, spec.prog, &msg)),
        SubOutcome::Parsed { state, extras } => {
            let mut all_extras = top_extras;
            all_extras.extend(extras);
            if !all_extras.is_empty() {
                return Err(top_error(&format!(
                    "unrecognized arguments: {}",
                    all_extras.join(" ")
                )));
            }
            Ok(state)
        }
    }
}

pub fn run(args: &[String]) -> i32 {
    let mut top_extras: Vec<String> = Vec::new();
    let mut command: Option<String> = None;
    let mut sub_args: Vec<String> = Vec::new();
    let mut i = 0usize;
    while i < args.len() {
        let tok = args[i].as_str();
        if tok == "--" {
            if i + 1 < args.len() {
                command = Some(args[i + 1].clone());
                sub_args = args[i + 2..].to_vec();
            } else {
                top_extras.push("--".to_string());
            }
            break;
        }
        if tok == "-h" || tok == "--help" {
            write_stdout(TOP_HELP);
            return EXIT_OK;
        }
        if let Some(rest) = tok.strip_prefix("--help=") {
            return top_error(&format!(
                "argument -h/--help: ignored explicit argument {}",
                py_repr_str(rest)
            ));
        }
        if !tok.starts_with("--") && tok.starts_with("-h") && tok.len() > 2 {
            write_stdout(TOP_HELP);
            return EXIT_OK;
        }
        if tok == "--version" {
            write_stdout(&format!("{TOOL_NAME} {VERSION}\n"));
            return EXIT_OK;
        }
        if let Some(rest) = tok.strip_prefix("--version=") {
            return top_error(&format!(
                "argument --version: ignored explicit argument {}",
                py_repr_str(rest)
            ));
        }
        if is_option_like(tok) {
            top_extras.push(tok.to_string());
            i += 1;
            continue;
        }
        command = Some(tok.to_string());
        sub_args = args[i + 1..].to_vec();
        break;
    }

    let Some(command) = command else {
        if !top_extras.is_empty() {
            return top_error(&format!("unrecognized arguments: {}", top_extras.join(" ")));
        }
        write_stdout(TOP_HELP);
        return EXIT_OK;
    };
    const COMMANDS: &[&str] = &["test", "compare", "init", "version"];
    if !COMMANDS.contains(&command.as_str()) {
        return top_error(&format!(
            "argument command: invalid choice: {} (choose from test, compare, init, version)",
            py_repr_str(&command)
        ));
    }

    match command.as_str() {
        "test" => {
            let initial = TestArgs {
                suite: None,
                cassette: None,
                adapter: None,
                label: None,
                format: "text".to_string(),
                out: None,
                min_pass_rate: 100.0,
            };
            let mut positionals = 0usize;
            let outcome = parse_sub::<TestArgs>(
                &TEST_SPEC,
                &sub_args,
                initial,
                |state, id, value| {
                    let v = value.unwrap_or_default();
                    match id {
                        0 => state.cassette = Some(v),
                        1 => state.adapter = Some(v),
                        2 => state.label = Some(v),
                        3 => state.format = v,
                        4 => state.out = Some(v),
                        5 => {
                            state.min_pass_rate = parse_py_float(&v).unwrap_or(100.0);
                        }
                        _ => {}
                    }
                    Ok(())
                },
                |state, tok| {
                    if positionals == 0 {
                        state.suite = Some(tok);
                        positionals += 1;
                        true
                    } else {
                        false
                    }
                },
                |state| {
                    if state.suite.is_none() {
                        return Err("the following arguments are required: suite".to_string());
                    }
                    let has_cassette = state.cassette.is_some();
                    let has_adapter = state.adapter.is_some();
                    if !has_cassette && !has_adapter {
                        return Err(
                            "one of the arguments --cassette/-c --adapter is required".to_string()
                        );
                    }
                    Ok(())
                },
            );
            match finish(outcome, &TEST_SPEC, top_extras) {
                Ok(state) => cmd_test(&state),
                Err(code) => code,
            }
        }
        "compare" => {
            let initial = CompareArgs {
                suite: None,
                base: None,
                head: None,
                base_label: None,
                head_label: None,
                format: "text".to_string(),
                out: None,
            };
            let mut positionals = 0usize;
            let outcome = parse_sub::<CompareArgs>(
                &COMPARE_SPEC,
                &sub_args,
                initial,
                |state, id, value| {
                    let v = value.unwrap_or_default();
                    match id {
                        0 => state.base = Some(v),
                        1 => state.head = Some(v),
                        2 => state.base_label = Some(v),
                        3 => state.head_label = Some(v),
                        4 => state.format = v,
                        5 => state.out = Some(v),
                        _ => {}
                    }
                    Ok(())
                },
                |state, tok| {
                    if positionals == 0 {
                        state.suite = Some(tok);
                        positionals += 1;
                        true
                    } else {
                        false
                    }
                },
                |state| {
                    let mut missing: Vec<&str> = Vec::new();
                    if state.suite.is_none() {
                        missing.push("suite");
                    }
                    if state.base.is_none() {
                        missing.push("--base/-b");
                    }
                    if state.head.is_none() {
                        missing.push("--head/-H");
                    }
                    if !missing.is_empty() {
                        return Err(format!(
                            "the following arguments are required: {}",
                            missing.join(", ")
                        ));
                    }
                    Ok(())
                },
            );
            match finish(outcome, &COMPARE_SPEC, top_extras) {
                Ok(state) => cmd_compare(&state),
                Err(code) => code,
            }
        }
        "init" => {
            let initial = InitArgs {
                target: "prompt-snap".to_string(),
                force: false,
            };
            let mut positionals = 0usize;
            let outcome = parse_sub::<InitArgs>(
                &INIT_SPEC,
                &sub_args,
                initial,
                |state, id, _| {
                    if id == 0 {
                        state.force = true;
                    }
                    Ok(())
                },
                |state, tok| {
                    if positionals == 0 {
                        state.target = tok;
                        positionals += 1;
                        true
                    } else {
                        false
                    }
                },
                |_| Ok(()),
            );
            match finish(outcome, &INIT_SPEC, top_extras) {
                Ok(state) => cmd_init(&state),
                Err(code) => code,
            }
        }
        _ => {
            let outcome = parse_sub::<()>(
                &VERSION_SPEC,
                &sub_args,
                (),
                |_, _, _| Ok(()),
                |_, _| false,
                |_| Ok(()),
            );
            match finish(outcome, &VERSION_SPEC, top_extras) {
                Ok(()) => {
                    write_stdout(&format!("{TOOL_NAME} {VERSION}\n"));
                    EXIT_OK
                }
                Err(code) => code,
            }
        }
    }
}
