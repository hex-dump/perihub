#!/usr/bin/env python3
"""Tests for tools/benchmark_aggregate.py: python3 -I -m unittest discover -s tools -p 'test_*.py'."""

from __future__ import annotations

import copy
import json
import math
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

TOOLS_DIR = Path(__file__).resolve().parent
FIXTURES_DIR = TOOLS_DIR / "fixtures" / "benchmarks"
SCRIPT = TOOLS_DIR / "benchmark_aggregate.py"

sys.path.insert(0, str(TOOLS_DIR))
import benchmark_aggregate as ba  # noqa: E402


def make_run(idx: int, **overrides: object) -> dict[str, object]:
    run: dict[str, object] = {
        "run_id": f"run-{idx}",
        "version": "0.17.0",
        "scenario": "tray",
        "duration_s": 120,
        "environment": "vm",
        "os": "Windows Server 2025 10.0.26100",
        "webview2": "135.0.0.1",
        "cpu_arch": "x86_64",
        "hardware_profile": "Test vCPU, 4 logical processors",
        "source": "local-test-note",
        "memory_mb": 100.0 + idx,
        "memory_unit": ba.MEMORY_UNIT,
        "cpu_pct_one_core": 0.5 + idx * 0.1,
        "cpu_unit": ba.CPU_UNIT,
        "peripherals_connected": False,
        "synthetic": False,
    }
    run.update(overrides)
    return run


def run_cli(*args: str) -> subprocess.CompletedProcess[str]:
    return subprocess.run(
        [sys.executable, "-I", str(SCRIPT), *args],
        capture_output=True,
        text=True,
        check=False,
    )


