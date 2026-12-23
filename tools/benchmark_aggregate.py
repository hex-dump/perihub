#!/usr/bin/env python3
"""Local CLI aggregator for PeriHub benchmark runs (Python stdlib only).

Usage:
  tools/benchmark_aggregate.py aggregate INPUT [INPUT ...] [--format json|markdown] [--allow-synthetic] [--json-out PATH] [--md-out PATH]
  tools/benchmark_aggregate.py compare INPUT INPUT [INPUT ...] [--format json|markdown] [--allow-synthetic] [--json-out PATH] [--md-out PATH]
  tools/benchmark_aggregate.py parse-results RESULTS_TXT --run-id PREFIX --version VERSION --environment vm|physical_pc --source SOURCE [--cpu-arch ARCH] [--peripherals-connected true|false] [--synthetic] [--output PATH]

Every benchmark group requires at least 3 homogeneous runs with identical
version, scenario, duration_s, environment, os, webview2, cpu_arch,
hardware_profile, peripherals_connected, and canonical metric units.
VM ("vm") and physical PC ("physical_pc") runs are strictly separated and
never aggregated or compared together.
"""

from __future__ import annotations

import argparse
import json
import math
import re
import statistics
import sys
from pathlib import Path
from typing import Any

SCHEMA_VERSION = 1
VALID_ENVIRONMENTS = ("vm", "physical_pc")
MEMORY_UNIT = "MB private working set"
CPU_UNIT = "% of one core"
MIN_RUNS = 3
SYNTHETIC_BANNER = (
    "WARNING: This output contains synthetic fixture data and MUST NOT be published "
    "or cited as real PeriHub measurements."
)

HOMOGENEITY_FIELDS = (
    "version",
    "scenario",
    "duration_s",
    "environment",
    "os",
    "webview2",
    "cpu_arch",
    "hardware_profile",
    "peripherals_connected",
    "memory_unit",
    "cpu_unit",
    "synthetic",
)

COMPARE_SHARED_FIELDS = (
    "scenario",
    "duration_s",
    "environment",
    "os",
    "webview2",
    "cpu_arch",
    "hardware_profile",
    "peripherals_connected",
    "memory_unit",
    "cpu_unit",
    "synthetic",
)

SCENARIO_LABELS = {
    "In the tray (window closed)": "tray",
    "Window open": "window_open",
}

_INSTALLER_RE = re.compile(
    r"^Installer:\s*(?P<name>.+?),\s*(?P<size>-?[0-9]+(?:\.[0-9]+)?)\s+MB\s*$"
)
_INSTALLED_RE = re.compile(
    r"^Installed:\s*(?P<path>.+?),\s*(?P<size>-?[0-9]+(?:\.[0-9]+)?)\s+MB\s*$"
)
_SYSTEM_RE = re.compile(
    r"^System:\s*(?P<os>[^,]+),\s*(?P<cpu>.+),\s*(?P<logical>\d+)\s+logical\s+processors,\s*WebView2\s+(?P<webview2>\S+)\s*$"
)
_MEASURE_RE = re.compile(
    r"^(?P<label>In the tray \(window closed\)|Window open):\s*"
    r"(?P<procs>\d+)\s+processes\s*\((?P<proc_names>[^)]*)\),\s*"
    r"memory\s+(?P<mem>-?[0-9]+(?:\.[0-9]+)?)\s+MB\s*"
    r"\(private working set;\s*perihub\.exe alone\s+(?P<mem_main>-?[0-9]+(?:\.[0-9]+)?)\s+MB\),\s*"
    r"CPU\s+(?P<cpu>-?[0-9]+(?:\.[0-9]+)?)%\s+of one core over\s+"
    r"(?P<duration>-?[0-9]+(?:\.[0-9]+)?)\s*s\s*"
    r"\(perihub\.exe alone\s+(?P<cpu_main>-?[0-9]+(?:\.[0-9]+)?)%,\s*"
    r"WebView2\s+(?P<cpu_wv>-?[0-9]+(?:\.[0-9]+)?)%\)\s*$"
)


class BenchmarkError(ValueError):
    """Raised when benchmark inputs violate schema or comparison rules."""


def _reject_json_constant(token: str) -> Any:
    raise BenchmarkError(f"Non-finite JSON numeric constant is not allowed: {token}")


def _reject_duplicate_keys(pairs: list[tuple[str, Any]]) -> dict[str, Any]:
    obj: dict[str, Any] = {}
    for key, value in pairs:
        if key in obj:
            raise BenchmarkError(f"Duplicate JSON object key: {key!r}")
        obj[key] = value
    return obj


