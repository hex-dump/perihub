"""Tests for .github/workflows/*.yml and tools/check.sh contracts.

Uses only the Python standard library (no PyYAML) so it runs under:
    python3 -I -m unittest discover -s tools -p "test_*.py"
"""

from __future__ import annotations

import re
import shlex
import unittest
from dataclasses import dataclass, field
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
WORKFLOWS_DIR = ROOT / ".github" / "workflows"
ACTIONS_DIR = ROOT / ".github" / "actions"
TOOLS_DIR = ROOT / "tools"
CHECK_SH = TOOLS_DIR / "check.sh"

PERM_RANK = {"none": 0, "read": 1, "write": 2}

GENERATED_OUTPUTS = [
    "README.md",
    "docs/devices.md",
    "site/index.html",
    "site/devices.json",
    "site/catalog-index.json",
    "app/src/lib/devices.generated.json",
    "app/preview/catalog.generated.ts",
    "packaging/linux/70-perihub.rules",
    "packaging/linux/io.github.hex_dump.perihub.metainfo.xml",
]


def _strip_comment(line: str) -> str:
    """Strip an unquoted trailing YAML comment."""
    in_single = False
    in_double = False
    for i, ch in enumerate(line):
        if ch == "'" and not in_double:
            in_single = not in_single
        elif ch == '"' and not in_single:
            in_double = not in_double
        elif ch == "#" and not in_single and not in_double:
            if i == 0 or line[i - 1].isspace():
                return line[:i].rstrip()
    return line.rstrip()


def _unquote(val: str) -> str:
    val = val.strip()
    if len(val) >= 2 and val[0] == val[-1] and val[0] in ("'", '"'):
        return val[1:-1]
    return val


@dataclass
class JobSpec:
    job_id: str
    name: str | None = None
    runs_on: str | None = None
    uses: str | None = None
    timeout_minutes: int | None = None
    permissions: dict[str, str] | None = None
    with_args: dict[str, str] = field(default_factory=dict)
    secrets: dict[str, str] | str | None = None
    has_concurrency: bool = False
    raw_lines: list[str] = field(default_factory=list)


@dataclass
class WorkflowSpec:
    filename: str
    text: str
    triggers: dict[str, list[str]] = field(default_factory=dict)
    permissions: dict[str, str] | None = None
    has_concurrency: bool = False
    jobs: dict[str, JobSpec] = field(default_factory=dict)
    workflow_call_inputs: dict[str, bool] = field(default_factory=dict)  # name -> required
    workflow_call_secrets: dict[str, bool] = field(default_factory=dict)  # name -> required
    workflow_dispatch_inputs: set[str] = field(default_factory=set)

    def effective_callee_permissions(self) -> dict[str, str]:
        """Maximum permission level requested by top-level or any job in this workflow."""
        needed: dict[str, str] = {}
        sources = []
        if self.permissions:
            sources.append(self.permissions)
        for job in self.jobs.values():
            if job.permissions:
                sources.append(job.permissions)
        for perm_map in sources:
            for scope, level in perm_map.items():
                cur = needed.get(scope, "none")
                if PERM_RANK.get(level, -1) > PERM_RANK.get(cur, -1):
                    needed[scope] = level
        return needed


def _parse_block_map(lines: list[str], indent: int) -> dict[str, str]:
    """Parse a flat `key: value` YAML mapping at exact `indent`."""
    result: dict[str, str] = {}
    prefix = " " * indent
    for raw in lines:
        cleaned = _strip_comment(raw)
        if not cleaned.strip():
            continue
        if not cleaned.startswith(prefix) or cleaned[indent : indent + 1] == " ":
            continue
        part = cleaned[indent:]
        if ":" not in part:
            continue
        k, v = part.split(":", 1)
        result[k.strip()] = _unquote(v)
    return result


def _parse_trigger_inputs(lines: list[str], section: str) -> dict[str, bool]:
    """Parse `inputs:` or `secrets:` under `workflow_call:` or `workflow_dispatch:`.

    Returns `{name: is_required}`.
    """
    result: dict[str, bool] = {}
    in_section = False
    cur_name: str | None = None
    for raw in lines:
        cleaned = _strip_comment(raw)
        if not cleaned.strip():
            continue
        lead = len(cleaned) - len(cleaned.lstrip(" "))
        stripped = cleaned.strip()
        if lead == 4:
            in_section = stripped == f"{section}:"
            cur_name = None
            continue
        if not in_section:
            continue
        if lead == 6 and stripped.endswith(":"):
            cur_name = stripped[:-1].strip()
            result[cur_name] = False
        elif lead == 8 and cur_name is not None and stripped.startswith("required:"):
            val = _unquote(stripped.split(":", 1)[1]).lower()
            result[cur_name] = val == "true"
    return result