class AggregateTests(unittest.TestCase):
    def test_odd_sample_count_median_and_range(self) -> None:
        runs = ba.load_runs_from_file(FIXTURES_DIR / "vm_tray_3runs.json")
        summary = ba.aggregate_runs(runs, allow_synthetic=True)
        self.assertTrue(summary["synthetic"])
        self.assertIn("MUST NOT be published", summary["warning"])
        self.assertEqual(summary["n"], 3)
        self.assertEqual(summary["group"]["environment"], "vm")
        self.assertEqual(summary["group"]["scenario"], "tray")
        self.assertEqual(summary["group"]["duration_s"], 120.0)
        self.assertEqual(summary["provenance"]["sources"], ["synthetic-fixture"])

        mem = summary["metrics"]["memory_mb"]
        cpu = summary["metrics"]["cpu_pct_one_core"]
        self.assertEqual((mem["median"], mem["min"], mem["max"]), (102.0, 100.0, 108.0))
        self.assertEqual((cpu["median"], cpu["min"], cpu["max"]), (0.5, 0.4, 0.8))

    def test_even_sample_count_median_and_range(self) -> None:
        runs = [
            make_run(1, memory_mb=80.0, cpu_pct_one_core=1.0),
            make_run(2, memory_mb=120.0, cpu_pct_one_core=0.2),
            make_run(3, memory_mb=90.0, cpu_pct_one_core=0.4),
            make_run(4, memory_mb=100.0, cpu_pct_one_core=0.8),
        ]
        summary = ba.aggregate_runs(runs)
        self.assertFalse(summary["synthetic"])
        self.assertIsNone(summary["warning"])
        self.assertEqual(summary["n"], 4)
        self.assertEqual(
            summary["metrics"]["memory_mb"],
            {"unit": ba.MEMORY_UNIT, "n": 4, "median": 95.0, "min": 80.0, "max": 120.0},
        )
        self.assertAlmostEqual(summary["metrics"]["cpu_pct_one_core"]["median"], 0.6)
        self.assertEqual(summary["metrics"]["cpu_pct_one_core"]["min"], 0.2)
        self.assertEqual(summary["metrics"]["cpu_pct_one_core"]["max"], 1.0)

    def test_refuses_less_than_three_runs(self) -> None:
        for count in (0, 1, 2):
            with self.assertRaises(ba.BenchmarkError):
                ba.aggregate_runs([make_run(i) for i in range(count)])

        incomplete = ba.load_runs_from_file(FIXTURES_DIR / "invalid_incomplete_2runs.json")
        with self.assertRaisesRegex(ba.BenchmarkError, "at least 3 runs"):
            ba.aggregate_runs(incomplete, allow_synthetic=True)

    def test_refuses_missing_required_fields(self) -> None:
        required = (
            "run_id",
            "version",
            "scenario",
            "duration_s",
            "environment",
            "os",
            "webview2",
            "source",
            "memory_mb",
            "cpu_pct_one_core",
        )
        for field in required:
            runs = [make_run(1), make_run(2), make_run(3)]
            del runs[1][field]
            with self.assertRaises(ba.BenchmarkError, msg=f"should reject missing {field}"):
                ba.aggregate_runs(runs)

        # Missing both cpu_arch and hardware_profile must fail.
        runs = [make_run(1), make_run(2), make_run(3)]
        del runs[0]["cpu_arch"]
        del runs[0]["hardware_profile"]
        with self.assertRaisesRegex(ba.BenchmarkError, "cpu_arch.*hardware_profile"):
            ba.aggregate_runs(runs)

    def test_refuses_missing_or_invalid_units(self) -> None:
        runs = [make_run(1), make_run(2), make_run(3)]
        del runs[0]["memory_unit"]
        with self.assertRaisesRegex(ba.BenchmarkError, "memory unit"):
            ba.aggregate_runs(runs)

        runs = [make_run(1), make_run(2), make_run(3)]
        del runs[0]["cpu_unit"]
        with self.assertRaisesRegex(ba.BenchmarkError, "cpu unit"):
            ba.aggregate_runs(runs)

        runs = [make_run(1), make_run(2), make_run(3)]
        runs[0]["memory_unit"] = "MB working set"
        with self.assertRaisesRegex(ba.BenchmarkError, "unsupported memory_unit"):
            ba.aggregate_runs(runs)

        runs = [make_run(1), make_run(2), make_run(3)]
        runs[0]["cpu_unit"] = "% total CPU"
        with self.assertRaisesRegex(ba.BenchmarkError, "unsupported cpu_unit"):
            ba.aggregate_runs(runs)

        # Nested units object works when matching, fails when conflicting with flat field.
        runs = [make_run(1), make_run(2), make_run(3)]
        for r in runs:
            del r["memory_unit"]
            del r["cpu_unit"]
            r["units"] = {"memory": ba.MEMORY_UNIT, "cpu": ba.CPU_UNIT}
        self.assertEqual(ba.aggregate_runs(runs)["n"], 3)

        runs[0]["memory_unit"] = "KiB"
        with self.assertRaisesRegex(ba.BenchmarkError, "conflicting memory unit"):
            ba.aggregate_runs(runs)

    def test_refuses_nan_inf_negative_zero_duration_and_bool_numbers(self) -> None:
        bad_cases = [
            ("memory_mb", math.nan),
            ("memory_mb", math.inf),
            ("memory_mb", -math.inf),
            ("memory_mb", -0.1),
            ("memory_mb", True),
            ("cpu_pct_one_core", math.nan),
            ("cpu_pct_one_core", math.inf),
            ("cpu_pct_one_core", -0.01),
            ("cpu_pct_one_core", False),
            ("duration_s", 0),
            ("duration_s", -120),
            ("duration_s", math.nan),
            ("duration_s", math.inf),
            ("duration_s", True),
        ]
        for field, value in bad_cases:
            runs = [make_run(1), make_run(2), make_run(3)]
            runs[2][field] = value
            with self.assertRaises(ba.BenchmarkError, msg=f"should reject {field}={value!r}"):
                ba.aggregate_runs(runs)

        # Non-standard JSON NaN/Infinity tokens must also be rejected when loading files.
        for token in ("NaN", "Infinity", "-Infinity"):
            raw = json.dumps([make_run(1), make_run(2), make_run(3)]).replace("101.0", token, 1)
            with self.assertRaisesRegex(ba.BenchmarkError, "Non-finite"):
                ba.load_runs_from_data(ba._load_json_text(raw, "mem"))

    def test_refuses_duplicate_run_ids_and_duplicate_json_keys(self) -> None:
        runs = [make_run(1), make_run(2), make_run(1)]
        with self.assertRaisesRegex(ba.BenchmarkError, "duplicate run_id"):
            ba.aggregate_runs(runs)

        dup_json = '[{"run_id": "a", "run_id": "b"}]'
        with self.assertRaisesRegex(ba.BenchmarkError, "Duplicate JSON object key"):
            ba._load_json_text(dup_json, "mem")

    def test_refuses_invalid_environment_peripherals_and_synthetic_flags(self) -> None:
        for bad_env in ("laptop", "cloud", ""):
            runs = [make_run(1, environment=bad_env), make_run(2), make_run(3)]
            with self.assertRaises(ba.BenchmarkError):
                ba.aggregate_runs(runs)

        for bad_periph in ("false", 0, None):
            runs = [make_run(1, peripherals_connected=bad_periph), make_run(2), make_run(3)]
            with self.assertRaises(ba.BenchmarkError):
                ba.aggregate_runs(runs)

        runs = [make_run(1, synthetic="true"), make_run(2), make_run(3)]
        with self.assertRaises(ba.BenchmarkError):
            ba.aggregate_runs(runs)

        # Run cannot flip synthetic=true wrapper back to false.
        wrapper = {"synthetic": True, "runs": [make_run(1, synthetic=False), make_run(2, synthetic=True), make_run(3, synthetic=True)]}
        with self.assertRaisesRegex(ba.BenchmarkError, "synthetic=false inside a file marked synthetic=true"):
            ba.load_runs_from_data(wrapper, "wrapper")

    def test_refuses_non_homogeneous_groups(self) -> None:
        mixed_fixture = ba.load_runs_from_file(FIXTURES_DIR / "invalid_mixed_env.json")
        with self.assertRaisesRegex(ba.BenchmarkError, "vm and physical_pc"):
            ba.aggregate_runs(mixed_fixture, allow_synthetic=True)

        mismatches = [
            ("version", "0.18.0"),
            ("scenario", "window_open"),
            ("duration_s", 60),
            ("environment", "physical_pc"),
            ("os", "Windows 11 Pro 10.0.26100"),
            ("webview2", "136.0.0.1"),
            ("cpu_arch", "arm64"),
            ("hardware_profile", "Other CPU, 8 logical processors"),
            ("peripherals_connected", True),
        ]
        for field, value in mismatches:
            runs = [make_run(1), make_run(2), make_run(3, **{field: value})]
            with self.assertRaises(ba.BenchmarkError, msg=f"should reject mismatched {field}"):
                ba.aggregate_runs(runs)

        # Omitted vs explicit peripherals_connected must also be rejected.
        runs = [make_run(1), make_run(2), make_run(3)]
        del runs[2]["peripherals_connected"]
        with self.assertRaisesRegex(ba.BenchmarkError, "peripherals_connected"):
            ba.aggregate_runs(runs)

        # Omitted vs explicit cpu_arch must be rejected.
        runs = [make_run(1), make_run(2), make_run(3)]
        del runs[2]["cpu_arch"]
        with self.assertRaisesRegex(ba.BenchmarkError, "cpu_arch"):
            ba.aggregate_runs(runs)

        # Mixing synthetic and real runs must fail even with --allow-synthetic.
        runs = [make_run(1, synthetic=True), make_run(2, synthetic=False), make_run(3, synthetic=False)]
        with self.assertRaisesRegex(ba.BenchmarkError, "mix synthetic and non-synthetic"):
            ba.aggregate_runs(runs, allow_synthetic=True)

    def test_synthetic_requires_opt_in_and_banners_output(self) -> None:
        fixture = str(FIXTURES_DIR / "vm_tray_3runs.json")

        refused = run_cli("aggregate", fixture)
        self.assertNotEqual(refused.returncode, 0)
        self.assertIn("--allow-synthetic", refused.stderr)

        allowed_md = run_cli("aggregate", "--allow-synthetic", "--format", "markdown", fixture)
        self.assertEqual(allowed_md.returncode, 0, allowed_md.stderr)
        self.assertIn("synthetic fixture data", allowed_md.stdout)
        self.assertIn("MUST NOT be published", allowed_md.stdout)
        self.assertNotIn("—", allowed_md.stdout)