def _load_json_text(text: str, label: str = "<input>") -> Any:
    try:
        return json.loads(
            text,
            parse_constant=_reject_json_constant,
            object_pairs_hook=_reject_duplicate_keys,
        )
    except BenchmarkError:
        raise
    except json.JSONDecodeError as exc:
        raise BenchmarkError(f"Invalid JSON in {label}: {exc}") from exc


def _require_non_empty_str(record: dict[str, Any], field: str, context: str) -> str:
    if field not in record:
        raise BenchmarkError(f"{context}: missing required field {field!r}")
    value = record[field]
    if not isinstance(value, str) or not value.strip():
        raise BenchmarkError(f"{context}: field {field!r} must be a non-empty string")
    return value.strip()


def _optional_non_empty_str(record: dict[str, Any], field: str, context: str) -> str | None:
    if field not in record or record[field] is None:
        return None
    value = record[field]
    if not isinstance(value, str) or not value.strip():
        raise BenchmarkError(f"{context}: field {field!r} must be a non-empty string when provided")
    return value.strip()


def _require_number(
    record: dict[str, Any],
    field: str,
    context: str,
    *,
    strictly_positive: bool = False,
) -> float:
    if field not in record:
        raise BenchmarkError(f"{context}: missing required field {field!r}")
    raw = record[field]
    if isinstance(raw, bool) or not isinstance(raw, (int, float)):
        raise BenchmarkError(f"{context}: field {field!r} must be a finite number")
    value = float(raw)
    if not math.isfinite(value):
        raise BenchmarkError(f"{context}: field {field!r} must be finite (got {raw!r})")
    if strictly_positive and value <= 0.0:
        raise BenchmarkError(f"{context}: field {field!r} must be > 0 (got {raw!r})")
    if not strictly_positive and value < 0.0:
        raise BenchmarkError(f"{context}: field {field!r} must be >= 0 (got {raw!r})")
    return value


def _extract_units(record: dict[str, Any], context: str) -> tuple[str, str]:
    flat_mem = record.get("memory_unit")
    flat_cpu = record.get("cpu_unit")
    nested = record.get("units")

    nested_mem: Any = None
    nested_cpu: Any = None
    if nested is not None:
        if not isinstance(nested, dict):
            raise BenchmarkError(f"{context}: field 'units' must be an object when provided")
        nested_mem = nested.get("memory")
        nested_cpu = nested.get("cpu")

    if flat_mem is not None and nested_mem is not None and flat_mem != nested_mem:
        raise BenchmarkError(f"{context}: conflicting memory unit values ({flat_mem!r} vs {nested_mem!r})")
    if flat_cpu is not None and nested_cpu is not None and flat_cpu != nested_cpu:
        raise BenchmarkError(f"{context}: conflicting cpu unit values ({flat_cpu!r} vs {nested_cpu!r})")

    memory_unit = flat_mem if flat_mem is not None else nested_mem
    cpu_unit = flat_cpu if flat_cpu is not None else nested_cpu

    if not isinstance(memory_unit, str) or not memory_unit.strip():
        raise BenchmarkError(
            f"{context}: missing required memory unit (expected {MEMORY_UNIT!r})"
        )
    if not isinstance(cpu_unit, str) or not cpu_unit.strip():
        raise BenchmarkError(
            f"{context}: missing required cpu unit (expected {CPU_UNIT!r})"
        )

    memory_unit = memory_unit.strip()
    cpu_unit = cpu_unit.strip()
    if memory_unit != MEMORY_UNIT:
        raise BenchmarkError(
            f"{context}: unsupported memory_unit {memory_unit!r} (expected {MEMORY_UNIT!r})"
        )
    if cpu_unit != CPU_UNIT:
        raise BenchmarkError(
            f"{context}: unsupported cpu_unit {cpu_unit!r} (expected {CPU_UNIT!r})"
        )
    return memory_unit, cpu_unit