def parse_workflow(filename: str, text: str) -> WorkflowSpec:
    """Parse top-level triggers, permissions, concurrency, and jobs of a GitHub Actions workflow."""
    spec = WorkflowSpec(filename=filename, text=text)
    lines = text.splitlines()

    # Split into top-level sections by 0-indent keys (skipping block scalars).
    sections: dict[str, list[str]] = {}
    cur_key: str | None = None
    cur_lines: list[str] = []
    for raw in lines:
        cleaned = _strip_comment(raw)
        if cleaned and not cleaned[0].isspace() and ":" in cleaned:
            if cur_key is not None:
                sections[cur_key] = cur_lines
            key, rest = cleaned.split(":", 1)
            cur_key = _unquote(key.strip())
            cur_lines = [rest.strip()]
        elif cur_key is not None:
            cur_lines.append(raw)
    if cur_key is not None:
        sections[cur_key] = cur_lines

    # Top-level concurrency
    if "concurrency" in sections:
        spec.has_concurrency = True

    # Top-level permissions
    if "permissions" in sections:
        header = sections["permissions"][0]
        if header == "{}":
            spec.permissions = {}
        elif header in ("read-all", "write-all"):
            spec.permissions = {"*": header}
        else:
            spec.permissions = _parse_block_map(sections["permissions"][1:], indent=2)

    # Top-level `on:` triggers
    if "on" in sections:
        on_lines = sections["on"][1:]
        cur_trig: str | None = None
        trig_lines: list[str] = []
        for raw in on_lines:
            cleaned = _strip_comment(raw)
            if not cleaned.strip():
                continue
            lead = len(cleaned) - len(cleaned.lstrip(" "))
            if lead == 2 and ":" in cleaned:
                if cur_trig is not None:
                    spec.triggers[cur_trig] = trig_lines
                cur_trig = cleaned.strip().split(":", 1)[0].strip()
                trig_lines = []
            elif cur_trig is not None:
                trig_lines.append(raw)
        if cur_trig is not None:
            spec.triggers[cur_trig] = trig_lines

        if "workflow_call" in spec.triggers:
            wc = spec.triggers["workflow_call"]
            spec.workflow_call_inputs = _parse_trigger_inputs(wc, "inputs")
            spec.workflow_call_secrets = _parse_trigger_inputs(wc, "secrets")
        if "workflow_dispatch" in spec.triggers:
            wd = spec.triggers["workflow_dispatch"]
            spec.workflow_dispatch_inputs = set(_parse_trigger_inputs(wd, "inputs").keys())

    # Top-level `jobs:`
    if "jobs" in sections:
        job_lines = sections["jobs"][1:]
        cur_job_id: str | None = None
        cur_job_raw: list[str] = []
        job_blocks: list[tuple[str, list[str]]] = []
        for raw in job_lines:
            cleaned = _strip_comment(raw)
            if cleaned.strip():
                lead = len(cleaned) - len(cleaned.lstrip(" "))
                if lead == 2 and cleaned.strip().endswith(":"):
                    if cur_job_id is not None:
                        job_blocks.append((cur_job_id, cur_job_raw))
                    cur_job_id = cleaned.strip()[:-1].strip()
                    cur_job_raw = []
                    continue
            if cur_job_id is not None:
                cur_job_raw.append(raw)
        if cur_job_id is not None:
            job_blocks.append((cur_job_id, cur_job_raw))

        for job_id, raw_block in job_blocks:
            job = JobSpec(job_id=job_id, raw_lines=raw_block)
            # Split job keys at indent 4
            j_sections: dict[str, list[str]] = {}
            jk: str | None = None
            jlines: list[str] = []
            for raw in raw_block:
                cleaned = _strip_comment(raw)
                if cleaned.strip():
                    lead = len(cleaned) - len(cleaned.lstrip(" "))
                    if lead == 4 and ":" in cleaned:
                        if jk is not None:
                            j_sections[jk] = jlines
                        k, v = cleaned.strip().split(":", 1)
                        jk = k.strip()
                        jlines = [v.strip()]
                        continue
                if jk is not None:
                    jlines.append(raw)
            if jk is not None:
                j_sections[jk] = jlines

            if "name" in j_sections:
                job.name = _unquote(j_sections["name"][0])
            if "runs-on" in j_sections:
                job.runs_on = _unquote(j_sections["runs-on"][0])
            if "uses" in j_sections:
                job.uses = _unquote(j_sections["uses"][0])
            if "timeout-minutes" in j_sections:
                job.timeout_minutes = int(_unquote(j_sections["timeout-minutes"][0]))
            if "concurrency" in j_sections:
                job.has_concurrency = True
            if "permissions" in j_sections:
                header = j_sections["permissions"][0]
                if header == "{}":
                    job.permissions = {}
                else:
                    job.permissions = _parse_block_map(j_sections["permissions"][1:], indent=6)
            if "with" in j_sections:
                job.with_args = _parse_block_map(j_sections["with"][1:], indent=6)
            if "secrets" in j_sections:
                header = j_sections["secrets"][0]
                if header == "inherit":
                    job.secrets = "inherit"
                else:
                    job.secrets = _parse_block_map(j_sections["secrets"][1:], indent=6)

            spec.jobs[job_id] = job

    return spec