class CompareTests(unittest.TestCase):
    def test_homogeneous_cross_version_compare(self) -> None:
        g1 = ba.load_runs_from_file(FIXTURES_DIR / "vm_tray_3runs.json")
        g2 = ba.load_runs_from_file(FIXTURES_DIR / "vm_tray_v018_3runs.json")
        cmp_result = ba.compare_groups([g1, g2], allow_synthetic=True)

        self.assertTrue(cmp_result["synthetic"])
        self.assertEqual(cmp_result["baseline_version"], "0.17.0")
        self.assertEqual(cmp_result["shared"]["environment"], "vm")
        self.assertEqual(cmp_result["shared"]["scenario"], "tray")
        self.assertEqual(len(cmp_result["groups"]), 2)

        delta = cmp_result["groups"][1]["delta_vs_baseline"]
        self.assertAlmostEqual(delta["memory_mb_median"]["abs"], 91.8 - 102.0)
        self.assertAlmostEqual(delta["memory_mb_median"]["pct"], -10.0)
        self.assertAlmostEqual(delta["cpu_pct_one_core_median"]["abs"], 0.4 - 0.5)
        self.assertAlmostEqual(delta["cpu_pct_one_core_median"]["pct"], -20.0)

        md = ba.render_compare_markdown(cmp_result)
        self.assertIn("MUST NOT be published", md)
        self.assertIn("% of one core", md)
        self.assertIn("MB private working set", md)
        self.assertIn("synthetic-fixture", md)
        self.assertIn("0.17.0", md)
        self.assertIn("0.18.0", md)
        self.assertIn("vm", md)
        self.assertNotIn("—", md)

    def test_compare_refuses_mismatches(self) -> None:
        vm_tray = ba.load_runs_from_file(FIXTURES_DIR / "vm_tray_3runs.json")
        vm_window = ba.load_runs_from_file(FIXTURES_DIR / "vm_window_3runs.json")
        pc_tray = ba.load_runs_from_file(FIXTURES_DIR / "physical_pc_tray_3runs.json")

        with self.assertRaisesRegex(ba.BenchmarkError, "at least 2"):
            ba.compare_groups([vm_tray], allow_synthetic=True)

        with self.assertRaisesRegex(ba.BenchmarkError, "vm and physical_pc"):
            ba.compare_groups([vm_tray, pc_tray], allow_synthetic=True)

        with self.assertRaisesRegex(ba.BenchmarkError, "scenario"):
            ba.compare_groups([vm_tray, vm_window], allow_synthetic=True)

        # Mismatched duration, os, webview2, cpu_arch, hardware_profile, peripherals_connected.
        for field, value in (
            ("duration_s", 60),
            ("os", "Windows 11 Pro 10.0.26100"),
            ("webview2", "0.0.0.2-fixture"),
            ("cpu_arch", "arm64"),
            ("hardware_profile", "Other vCPU, 2 logical processors"),
            ("peripherals_connected", True),
        ):
            g2 = [copy.deepcopy(r) for r in ba.load_runs_from_file(FIXTURES_DIR / "vm_tray_v018_3runs.json")]
            for r in g2:
                r[field] = value
            with self.assertRaises(ba.BenchmarkError, msg=f"compare should reject mismatched {field}"):
                ba.compare_groups([vm_tray, g2], allow_synthetic=True)

        # Duplicate version refused.
        dup_ver = [copy.deepcopy(r) for r in ba.load_runs_from_file(FIXTURES_DIR / "vm_tray_v018_3runs.json")]
        for r in dup_ver:
            r["version"] = "0.17.0"
        with self.assertRaisesRegex(ba.BenchmarkError, "duplicate version"):
            ba.compare_groups([vm_tray, dup_ver], allow_synthetic=True)

        # Duplicate run_id across groups refused.
        dup_id = [copy.deepcopy(r) for r in ba.load_runs_from_file(FIXTURES_DIR / "vm_tray_v018_3runs.json")]
        dup_id[0]["run_id"] = vm_tray[0]["run_id"]
        with self.assertRaisesRegex(ba.BenchmarkError, "duplicate run_id"):
            ba.compare_groups([vm_tray, dup_id], allow_synthetic=True)

        # Mixing synthetic and non-synthetic groups refused.
        real = [make_run(10 + i, version="0.18.0") for i in range(3)]
        with self.assertRaisesRegex(ba.BenchmarkError, "mix synthetic and non-synthetic"):
            ba.compare_groups([vm_tray, real], allow_synthetic=True)