def validate_run(
    record: Any,
    *,
    index: int = 0,
    file_synthetic: bool = False,
    file_provenance: str | None = None,
) -> dict[str, Any]:
    """Validate and normalize one benchmark run record."""
    if not isinstance(record, dict):
        raise BenchmarkError(f"run[{index}]: expected JSON object")

    raw_id = record.get("run_id")
    context = f"run[{index}] ({raw_id})" if isinstance(raw_id, str) and raw_id.strip() else f"run[{index}]"

    run_id = _require_non_empty_str(record, "run_id", context)
    context = f"run {run_id!r}"

    version = _require_non_empty_str(record, "version", context)
    scenario = _require_non_empty_str(record, "scenario", context)
    duration_s = _require_number(record, "duration_s", context, strictly_positive=True)

    environment = _require_non_empty_str(record, "environment", context)
    if environment not in VALID_ENVIRONMENTS:
        raise BenchmarkError(
            f"{context}: invalid environment {environment!r} (expected one of {VALID_ENVIRONMENTS})"
        )

    os_name = _require_non_empty_str(record, "os", context)
    webview2 = _require_non_empty_str(record, "webview2", context)

    cpu_arch = _optional_non_empty_str(record, "cpu_arch", context)
    hardware_profile = _optional_non_empty_str(record, "hardware_profile", context)
    if cpu_arch is None and hardware_profile is None:
        raise BenchmarkError(
            f"{context}: at least one of 'cpu_arch' or 'hardware_profile' is required"
        )

    source = _require_non_empty_str(record, "source", context)
    provenance = _optional_non_empty_str(record, "provenance", context)
    if file_provenance is not None and provenance is not None and provenance != file_provenance:
        raise BenchmarkError(
            f"{context}: conflicting provenance ({provenance!r} vs file provenance {file_provenance!r})"
        )
    if provenance is None:
        provenance = file_provenance

    memory_mb = _require_number(record, "memory_mb", context, strictly_positive=False)
    cpu_pct_one_core = _require_number(record, "cpu_pct_one_core", context, strictly_positive=False)
    memory_unit, cpu_unit = _extract_units(record, context)

    peripherals_connected: bool | None = None
    if "peripherals_connected" in record:
        raw_periph = record["peripherals_connected"]
        if not isinstance(raw_periph, bool):
            raise BenchmarkError(
                f"{context}: optional field 'peripherals_connected' must be a boolean when present"
            )
        peripherals_connected = raw_periph

    if "synthetic" in record:
        raw_synth = record["synthetic"]
        if not isinstance(raw_synth, bool):
            raise BenchmarkError(f"{context}: optional field 'synthetic' must be a boolean when present")
        synthetic = raw_synth
    else:
        synthetic = False

    if file_synthetic and not synthetic:
        if "synthetic" in record:
            raise BenchmarkError(
                f"{context}: run sets synthetic=false inside a file marked synthetic=true"
            )
        synthetic = True

    normalized: dict[str, Any] = {
        "run_id": run_id,
        "version": version,
        "scenario": scenario,
        "duration_s": duration_s,
        "environment": environment,
        "os": os_name,
        "webview2": webview2,
        "cpu_arch": cpu_arch,
        "hardware_profile": hardware_profile,
        "source": source,
        "provenance": provenance,
        "memory_mb": memory_mb,
        "memory_unit": memory_unit,
        "cpu_pct_one_core": cpu_pct_one_core,
        "cpu_unit": cpu_unit,
        "peripherals_connected": peripherals_connected,
        "synthetic": synthetic,
    }
    return normalized


def load_runs_from_data(data: Any, label: str = "<input>") -> list[dict[str, Any]]:
    """Extract and validate benchmark runs from parsed JSON data."""
    file_synthetic = False
    file_provenance: str | None = None
    raw_runs: Any

    if isinstance(data, list):
        raw_runs = data
    elif isinstance(data, dict):
        if "runs" not in data or not isinstance(data["runs"], list):
            raise BenchmarkError(f"{label}: expected JSON array or object with a 'runs' array")
        if "synthetic" in data:
            if not isinstance(data["synthetic"], bool):
                raise BenchmarkError(f"{label}: top-level 'synthetic' must be a boolean")
            file_synthetic = data["synthetic"]
        if "provenance" in data and data["provenance"] is not None:
            if not isinstance(data["provenance"], str) or not data["provenance"].strip():
                raise BenchmarkError(f"{label}: top-level 'provenance' must be a non-empty string")
            file_provenance = data["provenance"].strip()
        raw_runs = data["runs"]
    else:
        raise BenchmarkError(f"{label}: expected JSON array or object with a 'runs' array")

    return [
        validate_run(
            item,
            index=idx,
            file_synthetic=file_synthetic,
            file_provenance=file_provenance,
        )
        for idx, item in enumerate(raw_runs)
    ]


def load_runs_from_file(path: Path) -> list[dict[str, Any]]:
    """Read and validate benchmark runs from a JSON file."""
    try:
        text = path.read_text(encoding="utf-8")
    except OSError as exc:
        raise BenchmarkError(f"Could not read {path}: {exc}") from exc
    data = _load_json_text(text, label=str(path))
    return load_runs_from_data(data, label=str(path))


def _check_unique_run_ids(runs: list[dict[str, Any]], scope: str) -> None:
    seen: set[str] = set()
    for run in runs:
        run_id = run["run_id"]
        if run_id in seen:
            raise BenchmarkError(f"{scope}: duplicate run_id {run_id!r}")
        seen.add(run_id)


