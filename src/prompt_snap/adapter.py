"""Load an optional user-supplied adapter for live evaluation (bring your own model call)."""

from __future__ import annotations

import importlib
import importlib.util
from pathlib import Path
from typing import Any, Callable


class AdapterError(Exception):
    pass


def load_adapter(spec: str) -> Callable[[dict[str, Any]], Any]:
    """Load ``path/to/file.py:function`` or ``package.module:function``.

    The callable receives one serialised case dict and must return either a
    response dict (``text`` / ``tool_calls`` / ``json``) or a plain string.
    prompt-snap itself never makes network calls.
    """
    if ":" not in spec:
        raise AdapterError("adapter must be 'path/to/file.py:function' or 'module:function'")
    target, func_name = spec.rsplit(":", 1)
    if not target or not func_name:
        raise AdapterError("adapter must be 'path/to/file.py:function' or 'module:function'")

    if target.endswith(".py") or "/" in target or "\\" in target:
        path = Path(target)
        if not path.is_file():
            raise AdapterError(f"adapter file not found: {path}")
        module_name = f"prompt_snap_adapter_{path.stem}"
        module_spec = importlib.util.spec_from_file_location(module_name, path)
        if module_spec is None or module_spec.loader is None:
            raise AdapterError(f"cannot load adapter file: {path}")
        module = importlib.util.module_from_spec(module_spec)
        try:
            module_spec.loader.exec_module(module)
        except Exception as exc:
            raise AdapterError(f"adapter file failed to import: {type(exc).__name__}: {exc}") from exc
    else:
        try:
            module = importlib.import_module(target)
        except Exception as exc:
            raise AdapterError(f"adapter module failed to import: {type(exc).__name__}: {exc}") from exc

    func = getattr(module, func_name, None)
    if not callable(func):
        raise AdapterError(f"adapter function not found or not callable: {func_name}")
    return func