def load_all_workflows() -> dict[str, WorkflowSpec]:
    workflows: dict[str, WorkflowSpec] = {}
    for path in sorted(WORKFLOWS_DIR.glob("*.yml")):
        workflows[path.name] = parse_workflow(path.name, path.read_text(encoding="utf-8"))
    return workflows


def check_workflow_call_contract(
    caller: WorkflowSpec,
    job: JobSpec,
    callee: WorkflowSpec,
) -> list[str]:
    """Validate a single `uses: ./.github/workflows/<callee>` call. Returns error messages."""
    errors: list[str] = []
    label = f"{caller.filename}:{job.job_id} -> {callee.filename}"

    if "workflow_call" not in callee.triggers:
        errors.append(f"{label}: callee does not declare `workflow_call:`")
        return errors

    # Caller effective permissions: job-level overrides workflow-level if specified.
    caller_perms = job.permissions if job.permissions is not None else (caller.permissions or {})
    callee_perms = callee.effective_callee_permissions()

    for scope, needed_level in sorted(callee_perms.items()):
        if needed_level == "none":
            continue
        if "*" in caller_perms:
            granted = "write" if caller_perms["*"] == "write-all" else "read"
        else:
            granted = caller_perms.get(scope, "none")
        if PERM_RANK.get(granted, 0) < PERM_RANK.get(needed_level, 0):
            errors.append(
                f"{label}: callee requires permission `{scope}: {needed_level}`, "
                f"but caller only grants `{scope}: {granted}`"
            )

    for inp_name, is_required in sorted(callee.workflow_call_inputs.items()):
        if is_required and inp_name not in job.with_args:
            errors.append(f"{label}: missing required input `{inp_name}`")

    for sec_name, is_required in sorted(callee.workflow_call_secrets.items()):
        if not is_required:
            continue
        if job.secrets == "inherit":
            continue
        if not isinstance(job.secrets, dict) or sec_name not in job.secrets:
            errors.append(f"{label}: missing required secret `{sec_name}`")

    return errors


def _extract_ci_filter_regex(ci_text: str, output_name: str) -> re.Pattern[str]:
    """Extract the `grep -qE '...'` regex for `rust` or `generated` from ci.yml."""
    pattern = re.compile(
        r"grep -qE '([^']+)'[^\n]*\n\s*echo \"" + re.escape(output_name) + r"=true\""
    )
    m = pattern.search(ci_text)
    if not m:
        raise AssertionError(f"Could not find grep -qE regex for `{output_name}` in ci.yml")
    return re.compile(m.group(1))


def _extract_check_sh_regex(check_text: str, var_name: str) -> re.Pattern[str]:
    """Extract the `grep -E '...'` regex for `run_rust` or `run_generated` from tools/check.sh."""
    pattern = re.compile(
        r"grep -E '([^']+)' > /dev/null \|\| " + re.escape(var_name) + r"=0"
    )
    m = pattern.search(check_text)
    if not m:
        raise AssertionError(f"Could not find grep -E regex for `{var_name}` in tools/check.sh")
    return re.compile(m.group(1))


def _extract_gh_workflow_runs(text: str) -> list[tuple[str, list[str]]]:
    """Extract `(workflow_file, [field_names])` from non-comment `gh workflow run ...` commands."""
    # Join backslash-continued lines first so multi-line `gh workflow run` commands stay intact.
    logical_lines: list[str] = []
    buf = ""
    for raw in text.splitlines():
        stripped = raw.strip()
        if not buf and stripped.startswith("#"):
            continue
        if stripped.endswith("\\"):
            buf += stripped[:-1] + " "
        else:
            logical_lines.append(buf + stripped)
            buf = ""
    if buf:
        logical_lines.append(buf)

    results: list[tuple[str, list[str]]] = []
    cmd_re = re.compile(r"\bgh\s+workflow\s+run\s+([A-Za-z0-9_.-]+\.yml)\b(.*)")
    for line in logical_lines:
        m = cmd_re.search(line)
        if not m:
            continue
        wf_name = m.group(1)
        rest = m.group(2)
        # Stop at shell command separators.
        rest = re.split(r"&&|\|\||;|\|", rest, maxsplit=1)[0]
        fields: list[str] = []
        try:
            tokens = shlex.split(rest)
        except ValueError:
            tokens = rest.split()
        i = 0
        while i < len(tokens):
            tok = tokens[i]
            if tok in ("-f", "-F", "--raw-field", "--field") and i + 1 < len(tokens):
                kv = tokens[i + 1]
                if "=" in kv:
                    fields.append(kv.split("=", 1)[0])
                i += 2
                continue
            for prefix in ("-f", "-F", "--raw-field=", "--field="):
                if tok.startswith(prefix) and len(tok) > len(prefix) and "=" in tok[len(prefix) :]:
                    fields.append(tok[len(prefix) :].split("=", 1)[0])
                    break
            i += 1
        results.append((wf_name, fields))
    return results