def _check_synthetic_policy(runs: list[dict[str, Any]], *, allow_synthetic: bool) -> bool:
    flags = {run["synthetic"] for run in runs}
    if len(flags) > 1:
        raise BenchmarkError("Cannot mix synthetic and non-synthetic runs in the same aggregate/comparison")
    is_synthetic = True in flags
    if is_synthetic and not allow_synthetic:
        raise BenchmarkError(
            "Refusing synthetic fixture data without --allow-synthetic. "
            "Pass --allow-synthetic only for local tests; synthetic output MUST NOT be published."
        )
    return is_synthetic


def _check_homogeneity(runs: list[dict[str, Any]], fields: tuple[str, ...], scope: str) -> None:
    first = runs[0]
    for field in fields:
        expected = first[field]
        for run in runs[1:]:
            actual = run[field]
            if actual != expected:
                if field == "environment":
                    raise BenchmarkError(
                        f"{scope}: refusing to mix environments ({expected!r} vs {actual!r}); "
                        "vm and physical_pc runs must stay strictly separated"
                    )
                raise BenchmarkError(
                    f"{scope}: non-homogeneous field {field!r} "
                    f"({expected!r} in run {first['run_id']!r} vs {actual!r} in run {run['run_id']!r})"
                )


def _summarize_metric(values: list[float], unit: str) -> dict[str, Any]:
    return {
        "unit": unit,
        "n": len(values),
        "median": float(statistics.median(values)),
        "min": float(min(values)),
        "max": float(max(values)),
    }


def _unique_preserve_order(values: list[str]) -> list[str]:
    seen: set[str] = set()
    out: list[str] = []
    for value in values:
        if value not in seen:
            seen.add(value)
            out.append(value)
    return out


def aggregate_runs(runs: list[dict[str, Any]], *, allow_synthetic: bool = False) -> dict[str, Any]:
    """Validate and aggregate a single homogeneous group of >= 3 benchmark runs."""
    normalized = [validate_run(run, index=idx) for idx, run in enumerate(runs)]
    if len(normalized) < MIN_RUNS:
        raise BenchmarkError(
            f"Aggregate requires at least {MIN_RUNS} runs per group (got {len(normalized)})"
        )

    _check_unique_run_ids(normalized, "aggregate")
    is_synthetic = _check_synthetic_policy(normalized, allow_synthetic=allow_synthetic)
    _check_homogeneity(normalized, HOMOGENEITY_FIELDS, "aggregate")

    first = normalized[0]
    mem_values = [r["memory_mb"] for r in normalized]
    cpu_values = [r["cpu_pct_one_core"] for r in normalized]
    sources = _unique_preserve_order([r["source"] for r in normalized])
    file_provenance = _unique_preserve_order(
        [r["provenance"] for r in normalized if r["provenance"] is not None]
    )

    return {
        "schema_version": SCHEMA_VERSION,
        "kind": "aggregate",
        "synthetic": is_synthetic,
        "warning": SYNTHETIC_BANNER if is_synthetic else None,
        "group": {
            "version": first["version"],
            "scenario": first["scenario"],
            "duration_s": first["duration_s"],
            "environment": first["environment"],
            "os": first["os"],
            "webview2": first["webview2"],
            "cpu_arch": first["cpu_arch"],
            "hardware_profile": first["hardware_profile"],
            "peripherals_connected": first["peripherals_connected"],
            "memory_unit": first["memory_unit"],
            "cpu_unit": first["cpu_unit"],
        },
        "n": len(normalized),
        "run_ids": [r["run_id"] for r in normalized],
        "provenance": {
            "sources": sources,
            "labels": file_provenance,
        },
        "metrics": {
            "memory_mb": _summarize_metric(mem_values, first["memory_unit"]),
            "cpu_pct_one_core": _summarize_metric(cpu_values, first["cpu_unit"]),
        },
    }


def _metric_delta(baseline_median: float, current_median: float) -> dict[str, float | None]:
    abs_delta = float(current_median - baseline_median)
    pct_delta: float | None = None
    if baseline_median > 0.0:
        pct_delta = float((abs_delta / baseline_median) * 100.0)
    return {"abs": abs_delta, "pct": pct_delta}


