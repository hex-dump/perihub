# Synthetic Benchmark Fixtures

All JSON files in this directory are **synthetic test fixtures** created solely
for unit tests of `tools/benchmark_aggregate.py`.

- They are **NOT** real PeriHub measurements.
- Every fixture carries `"synthetic": true` and `"provenance": "synthetic-fixture"`.
- `tools/benchmark_aggregate.py` refuses to aggregate or compare them unless
  `--allow-synthetic` is passed, and stamps any output generated with
  `--allow-synthetic` with a `DO NOT PUBLISH` banner.
- Never copy, publish, or cite numbers from this directory in docs, README,
  release notes, or website content.