class TestCiAndCheckShFilters(unittest.TestCase):
    @classmethod
    def setUpClass(cls) -> None:
        cls.ci_text = (WORKFLOWS_DIR / "ci.yml").read_text(encoding="utf-8")
        cls.ci_spec = parse_workflow("ci.yml", cls.ci_text)
        cls.check_text = CHECK_SH.read_text(encoding="utf-8")
        cls.ci_rust_re = _extract_ci_filter_regex(cls.ci_text, "rust")
        cls.ci_gen_re = _extract_ci_filter_regex(cls.ci_text, "generated")
        cls.sh_rust_re = _extract_check_sh_regex(cls.check_text, "run_rust")
        cls.sh_gen_re = _extract_check_sh_regex(cls.check_text, "run_generated")

    def test_generated_outputs_trigger_generated_filter_in_ci_and_check_sh(self) -> None:
        for path in GENERATED_OUTPUTS:
            with self.subTest(path=path):
                self.assertIsNotNone(
                    self.ci_gen_re.search(path),
                    f"ci.yml generated filter missed isolated change to {path}",
                )
                self.assertIsNotNone(
                    self.sh_gen_re.search(path),
                    f"tools/check.sh run_generated filter missed isolated change to {path}",
                )

    def test_generated_sources_trigger_generated_filter(self) -> None:
        sources = [
            "Cargo.toml",
            "Cargo.lock",
            "crates/perihub-core/src/lib.rs",
            "crates/xtask/src/main.rs",
            ".github/workflows/ci.yml",
        ]
        for path in sources:
            with self.subTest(path=path):
                self.assertIsNotNone(self.ci_gen_re.search(path))
                self.assertIsNotNone(self.sh_gen_re.search(path))

    def test_a_change_to_the_shared_action_runs_the_rust_suite(self) -> None:
        path = ".github/actions/linux-packages/action.yml"
        self.assertIsNotNone(self.ci_rust_re.search(path))
        self.assertIsNotNone(self.sh_rust_re.search(path))

    def test_docs_and_site_generated_outputs_do_not_trigger_full_rust_suite(self) -> None:
        non_rust_generated = [
            "README.md",
            "docs/devices.md",
            "site/index.html",
            "site/devices.json",
            "site/catalog-index.json",
            "app/src/lib/devices.generated.json",
            "app/preview/catalog.generated.ts",
        ]
        for path in non_rust_generated:
            with self.subTest(path=path):
                self.assertIsNone(
                    self.ci_rust_re.search(path),
                    f"ci.yml rust filter should not run full workspace suite for {path}",
                )
                self.assertIsNone(
                    self.sh_rust_re.search(path),
                    f"tools/check.sh run_rust filter should not run full workspace suite for {path}",
                )

    def test_unrelated_files_skip_both_rust_and_generated(self) -> None:
        unrelated = [
            "CONTRIBUTING.md",
            "SECURITY.md",
            "tools/remind.py",
            "docs/screenshots/main.png",
        ]
        for path in unrelated:
            with self.subTest(path=path):
                self.assertIsNone(self.ci_gen_re.search(path))
                self.assertIsNone(self.sh_gen_re.search(path))
                self.assertIsNone(self.ci_rust_re.search(path))
                self.assertIsNone(self.sh_rust_re.search(path))

    def test_ci_required_job_names_unchanged(self) -> None:
        self.assertEqual(self.ci_spec.jobs["licenses"].name, "Licenses and advisories")
        self.assertEqual(self.ci_spec.jobs["site"].name, "Website builds")
        self.assertEqual(self.ci_spec.jobs["test"].name, "Test (${{ matrix.os }})")
        # Two required checks, "Test (ubuntu-22.04)" and "Test (windows-latest)", stand for the jobs that do the work.
        gate = self.ci_text[self.ci_text.index("\n  test:\n") :]
        self.assertIn("os: [ubuntu-22.04, windows-latest]", gate)
        self.assertIn("needs: [frontend, rust]", gate)
        self.assertIn("if: always()", gate)
        self.assertIn('[ "$FRONTEND" = success ] && [ "$RUST" = success ]', gate)

    def test_ci_runs_xtask_check_and_always_has_rust_on_linux(self) -> None:
        self.assertIn('echo "generated=true" >> "$GITHUB_OUTPUT"', self.ci_text)
        self.assertIn("name: Generated files (xtask check)", self.ci_text)
        self.assertIn("run: cargo xtask check", self.ci_text)
        self.assertRegex(
            self.ci_text,
            r"name: System dependencies \(Linux\)\n\s+if: runner\.os == 'Linux'\n",
        )
        self.assertRegex(
            self.ci_text,
            r"dtolnay/rust-toolchain@[0-9a-f]{40}[^\n]*\n\s+if: runner\.os == 'Linux' \|\|",
        )
        self.assertRegex(
            self.ci_text,
            r"Swatinem/rust-cache@[0-9a-f]{40}[^\n]*\n\s+if: runner\.os == 'Linux' \|\|",
        )

    def test_check_sh_runs_xtask_check_when_run_generated(self) -> None:
        self.assertIn('if [ "$run_rust" -eq 1 ] || [ "$run_generated" -eq 1 ]; then', self.check_text)
        self.assertIn('step "cargo xtask check" cargo xtask check', self.check_text)


