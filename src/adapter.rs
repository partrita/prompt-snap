//! Optional user-supplied Python adapter for live evaluation.
//!
//! `--adapter path/to/file.py:function` (or `module:function`) keeps the v0.1.0
//! behaviour: the adapter is Python code, so this module runs it through
//! `python3` (the same `importlib` loading the Python version did) and passes
//! each serialised case dict as JSON. prompt-snap itself never makes network calls.

use std::fmt;
use std::fs;
use std::path::PathBuf;
use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering};

use crate::json::{self, JsonValue};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AdapterError(pub String);

impl fmt::Display for AdapterError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for AdapterError {}

static COUNTER: AtomicUsize = AtomicUsize::new(0);

#[derive(Debug, Clone)]
pub struct Adapter {
    pub spec: String,
}

/// What the adapter returned for one case.
#[derive(Debug, Clone)]
pub enum AdapterOutcome {
    Response(JsonValue),
    Error(String),
}

/// Validate the `target:function` spelling (the import itself happens when the
/// adapter is run, just like `load_adapter` in v0.1.0).
pub fn load_adapter(spec: &str) -> Result<Adapter, AdapterError> {
    let Some((target, func)) = spec.rsplit_once(':') else {
        return Err(AdapterError(
            "adapter must be 'path/to/file.py:function' or 'module:function'".to_string(),
        ));
    };
    if target.is_empty() || func.is_empty() {
        return Err(AdapterError(
            "adapter must be 'path/to/file.py:function' or 'module:function'".to_string(),
        ));
    }
    Ok(Adapter {
        spec: spec.to_string(),
    })
}

const DRIVER: &str = r#"
import importlib
import importlib.util
import json
import os
import sys
from pathlib import Path

sys.path.insert(0, os.getcwd())


def main():
    spec, cases_path, out_path = sys.argv[1], sys.argv[2], sys.argv[3]

    def write(obj):
        with open(out_path, "w", encoding="utf-8") as fh:
            json.dump(obj, fh, ensure_ascii=False)

    def load_error(msg):
        write({"load_error": msg})
        sys.exit(0)

    if ":" not in spec:
        load_error("adapter must be 'path/to/file.py:function' or 'module:function'")
    target, func_name = spec.rsplit(":", 1)
    if not target or not func_name:
        load_error("adapter must be 'path/to/file.py:function' or 'module:function'")
    if target.endswith(".py") or "/" in target or "\\" in target:
        path = Path(target)
        if not path.is_file():
            load_error(f"adapter file not found: {path}")
        module_name = f"prompt_snap_adapter_{path.stem}"
        module_spec = importlib.util.spec_from_file_location(module_name, path)
        if module_spec is None or module_spec.loader is None:
            load_error(f"cannot load adapter file: {path}")
        module = importlib.util.module_from_spec(module_spec)
        try:
            module_spec.loader.exec_module(module)
        except Exception as exc:
            load_error(f"adapter file failed to import: {type(exc).__name__}: {exc}")
    else:
        try:
            module = importlib.import_module(target)
        except Exception as exc:
            load_error(f"adapter module failed to import: {type(exc).__name__}: {exc}")
    func = getattr(module, func_name, None)
    if not callable(func):
        load_error(f"adapter function not found or not callable: {func_name}")
    with open(cases_path, encoding="utf-8") as fh:
        cases = json.load(fh)
    results = []
    for case in cases:
        try:
            raw = func(case)
        except Exception as exc:
            results.append({"error": f"adapter error: {type(exc).__name__}: {exc}"})
            continue
        if isinstance(raw, str):
            results.append({"response": {"text": raw}})
        elif isinstance(raw, dict):
            results.append({"response": raw})
        else:
            results.append({"error": f"adapter returned unsupported type {type(raw).__name__}"})
    write({"results": results})


main()
"#;

fn temp_dir(tag: &str) -> PathBuf {
    let n = COUNTER.fetch_add(1, Ordering::SeqCst);
    let dir = std::env::temp_dir().join(format!(
        "prompt_snap_adapter_{}_{}_{}",
        tag,
        std::process::id(),
        n
    ));
    let _ = fs::remove_dir_all(&dir);
    let _ = fs::create_dir_all(&dir);
    dir
}

/// Run the adapter over every case (one Python process, module imported once).
pub fn run_adapter(
    adapter: &Adapter,
    cases: &[JsonValue],
) -> Result<Vec<AdapterOutcome>, AdapterError> {
    let dir = temp_dir("run");
    let cases_path = dir.join("cases.json");
    let out_path = dir.join("out.json");
    let script_path = dir.join("driver.py");
    let result = (|| -> Result<Vec<AdapterOutcome>, AdapterError> {
        fs::write(&script_path, DRIVER.as_bytes())
            .map_err(|e| AdapterError(format!("cannot write adapter driver: {e}")))?;
        fs::write(
            &cases_path,
            json::dump_compact(&JsonValue::Array(cases.to_vec())).as_bytes(),
        )
        .map_err(|e| AdapterError(format!("cannot write adapter cases: {e}")))?;

        let mut last_err = None;
        let mut spawned = None;
        for py in ["python3", "python"] {
            match Command::new(py)
                .arg(&script_path)
                .arg(&adapter.spec)
                .arg(&cases_path)
                .arg(&out_path)
                .output()
            {
                Ok(output) => {
                    spawned = Some(output);
                    break;
                }
                Err(exc) => {
                    last_err = Some(exc);
                }
            }
        }
        let output = match spawned {
            Some(o) => o,
            None => {
                let detail = last_err
                    .map(|e| e.to_string())
                    .unwrap_or_else(|| "python3 not found".to_string());
                return Err(AdapterError(format!(
                    "adapter requires Python 3 (python3 not found on PATH: {detail})"
                )));
            }
        };
        let text = fs::read_to_string(&out_path).map_err(|_| {
            let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
            if stderr.is_empty() {
                AdapterError("adapter failed to run".to_string())
            } else {
                AdapterError(format!("adapter failed to run: {stderr}"))
            }
        })?;
        let data = json::parse(&text)
            .map_err(|e| AdapterError(format!("invalid adapter output: {}", e.msg)))?;
        if let Some(JsonValue::Str(msg)) = data.get("load_error") {
            return Err(AdapterError(msg.clone()));
        }
        let mut outcomes: Vec<AdapterOutcome> = Vec::new();
        if let Some(JsonValue::Array(items)) = data.get("results") {
            for item in items {
                if let Some(JsonValue::Str(err)) = item.get("error") {
                    outcomes.push(AdapterOutcome::Error(err.clone()));
                } else if let Some(resp) = item.get("response") {
                    outcomes.push(AdapterOutcome::Response(resp.clone()));
                } else {
                    outcomes.push(AdapterOutcome::Error(
                        "adapter returned unsupported type NoneType".to_string(),
                    ));
                }
            }
        }
        Ok(outcomes)
    })();
    let _ = fs::remove_dir_all(&dir);
    result
}