def compare_groups(
    groups_of_runs: list[list[dict[str, Any]]],
    *,
    allow_synthetic: bool = False,
) -> dict[str, Any]:
    """Compare >= 2 homogeneous groups across versions under matching conditions."""
    if len(groups_of_runs) < 2:
        raise BenchmarkError("Compare requires at least 2 benchmark groups")

    # Validate each group independently first.
    aggregates: list[dict[str, Any]] = []
    for idx, runs in enumerate(groups_of_runs):
        try:
            agg = aggregate_runs(runs, allow_synthetic=allow_synthetic)
        except BenchmarkError as exc:
            raise BenchmarkError(f"compare group[{idx}]: {exc}") from exc
        aggregates.append(agg)

    seen_run_ids: set[str] = set()
    for agg in aggregates:
        for run_id in agg["run_ids"]:
            if run_id in seen_run_ids:
                raise BenchmarkError(f"compare: duplicate run_id {run_id!r}")
            seen_run_ids.add(run_id)

    synth_flags = {agg["synthetic"] for agg in aggregates}
    if len(synth_flags) > 1:
        raise BenchmarkError("Cannot mix synthetic and non-synthetic runs in the same aggregate/comparison")
    is_synthetic = True in synth_flags

    # Check strict cross-group homogeneity on all non-version attributes.
    base_group = aggregates[0]["group"]
    for idx, agg in enumerate(aggregates[1:], start=1):
        grp = agg["group"]
        for field in COMPARE_SHARED_FIELDS:
            if field == "synthetic":
                continue
            expected = base_group[field]
            actual = grp[field]
            if actual != expected:
                if field == "environment":
                    raise BenchmarkError(
                        f"compare: refusing to compare different environments "
                        f"({expected!r} vs {actual!r}); vm and physical_pc must never be compared together"
                    )
                raise BenchmarkError(
                    f"compare: mismatched {field!r} between group[0] ({expected!r}) and group[{idx}] ({actual!r})"
                )

    seen_versions: set[str] = set()
    for agg in aggregates:
        ver = agg["group"]["version"]
        if ver in seen_versions:
            raise BenchmarkError(
                f"compare: duplicate version {ver!r}; use 'aggregate' to combine runs of the same version"
            )
        seen_versions.add(ver)

    base_mem = aggregates[0]["metrics"]["memory_mb"]["median"]
    base_cpu = aggregates[0]["metrics"]["cpu_pct_one_core"]["median"]

    compared_groups: list[dict[str, Any]] = []
    for idx, agg in enumerate(aggregates):
        cur_mem = agg["metrics"]["memory_mb"]["median"]
        cur_cpu = agg["metrics"]["cpu_pct_one_core"]["median"]
        entry = {
            "version": agg["group"]["version"],
            "n": agg["n"],
            "run_ids": agg["run_ids"],
            "provenance": agg["provenance"],
            "metrics": agg["metrics"],
            "delta_vs_baseline": None
            if idx == 0
            else {
                "memory_mb_median": _metric_delta(base_mem, cur_mem),
                "cpu_pct_one_core_median": _metric_delta(base_cpu, cur_cpu),
            },
        }
        compared_groups.append(entry)

    shared = {k: base_group[k] for k in COMPARE_SHARED_FIELDS if k != "synthetic"}
    return {
        "schema_version": SCHEMA_VERSION,
        "kind": "compare",
        "synthetic": is_synthetic,
        "warning": SYNTHETIC_BANNER if is_synthetic else None,
        "shared": shared,
        "baseline_version": base_group["version"],
        "groups": compared_groups,
    }


def _fmt_num(value: float) -> str:
    if abs(value - round(value, 2)) < 1e-9:
        return f"{value:.2f}"
    return f"{value:.6f}".rstrip("0").rstrip(".")


def _fmt_signed(value: float) -> str:
    prefix = "+" if value > 0 else ""
    return f"{prefix}{_fmt_num(value)}"


def _fmt_peripherals(value: bool | None) -> str:
    if value is None:
        return "unspecified"
    return "true" if value else "false"


def _fmt_duration(value: float) -> str:
    if abs(value - round(value)) < 1e-9:
        return f"{int(round(value))} s"
    return f"{_fmt_num(value)} s"


def _fmt_provenance(provenance: dict[str, Any]) -> str:
    sources = provenance.get("sources") or []
    return ", ".join(sources) if sources else "none"