class TestReusableWorkflowContracts(unittest.TestCase):
    @classmethod
    def setUpClass(cls) -> None:
        cls.workflows = load_all_workflows()

    def test_all_local_workflow_calls_satisfy_contracts(self) -> None:
        calls_checked = 0
        all_errors: list[str] = []
        for wf in self.workflows.values():
            for job in wf.jobs.values():
                if not job.uses or not job.uses.startswith("./.github/workflows/"):
                    continue
                callee_name = job.uses.removeprefix("./.github/workflows/")
                self.assertIn(
                    callee_name,
                    self.workflows,
                    f"{wf.filename}:{job.job_id} calls missing workflow {callee_name}",
                )
                calls_checked += 1
                all_errors.extend(
                    check_workflow_call_contract(wf, job, self.workflows[callee_name])
                )
        # Verify we actually checked the known calls (triage->confirm, triage->auto-add, release->msix).
        self.assertGreaterEqual(calls_checked, 3)
        self.assertEqual(all_errors, [], "\n".join(all_errors))

    def test_regression_333_triage_confirm_permissions(self) -> None:
        triage = self.workflows["triage.yml"]
        confirm = self.workflows["confirm.yml"]
        confirm_job = triage.jobs["confirm"]
        self.assertEqual(confirm_job.uses, "./.github/workflows/confirm.yml")
        self.assertEqual(
            confirm_job.permissions,
            {
                "contents": "write",
                "pull-requests": "write",
                "issues": "write",
                "actions": "write",
            },
        )
        self.assertEqual(check_workflow_call_contract(triage, confirm_job, confirm), [])

    def test_regression_333_negative_missing_actions_write_fails(self) -> None:
        triage_text = (WORKFLOWS_DIR / "triage.yml").read_text(encoding="utf-8")
        broken_text = re.sub(r"^\s*actions:\s*write.*$", "", triage_text, count=1, flags=re.M)
        self.assertNotEqual(triage_text, broken_text)
        broken_triage = parse_workflow("triage.yml", broken_text)
        errors = check_workflow_call_contract(
            broken_triage,
            broken_triage.jobs["confirm"],
            self.workflows["confirm.yml"],
        )
        self.assertTrue(
            any("actions: write" in e for e in errors),
            f"Expected contract failure for missing `actions: write`, got: {errors}",
        )

    def test_release_msix_workflow_call_contract(self) -> None:
        release = self.workflows["release.yml"]
        msix = self.workflows["msix.yml"]
        msix_job = release.jobs["msix"]
        self.assertEqual(msix_job.uses, "./.github/workflows/msix.yml")
        self.assertEqual(check_workflow_call_contract(release, msix_job, msix), [])


class TestWorkflowDispatchContracts(unittest.TestCase):
    @classmethod
    def setUpClass(cls) -> None:
        cls.workflows = load_all_workflows()

    def test_all_gh_workflow_run_calls_match_targets(self) -> None:
        sources = (
            sorted(WORKFLOWS_DIR.glob("*.yml"))
            + sorted(TOOLS_DIR.glob("*.sh"))
            + sorted(TOOLS_DIR.glob("*.py"))
        )
        found = 0
        for path in sources:
            if path.name == "test_workflows.py":
                continue
            text = path.read_text(encoding="utf-8")
            for wf_name, fields in _extract_gh_workflow_runs(text):
                found += 1
                with self.subTest(source=path.name, target=wf_name, fields=fields):
                    self.assertIn(wf_name, self.workflows, f"{path.name} dispatches unknown {wf_name}")
                    target = self.workflows[wf_name]
                    self.assertIn(
                        "workflow_dispatch",
                        target.triggers,
                        f"{path.name} dispatches {wf_name}, which lacks `workflow_dispatch:`",
                    )
                    for field_name in fields:
                        self.assertIn(
                            field_name,
                            target.workflow_dispatch_inputs,
                            f"{path.name} passes `-f {field_name}=...` to {wf_name}, "
                            f"which only declares inputs {sorted(target.workflow_dispatch_inputs)}",
                        )
        self.assertGreaterEqual(found, 6)

    def test_dispatch_extractor_parses_fields(self) -> None:
        sample = 'gh workflow run confirm.yml --repo "$R" -f issue=123 --raw-field branch=test/foo\n'
        parsed = _extract_gh_workflow_runs(sample)
        self.assertEqual(parsed, [("confirm.yml", ["issue", "branch"])])