class ParseResultsTests(unittest.TestCase):
    SAMPLE_RESULTS = (
        "\ufeffInstaller: PeriHub_0.17.0_x64-setup.exe, 5.2 MB\r\n"
        "System: Microsoft Windows Server 2025 Datacenter 10.0.26100, AMD EPYC 7763 64-Core Processor, 4 logical processors, WebView2 135.0.3179.98\r\n"
        "Installed: C:\\Users\\runneradmin\\AppData\\Local\\PeriHub\\perihub.exe, 18.4 MB\r\n"
        "In the tray (window closed): 6 processes (1 perihub, 5 msedgewebview2), memory 94 MB (private working set; perihub.exe alone 14 MB), CPU 0.12% of one core over 120 s (perihub.exe alone 0.03%, WebView2 0.09%)\r\n"
        "Window open: 7 processes (1 perihub, 6 msedgewebview2), memory 128 MB (private working set; perihub.exe alone 18 MB), CPU 0.45% of one core over 120 s (perihub.exe alone 0.08%, WebView2 0.37%)\r\n"
    )

    def test_parses_sample_results_txt_cleanly(self) -> None:
        runs = ba.parse_results_txt(
            self.SAMPLE_RESULTS,
            run_id_prefix="gh-1001",
            version="0.17.0",
            environment="vm",
            source="github-actions://example/run/1001",
            cpu_arch="x86_64",
            peripherals_connected=False,
        )
        self.assertEqual(len(runs), 2)
        tray, window = runs
        self.assertEqual(tray["run_id"], "gh-1001-tray")
        self.assertEqual(tray["scenario"], "tray")
        self.assertEqual(tray["memory_mb"], 94.0)
        self.assertEqual(tray["memory_unit"], ba.MEMORY_UNIT)
        self.assertEqual(tray["cpu_pct_one_core"], 0.12)
        self.assertEqual(tray["cpu_unit"], ba.CPU_UNIT)
        self.assertEqual(tray["duration_s"], 120.0)
        self.assertEqual(tray["os"], "Microsoft Windows Server 2025 Datacenter 10.0.26100")
        self.assertEqual(tray["webview2"], "135.0.3179.98")
        self.assertEqual(tray["hardware_profile"], "AMD EPYC 7763 64-Core Processor, 4 logical processors")
        self.assertEqual(tray["cpu_arch"], "x86_64")
        self.assertEqual(tray["installer_mb"], 5.2)
        self.assertEqual(tray["installed_mb"], 18.4)
        self.assertFalse(tray["peripherals_connected"])
        self.assertFalse(tray["synthetic"])

        self.assertEqual(window["run_id"], "gh-1001-window_open")
        self.assertEqual(window["scenario"], "window_open")
        self.assertEqual(window["memory_mb"], 128.0)
        self.assertEqual(window["cpu_pct_one_core"], 0.45)

    def test_rejects_malformed_or_missing_system_results(self) -> None:
        with self.assertRaisesRegex(ba.BenchmarkError, "missing required 'System:'"):
            ba.parse_results_txt(
                "Installer: PeriHub_0.17.0_x64-setup.exe, 5.2 MB\n",
                run_id_prefix="gh-1",
                version="0.17.0",
                environment="vm",
                source="local",
            )

        with self.assertRaisesRegex(ba.BenchmarkError, "malformed measurement line"):
            ba.parse_results_txt(
                "System: Win 10.0.1, CPU X, 4 logical processors, WebView2 1.0\n"
                "Window open: garbage\n",
                run_id_prefix="gh-1",
                version="0.17.0",
                environment="vm",
                source="local",
            )

        bad_neg = self.SAMPLE_RESULTS.replace("memory 94 MB", "memory -5 MB")
        with self.assertRaises(ba.BenchmarkError):
            ba.parse_results_txt(
                bad_neg,
                run_id_prefix="gh-1",
                version="0.17.0",
                environment="vm",
                source="local",
            )

    def test_cli_parse_and_aggregate_markdown_output(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            tmp_path = Path(tmp)
            res_files = []
            for idx in range(1, 4):
                p = tmp_path / f"results_{idx}.txt"
                p.write_text(self.SAMPLE_RESULTS, encoding="utf-8")
                out = tmp_path / f"parsed_{idx}.json"
                proc = run_cli(
                    "parse-results",
                    str(p),
                    "--run-id",
                    f"run-{idx}",
                    "--version",
                    "0.17.0",
                    "--environment",
                    "vm",
                    "--source",
                    f"local://results_{idx}.txt",
                    "--cpu-arch",
                    "x86_64",
                    "--peripherals-connected",
                    "false",
                    "--output",
                    str(out),
                )
                self.assertEqual(proc.returncode, 0, proc.stderr)
                parsed = json.loads(out.read_text(encoding="utf-8"))
                tray_only = tmp_path / f"tray_{idx}.json"
                tray_only.write_text(json.dumps([parsed["runs"][0]]), encoding="utf-8")
                res_files.append(str(tray_only))

            json_out = tmp_path / "summary.json"
            md_out = tmp_path / "summary.md"
            agg_proc = run_cli(
                "aggregate",
                *res_files,
                "--format",
                "markdown",
                "--json-out",
                str(json_out),
                "--md-out",
                str(md_out),
            )
            self.assertEqual(agg_proc.returncode, 0, agg_proc.stderr)
            md = agg_proc.stdout
            self.assertNotIn("synthetic fixture data", md)
            self.assertIn("MB private working set", md)
            self.assertIn("% of one core", md)
            self.assertIn("Median", md)
            self.assertIn("Range (min-max)", md)
            self.assertIn("vm", md)
            self.assertIn("0.17.0", md)
            self.assertIn("120 s", md)
            self.assertIn("local://results_1.txt", md)
            self.assertNotIn("—", md)
            self.assertTrue(json_out.exists())
            self.assertTrue(md_out.exists())


class MarkdownSanityTests(unittest.TestCase):
    def test_aggregate_markdown_contains_required_metadata_and_units(self) -> None:
        runs = ba.load_runs_from_file(FIXTURES_DIR / "physical_pc_tray_3runs.json")
        summary = ba.aggregate_runs(runs, allow_synthetic=True)
        md = ba.render_aggregate_markdown(summary)
        for token in (
            "MUST NOT be published",
            "0.17.0",
            "tray",
            "physical_pc",
            "120 s",
            "Sample count (n): 3",
            "Peripherals connected: `true`",
            "synthetic-fixture",
            "MB private working set",
            "% of one core",
            "112.00",
            "110.00 - 116.00",
            "0.30",
            "0.20 - 0.40",
        ):
            self.assertIn(token, md)
        self.assertNotIn("—", md)

    def test_cli_compare_refuses_mixed_env_and_succeeds_same_env(self) -> None:
        bad = run_cli(
            "compare",
            "--allow-synthetic",
            str(FIXTURES_DIR / "vm_tray_3runs.json"),
            str(FIXTURES_DIR / "physical_pc_tray_3runs.json"),
        )
        self.assertNotEqual(bad.returncode, 0)
        self.assertIn("vm and physical_pc", bad.stderr)

        good = run_cli(
            "compare",
            "--allow-synthetic",
            "--format",
            "json",
            str(FIXTURES_DIR / "vm_tray_3runs.json"),
            str(FIXTURES_DIR / "vm_tray_v018_3runs.json"),
        )
        self.assertEqual(good.returncode, 0, good.stderr)
        payload = json.loads(good.stdout)
        self.assertTrue(payload["synthetic"])
        self.assertEqual(payload["baseline_version"], "0.17.0")


if __name__ == "__main__":
    unittest.main()