def render_aggregate_markdown(summary: dict[str, Any]) -> str:
    """Render an aggregate summary dict as Markdown."""
    grp = summary["group"]
    mem = summary["metrics"]["memory_mb"]
    cpu = summary["metrics"]["cpu_pct_one_core"]

    lines: list[str] = []
    if summary.get("synthetic"):
        lines.append(f"> **{SYNTHETIC_BANNER}**")
        lines.append("")

    lines.append(
        f"## PeriHub Benchmark Summary ({grp['version']} - {grp['scenario']} - {grp['environment']})"
    )
    lines.append("")
    lines.append(f"- Version: `{grp['version']}`")
    lines.append(f"- Scenario: `{grp['scenario']}`")
    lines.append(f"- Environment: `{grp['environment']}` (vm and physical_pc are never combined)")
    lines.append(f"- Duration: {_fmt_duration(grp['duration_s'])}")
    lines.append(f"- Sample count (n): {summary['n']}")
    lines.append(f"- Peripherals connected: `{_fmt_peripherals(grp['peripherals_connected'])}`")
    lines.append(f"- OS: {grp['os']}")
    lines.append(f"- WebView2: {grp['webview2']}")
    if grp.get("cpu_arch") is not None:
        lines.append(f"- CPU arch: `{grp['cpu_arch']}`")
    if grp.get("hardware_profile") is not None:
        lines.append(f"- Hardware profile: {grp['hardware_profile']}")
    lines.append(f"- Provenance (sources): {_fmt_provenance(summary['provenance'])}")
    lines.append("")
    lines.append("| Metric | Unit | n | Median | Min | Max | Range (min-max) |")
    lines.append("| --- | --- | ---: | ---: | ---: | ---: | --- |")
    lines.append(
        f"| Memory | {mem['unit']} | {mem['n']} | {_fmt_num(mem['median'])} | "
        f"{_fmt_num(mem['min'])} | {_fmt_num(mem['max'])} | "
        f"{_fmt_num(mem['min'])} - {_fmt_num(mem['max'])} |"
    )
    lines.append(
        f"| CPU | {cpu['unit']} | {cpu['n']} | {_fmt_num(cpu['median'])} | "
        f"{_fmt_num(cpu['min'])} | {_fmt_num(cpu['max'])} | "
        f"{_fmt_num(cpu['min'])} - {_fmt_num(cpu['max'])} |"
    )
    return "\n".join(lines) + "\n"


def render_compare_markdown(comparison: dict[str, Any]) -> str:
    """Render a cross-version comparison dict as Markdown."""
    shared = comparison["shared"]
    baseline = comparison["baseline_version"]

    lines: list[str] = []
    if comparison.get("synthetic"):
        lines.append(f"> **{SYNTHETIC_BANNER}**")
        lines.append("")

    lines.append(
        f"## PeriHub Benchmark Comparison ({shared['scenario']} - {shared['environment']})"
    )
    lines.append("")
    lines.append(f"- Scenario: `{shared['scenario']}`")
    lines.append(f"- Environment: `{shared['environment']}` (same-environment comparison only)")
    lines.append(f"- Duration: {_fmt_duration(shared['duration_s'])}")
    lines.append(f"- Peripherals connected: `{_fmt_peripherals(shared['peripherals_connected'])}`")
    lines.append(f"- OS: {shared['os']}")
    lines.append(f"- WebView2: {shared['webview2']}")
    if shared.get("cpu_arch") is not None:
        lines.append(f"- CPU arch: `{shared['cpu_arch']}`")
    if shared.get("hardware_profile") is not None:
        lines.append(f"- Hardware profile: {shared['hardware_profile']}")
    lines.append(f"- Baseline version: `{baseline}`")
    lines.append("")
    lines.append(
        f"| Version | n | Memory median (min-max) [{shared['memory_unit']}] | "
        f"Memory delta vs {baseline} | "
        f"CPU median (min-max) [{shared['cpu_unit']}] | "
        f"CPU delta vs {baseline} | Provenance (sources) |"
    )
    lines.append("| --- | ---: | --- | --- | --- | --- | --- |")

    for entry in comparison["groups"]:
        mem = entry["metrics"]["memory_mb"]
        cpu = entry["metrics"]["cpu_pct_one_core"]
        delta = entry["delta_vs_baseline"]
        if delta is None:
            mem_delta_s = "baseline"
            cpu_delta_s = "baseline"
        else:
            md = delta["memory_mb_median"]
            cd = delta["cpu_pct_one_core_median"]
            mem_pct = f" ({_fmt_signed(md['pct'])}%)" if md["pct"] is not None else ""
            cpu_pct = f" ({_fmt_signed(cd['pct'])}%)" if cd["pct"] is not None else ""
            mem_delta_s = f"{_fmt_signed(md['abs'])}{mem_pct}"
            cpu_delta_s = f"{_fmt_signed(cd['abs'])}{cpu_pct}"
        lines.append(
            f"| `{entry['version']}` | {entry['n']} | "
            f"{_fmt_num(mem['median'])} ({_fmt_num(mem['min'])} - {_fmt_num(mem['max'])}) | "
            f"{mem_delta_s} | "
            f"{_fmt_num(cpu['median'])} ({_fmt_num(cpu['min'])} - {_fmt_num(cpu['max'])}) | "
            f"{cpu_delta_s} | "
            f"{_fmt_provenance(entry['provenance'])} |"
        )
    return "\n".join(lines) + "\n"