class TestWorkflowSafetyAndIdempotency(unittest.TestCase):
    @classmethod
    def setUpClass(cls) -> None:
        cls.workflows = load_all_workflows()

    def test_all_external_uses_are_40_char_sha_pinned(self) -> None:
        sha_re = re.compile(r"^[A-Za-z0-9_.-]+/[A-Za-z0-9_.-]+(?:/[A-Za-z0-9_.-]+)*@[0-9a-f]{40}$")
        unpinned: list[str] = []
        actions = sorted(ACTIONS_DIR.glob("*/action.yml"))
        self.assertTrue(actions)
        texts = {wf.filename: wf.text for wf in self.workflows.values()}
        texts.update({str(p.relative_to(ROOT)): p.read_text(encoding="utf-8") for p in actions})
        for filename, text in texts.items():
            for lineno, raw in enumerate(text.splitlines(), 1):
                cleaned = _strip_comment(raw)
                m = re.search(r"\buses:\s*([^\s]+)", cleaned)
                if not m:
                    continue
                ref = _unquote(m.group(1))
                if ref.startswith("./"):
                    continue
                if not sha_re.match(ref):
                    unpinned.append(f"{filename}:{lineno}: {ref}")
        self.assertEqual(unpinned, [], "Unpinned actions found:\n" + "\n".join(unpinned))

    def test_caches_stay_within_the_repository_s_10_gb(self) -> None:
        """54 copies of the same apt packages, one per run, once filled the quota and pushed the Rust caches out."""
        texts = {wf.filename: wf.text for wf in self.workflows.values()}
        texts.update({p.parent.name: p.read_text(encoding="utf-8") for p in ACTIONS_DIR.glob("*/action.yml")})
        for name, text in texts.items():
            with self.subTest(file=name):
                self.assertNotRegex(text, r"key:[^\n]*github\.run_id", "a cache per run is never read again")
                for step in re.split(r"\n\s+- ", text):
                    if "uses: Swatinem/rust-cache@" in step or step.startswith("uses: Swatinem/rust-cache@"):
                        self.assertRegex(step, r"save-if: \$\{\{ github\.ref == 'refs/heads/main'|refs/heads/store/")
        self.assertNotIn("Swatinem/rust-cache", self.workflows["release.yml"].text)

    def test_main_builds_test_apps_only_to_make_a_missing_cache(self) -> None:
        text = self.workflows["test-build.yml"].text
        need = "if: github.ref != 'refs/heads/main' || steps.cache.outputs.cache-hit != 'true'"
        self.assertEqual(text.count("lookup-only: ${{ github.ref == 'refs/heads/main' }}"), 2)
        for step in ("Build the installer", "Build the AppImage and the .deb"):
            self.assertRegex(text, r"- name: " + re.escape(step) + r"\n\s+" + re.escape(need))

    def test_every_non_caller_job_has_timeout_and_callers_do_not(self) -> None:
        self.assertEqual(len(self.workflows), 27)
        missing: list[str] = []
        invalid_on_caller: list[str] = []
        for wf in self.workflows.values():
            for job_id, job in wf.jobs.items():
                is_caller = bool(job.uses and job.uses.startswith("./.github/workflows/"))
                if is_caller:
                    if job.timeout_minutes is not None:
                        invalid_on_caller.append(f"{wf.filename}:{job_id}")
                else:
                    if job.timeout_minutes is None or job.timeout_minutes <= 0:
                        missing.append(f"{wf.filename}:{job_id}")
        self.assertEqual(
            invalid_on_caller,
            [],
            "GitHub Actions rejects timeout-minutes on reusable-workflow caller jobs: "
            + ", ".join(invalid_on_caller),
        )
        self.assertEqual(
            missing,
            [],
            "Jobs missing timeout-minutes: " + ", ".join(missing),
        )

    def test_concurrency_blocks_on_push_pr_board_and_mutation_workflows(self) -> None:
        expected_concurrent = [
            "ci.yml",
            "codeql.yml",
            "pages.yml",
            "test-build.yml",
            "status-board.yml",
            "refresh-confirm-prs.yml",
            "refresh-test-branches.yml",
            "clean-test-branches.yml",
            "aur.yml",
            "screenshots.yml",
            "winget.yml",
            "confirm.yml",
            "auto-add.yml",
            "report-index.yml",
        ]
        for wf_name in expected_concurrent:
            with self.subTest(workflow=wf_name):
                wf = self.workflows[wf_name]
                has_any = wf.has_concurrency or any(j.has_concurrency for j in wf.jobs.values())
                self.assertTrue(has_any, f"{wf_name} is missing a concurrency block")

    def test_links_workflow_checks_site_subdirectories(self) -> None:
        links_text = self.workflows["links.yml"].text
        self.assertIn("'_site/**/*.html'", links_text)
        self.assertNotIn("'_site/*.html'", links_text)
        self.assertIn("--exclude '/issues/new'", links_text)
        self.assertIn("origin assets", links_text)

    def test_pages_screenshots_winget_release_contracts(self) -> None:
        pages = self.workflows["pages.yml"]
        self.assertIn("fetch-depth: 0", pages.text)
        self.assertIn("PERIHUB_REQUIRE_WEBP=1", pages.text)
        self.assertIn("node --test tools/test_site_js.mjs", pages.text)
        self.assertEqual(pages.permissions, {"contents": "read"})
        self.assertEqual(
            pages.jobs["deploy"].permissions,
            {"contents": "read", "pages": "write", "id-token": "write"},
        )

        ci = self.workflows["ci.yml"]
        self.assertIn("node --test tools/test_site_js.mjs", ci.text)

        shots = self.workflows["screenshots.yml"]
        self.assertEqual(shots.permissions, {})
        self.assertIn("git push origin assets", shots.text)
        self.assertNotIn("git push origin main", shots.text)

        winget = self.workflows["winget.yml"]
        self.assertEqual(winget.permissions, {})
        self.assertRegex(winget.text, r"KOMAC_SHA256:\s*[0-9a-f]{64}")
        self.assertIn("default: true", winget.text)
        self.assertIn("--dry-run", winget.text)
        self.assertIn("!github.event.release.prerelease && !github.event.release.draft", winget.text)
        self.assertIn("WINGET_TOKEN", winget.text)

        release = self.workflows["release.yml"]
        self.assertEqual(release.permissions, {})
        self.assertEqual(release.jobs["build"].permissions, {"contents": "read"})
        self.assertEqual(release.jobs["flatpak"].permissions, {"contents": "read"})
        self.assertIn("environment: release", release.text)
        self.assertIn("python3 tools/release.py check", release.text)
        self.assertIn("actions/attest-build-provenance@", release.text)

    def test_moderate_workflow_safety_and_permissions(self) -> None:
        wf = self.workflows["moderate.yml"]
        self.assertEqual(
            wf.permissions,
            {
                "issues": "write",
                "pull-requests": "write",
                "contents": "read",
            },
        )
        self.assertEqual(set(wf.triggers.keys()), {"issue_comment", "issues"})
        # Never interpolate untrusted event text into shell commands.
        for forbidden in (
            "github.event.comment.body",
            "github.event.issue.body",
            "github.event.issue.title",
        ):
            self.assertNotIn(forbidden, wf.text)
        # Must skip bots and trusted roles on both triggers.
        for expected in ("OWNER", "MEMBER", "COLLABORATOR", "'Bot'", "[bot]"):
            self.assertIn(expected, wf.text)
        self.assertIn('python3 tools/moderate.py "$GITHUB_EVENT_PATH" --apply', wf.text)

    def test_triage_and_confirm_issue_comment_safety_and_summary(self) -> None:
        triage_wf = self.workflows["triage.yml"]
        confirm_wf = self.workflows["confirm.yml"]
        self.assertEqual(set(triage_wf.triggers.keys()), {"issues", "issue_comment"})
        # Never interpolate untrusted comment/issue body text into workflow YAML.
        for forbidden in ("github.event.comment.body", "github.event.issue.body", "github.event.issue.title"):
            self.assertNotIn(forbidden, triage_wf.text)
            self.assertNotIn(forbidden, confirm_wf.text)
        # Guard against PRs, closed issues, and bots on issue_comment.
        for expected in (
            "github.event.issue.pull_request == null",
            "github.event.issue.state == 'open'",
            "github.event.comment.user.type != 'Bot'",
            "!endsWith(github.event.comment.user.login, '[bot]')",
            '--summary "$GITHUB_STEP_SUMMARY"',
            "comment_id",
        ):
            self.assertIn(expected, triage_wf.text)
        # Confirm accepts optional comment_id on both triggers and validates it numerically + checks issue ownership.
        self.assertIn("comment_id", confirm_wf.workflow_call_inputs)
        self.assertFalse(confirm_wf.workflow_call_inputs["comment_id"])
        self.assertIn("comment_id", confirm_wf.workflow_dispatch_inputs)
        self.assertIn('case "$COMMENT_ID" in *[!0-9]*)', confirm_wf.text)
        self.assertIn('[[ "$comment_issue" != */issues/"$ISSUE" ]]', confirm_wf.text)
        self.assertIn('--summary "$GITHUB_STEP_SUMMARY"', confirm_wf.text)

    def test_confirm_workflow_avoids_untrusted_checkout(self) -> None:
        confirm_wf = self.workflows["confirm.yml"]
        checkout_steps = [
            step
            for step in re.split(r"\n\s+- ", confirm_wf.text)
            if step.startswith("uses: actions/checkout@")
            or "\n" in step
            and re.search(r"(?m)^\s*uses:\s*actions/checkout@", step)
        ]
        self.assertEqual(len(checkout_steps), 2)
        for idx, step in enumerate(checkout_steps, 1):
            with self.subTest(checkout_step=idx):
                self.assertNotRegex(step, r"(?m)^\s*ref:.*\$\{\{")
                self.assertRegex(step, r"(?m)^\s*ref:\s*main\s*(?:#.*)?$")
        # Both decide and open jobs must reject traversal/invalid ref shapes in test branch names.
        for var in ("$branch", "$BASE_BRANCH"):
            with self.subTest(branch_var=var):
                self.assertIn(f'[[ "{var}" == *..*', confirm_wf.text)
                self.assertIn(f'"{var}" == *//*', confirm_wf.text)
                self.assertIn(f'"{var}" == */', confirm_wf.text)
                self.assertIn(f'"{var}" == *.lock', confirm_wf.text)
        # Explicit ref verification and fetch from refs/heads/ before checking out the test branch.
        self.assertIn('git ls-remote --exit-code --heads origin "refs/heads/$BASE_BRANCH"', confirm_wf.text)
        self.assertIn(
            'git fetch --no-tags --depth=1 origin "refs/heads/$BASE_BRANCH:refs/remotes/origin/$BASE_BRANCH"',
            confirm_wf.text,
        )
        self.assertIn(
            'git checkout -B "$BASE_BRANCH" "refs/remotes/origin/$BASE_BRANCH"',
            confirm_wf.text,
        )

    def test_test_build_publish_validates_refs_and_uses_ancestry_retention(self) -> None:
        wf = self.workflows["test-build.yml"]
        publish_text = "\n".join(wf.jobs["publish"].raw_lines)
        for expected in (
            'if [[ ! "$REPO" =~ ^[A-Za-z0-9._-]+/[A-Za-z0-9._-]+$',
            'if [[ ! "$SHA" =~ ^[0-9a-f]{40}$ ]]',
            'if [[ -z "$BRANCH" || "$BRANCH" == -*',
            'main_sha=$(git rev-parse --verify "refs/remotes/origin/main^{commit}")',
            'latest_tag=$(gh api "repos/$REPO/releases/latest"',
            '"$latest_tag" != "test-builds"',
            'git fetch --no-tags origin "+refs/tags/$latest_tag:refs/tags/$latest_tag"',
            'git rev-parse --verify "refs/tags/$latest_tag^{commit}"',
            'git log --format=%B "$SHA" ^refs/remotes/origin/main "${others[@]}" -- > "$RUNNER_TEMP/messages.txt"',
            'if grep -Fxq "test-builds-manifest.json" "$RUNNER_TEMP/existing-assets.txt"; then',
            'gh release download test-builds --repo "$REPO" --pattern test-builds-manifest.json --dir "$RUNNER_TEMP/prev" --clobber',
            "--repo-dir .",
            "--main-ref refs/remotes/origin/main",
            '--latest-stable-ref "$latest_stable_ref"',
        ):
            self.assertIn(expected, publish_text)
        self.assertNotIn(
            'gh release download test-builds --repo "$REPO" --pattern test-builds-manifest.json --dir "$RUNNER_TEMP/prev" --clobber 2>/dev/null || true',
            publish_text,
        )

    def test_report_index_workflow_contracts(self) -> None:
        wf = self.workflows["report-index.yml"]
        self.assertEqual(set(wf.triggers.keys()), {"schedule", "workflow_dispatch"})
        self.assertEqual(wf.permissions, {})
        self.assertEqual(set(wf.jobs.keys()), {"generate", "publish"})

        generate = wf.jobs["generate"]
        publish = wf.jobs["publish"]
        self.assertEqual(generate.permissions, {"contents": "read", "issues": "read", "pull-requests": "read"})
        self.assertEqual(publish.permissions, {"contents": "write"})
        self.assertEqual(generate.runs_on, "ubuntu-22.04")

        generate_text = "\n".join(generate.raw_lines)
        publish_text = "\n".join(publish.raw_lines)
        self.assertIn("if: github.ref == 'refs/heads/main'", generate_text)
        self.assertIn("if: github.ref == 'refs/heads/main'", publish_text)
        self.assertIn("uses: ./.github/actions/linux-packages", generate_text)
        self.assertIn("run: python3 tools/refresh_report_index.py", generate_text)
        self.assertIn("path: app/src-tauri/src/github/index.json", generate_text)
        self.assertNotIn("actions/checkout@", publish_text)
        self.assertIn("git -C \"$repo_dir\" commit-tree \"$root_tree\"", publish_text)
        self.assertIn("git -C \"$repo_dir\" push origin HEAD:refs/heads/report-index", publish_text)
        self.assertNotIn("--force", publish_text)
        self.assertNotIn("push -f", publish_text)


if __name__ == "__main__":
    unittest.main()