def parse_results_txt(
    text: str,
    *,
    run_id_prefix: str,
    version: str,
    environment: str,
    source: str,
    cpu_arch: str | None = None,
    peripherals_connected: bool | None = None,
    synthetic: bool = False,
) -> list[dict[str, Any]]:
    """Parse measure-windows.yml results.txt lines into structured run records.

    Explicit metadata (run_id_prefix, version, environment, source) is required
    because results.txt itself does not record version, provenance, or whether
    the host was a VM or a physical PC.
    """
    if environment not in VALID_ENVIRONMENTS:
        raise BenchmarkError(
            f"parse_results_txt: invalid environment {environment!r} (expected one of {VALID_ENVIRONMENTS})"
        )
    if not run_id_prefix.strip():
        raise BenchmarkError("parse_results_txt: run_id_prefix must be non-empty")
    if not version.strip():
        raise BenchmarkError("parse_results_txt: version must be non-empty")
    if not source.strip():
        raise BenchmarkError("parse_results_txt: source must be non-empty")

    os_name: str | None = None
    webview2: str | None = None
    hardware_profile: str | None = None
    installer_mb: float | None = None
    installed_mb: float | None = None
    runs: list[dict[str, Any]] = []

    for raw_line in text.lstrip("\ufeff").splitlines():
        line = raw_line.strip()
        if not line:
            continue

        m_inst = _INSTALLER_RE.match(line)
        if m_inst:
            installer_mb = float(m_inst.group("size"))
            continue

        m_installed = _INSTALLED_RE.match(line)
        if m_installed:
            installed_mb = float(m_installed.group("size"))
            continue

        if line.startswith("System:"):
            m_sys = _SYSTEM_RE.match(line)
            if not m_sys:
                raise BenchmarkError(f"parse_results_txt: malformed System line: {line!r}")
            os_name = m_sys.group("os").strip()
            cpu_name = m_sys.group("cpu").strip()
            logical = m_sys.group("logical")
            hardware_profile = f"{cpu_name}, {logical} logical processors"
            webview2 = m_sys.group("webview2").strip()
            continue

        if any(line.startswith(f"{label}:") for label in SCENARIO_LABELS):
            m_meas = _MEASURE_RE.match(line)
            if not m_meas:
                raise BenchmarkError(f"parse_results_txt: malformed measurement line: {line!r}")
            if os_name is None or webview2 is None or hardware_profile is None:
                raise BenchmarkError(
                    "parse_results_txt: measurement line appeared before a System: line"
                )
            scenario = SCENARIO_LABELS[m_meas.group("label")]
            record: dict[str, Any] = {
                "run_id": f"{run_id_prefix.strip()}-{scenario}",
                "version": version.strip(),
                "scenario": scenario,
                "duration_s": float(m_meas.group("duration")),
                "environment": environment,
                "os": os_name,
                "webview2": webview2,
                "hardware_profile": hardware_profile,
                "source": source.strip(),
                "memory_mb": float(m_meas.group("mem")),
                "memory_unit": MEMORY_UNIT,
                "cpu_pct_one_core": float(m_meas.group("cpu")),
                "cpu_unit": CPU_UNIT,
                "synthetic": synthetic,
                "process_count": int(m_meas.group("procs")),
                "memory_main_mb": float(m_meas.group("mem_main")),
                "cpu_main_pct_one_core": float(m_meas.group("cpu_main")),
                "cpu_webview2_pct_one_core": float(m_meas.group("cpu_wv")),
            }
            if cpu_arch is not None:
                record["cpu_arch"] = cpu_arch.strip()
            if peripherals_connected is not None:
                record["peripherals_connected"] = peripherals_connected
            if installer_mb is not None:
                record["installer_mb"] = installer_mb
            if installed_mb is not None:
                record["installed_mb"] = installed_mb
            # Fail fast if any parsed number is negative or non-finite.
            validate_run(record, index=len(runs))
            runs.append(record)

    if os_name is None or webview2 is None or hardware_profile is None:
        raise BenchmarkError("parse_results_txt: missing required 'System:' line")
    if not runs:
        raise BenchmarkError("parse_results_txt: no recognized scenario measurement lines found")
    return runs


def _parse_bool_arg(value: str) -> bool:
    if value == "true":
        return True
    if value == "false":
        return False
    raise argparse.ArgumentTypeError("expected 'true' or 'false'")


def _write_output(path: Path, text: str) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(text, encoding="utf-8")


def _emit(
    data: dict[str, Any],
    markdown_text: str,
    *,
    fmt: str,
    json_out: Path | None,
    md_out: Path | None,
) -> None:
    json_text = json.dumps(data, indent=2) + "\n"
    if json_out is not None:
        _write_output(json_out, json_text)
    if md_out is not None:
        _write_output(md_out, markdown_text)
    if fmt == "json":
        sys.stdout.write(json_text)
    else:
        sys.stdout.write(markdown_text)


def build_parser() -> argparse.ArgumentParser:
    parser = argparse.ArgumentParser(
        description="Validate, aggregate, and compare PeriHub benchmark runs (stdlib only)."
    )
    sub = parser.add_subparsers(dest="command", required=True)

    p_agg = sub.add_parser("aggregate", help="Aggregate >= 3 homogeneous runs into median and min-max range.")
    p_agg.add_argument("inputs", nargs="+", type=Path, help="Input JSON benchmark file(s).")
    p_agg.add_argument("--format", choices=("json", "markdown"), default="json", dest="fmt")
    p_agg.add_argument(
        "--allow-synthetic",
        action="store_true",
        help="Allow synthetic fixture runs (output is stamped with a DO NOT PUBLISH banner).",
    )
    p_agg.add_argument("--json-out", type=Path, help="Optional path to also write JSON summary.")
    p_agg.add_argument("--md-out", type=Path, help="Optional path to also write Markdown summary.")

    p_cmp = sub.add_parser(
        "compare",
        help="Compare >= 2 homogeneous groups across versions under matching environment/scenario/duration.",
    )
    p_cmp.add_argument("inputs", nargs="+", type=Path, help="One JSON file per version group (at least 2).")
    p_cmp.add_argument("--format", choices=("json", "markdown"), default="json", dest="fmt")
    p_cmp.add_argument(
        "--allow-synthetic",
        action="store_true",
        help="Allow synthetic fixture runs (output is stamped with a DO NOT PUBLISH banner).",
    )
    p_cmp.add_argument("--json-out", type=Path, help="Optional path to also write JSON comparison.")
    p_cmp.add_argument("--md-out", type=Path, help="Optional path to also write Markdown comparison.")

    p_parse = sub.add_parser(
        "parse-results",
        help="Parse measure-windows.yml results.txt into structured run records.",
    )
    p_parse.add_argument("results_txt", type=Path, help="Path to results.txt from measure-windows.yml.")
    p_parse.add_argument("--run-id", required=True, help="Prefix for generated run_id values.")
    p_parse.add_argument("--version", required=True, help="PeriHub version measured (e.g. 0.17.0).")
    p_parse.add_argument("--environment", required=True, choices=VALID_ENVIRONMENTS)
    p_parse.add_argument("--source", required=True, help="Provenance string/URL/local note.")
    p_parse.add_argument("--cpu-arch", help="Optional CPU architecture label (e.g. x86_64).")
    p_parse.add_argument(
        "--peripherals-connected",
        type=_parse_bool_arg,
        help="Optional explicit boolean: true or false.",
    )
    p_parse.add_argument("--synthetic", action="store_true", help="Mark parsed records as synthetic.")
    p_parse.add_argument("--output", type=Path, help="Optional path to write JSON output.")

    return parser


def main(argv: list[str] | None = None) -> int:
    parser = build_parser()
    args = parser.parse_args(argv)

    try:
        if args.command == "aggregate":
            runs: list[dict[str, Any]] = []
            for path in args.inputs:
                runs.extend(load_runs_from_file(path))
            summary = aggregate_runs(runs, allow_synthetic=args.allow_synthetic)
            markdown_text = render_aggregate_markdown(summary)
            _emit(summary, markdown_text, fmt=args.fmt, json_out=args.json_out, md_out=args.md_out)
            return 0

        if args.command == "compare":
            groups = [load_runs_from_file(path) for path in args.inputs]
            comparison = compare_groups(groups, allow_synthetic=args.allow_synthetic)
            markdown_text = render_compare_markdown(comparison)
            _emit(comparison, markdown_text, fmt=args.fmt, json_out=args.json_out, md_out=args.md_out)
            return 0

        if args.command == "parse-results":
            try:
                text = args.results_txt.read_text(encoding="utf-8-sig")
            except OSError as exc:
                raise BenchmarkError(f"Could not read {args.results_txt}: {exc}") from exc
            runs = parse_results_txt(
                text,
                run_id_prefix=args.run_id,
                version=args.version,
                environment=args.environment,
                source=args.source,
                cpu_arch=args.cpu_arch,
                peripherals_connected=args.peripherals_connected,
                synthetic=args.synthetic,
            )
            payload = json.dumps({"runs": runs}, indent=2) + "\n"
            if args.output is not None:
                _write_output(args.output, payload)
            else:
                sys.stdout.write(payload)
            return 0

    except BenchmarkError as exc:
        sys.stderr.write(f"error: {exc}\n")
        return 1

    return 2


if __name__ == "__main__":
    sys.exit(main())
