# Contributing to PeriHub

Thanks for helping! PeriHub is maintained by one person in their spare time, so the most useful
contributions are the ones that need a real device, which the maintainer does not have.

## Ways to help

- **Test a device or request a new one.** Use [Test my device or Send a report](README.md#help-test-your-device).
  Review the details and sign in with GitHub to submit. PeriHub looks for a matching device issue
  before creating one. Another owner's report can help verify an existing request.
- **Ideas and suggestions.** Share them in [Discussions → Ideas](https://github.com/hex-dump/perihub/discussions/categories/ideas),
  where others can vote and add to them. Questions go in [Q&A](https://github.com/hex-dump/perihub/discussions/categories/q-a).
- **Bugs.** A [bug report](https://github.com/hex-dump/perihub/issues/new?template=bug_report.yml) with your system,
  the device, what PeriHub showed and the log file.
- **Code.** Pull requests are welcome. For anything larger than a fix, open an issue or an idea first,
  so we can agree on the approach before you spend time on it.
  A new device written from public documentation goes into main and the next release as **experimental**
  (read-only where the documentation does not allow checking it, its changes behind the No warranty box, the
  read-back and the undo); it does not wait for a tester. What each kind of device needs is in
  [New devices](#new-devices). A clean test report from **Test my device** makes it
  **supported** later (`cargo xtask confirm`). A test build is still the way to hand a tester the device early:
  push the branch as `test/<name>`, and commits on a `test/*` branch can name the issue they are for with a
  `Test: #N` (or `Tests: #N, #M`) line; the test build then comments on it, and later builds edit that
  comment. A plain `#N` does nothing. Nothing waits for a test build.
  For a Razer mouse that OpenRazer documents, the Auto-add workflow writes the support by itself when the
  request is "ready to add": the `test/auto-…` branch, its test build and a pull request for the maintainer to
  merge after CI (if it cannot, the issue gets the label `needs maintainer`).

## Rules for code

- **PeriHub is MIT, and its code is its own.** A protocol is first described in our own words in
  `docs/protocols/`, with its sources, and the code is written from that page. Code from GPL projects
  (OpenRGB, OpenRazer, ckb-next…) is never copied or translated: only facts are taken from them.
  Code under permissive licenses (MIT, BSD…) may be used with credit in `THIRD-PARTY-NOTICES.md`.
- **Only observed facts.** Device answers, USB captures and published specifications. Never facts
  obtained by decompiling or reading the code of the makers' software, even when someone else did it.
- **Devices are never put at risk.** A command that is not in a driver's list is refused; untested
  devices are read-only or experimental, with a backup, a read-back and an undo before anything is
  saved. Bootloader, flash and pairing commands are never sent.
- **Dependencies** must have one of the licenses in `deny.toml`: CI checks every one.

## New devices

### Review incoming reports

From a current checkout with GitHub CLI signed in, run:

```sh
python3 -I tools/device_intake.py
python3 -I tools/device_intake.py --issue 490
```

The digest includes requests and test reports. Add `--json` for structured output.
Check the linked PRs and earlier reports before asking the owner for anything.
A matching HID layout can help you compare protocol documentation across models.
It does not prove that the devices accept the same commands. Verify the model,
firmware, connection and interface separately, especially for shared receivers.
Reports in comments can guide a review. Only the original request can drive generation.

### Prepare a patch for review

For a candidate with a documented generator or a full match to an existing
read-only driver, replace `N` with the open request number. Use a clean branch
based on the current `origin/main` and choose a new output file.

```sh
python3 -I tools/prepare_device.py N --patch device-N.patch
git apply --stat device-N.patch
git apply --check device-N.patch
```

The command checks GitHub again for conflicts, builds in a temporary worktree
and runs the generator's checks. It leaves the patch for local review. Nothing
is pushed or posted. Inspect the driver entry, read-only restrictions, generated
catalogue and changelog before applying it. If a PR or test branch already exists,
review that work first. If identification is uncertain, check the evidence below.

The original `python3 tools/device_queue.py --include-tests` view is still available.
Its printed `gh workflow run` commands start a public build when executed.

The same rules hold for mice and keyboards, and for the maintainer's own additions, from now on:

- **Another model of a family PeriHub already reads: read-only, no tester needed.** It needs a primary source for its
  USB id, interface and collection: a project that drives it, the Linux kernel, a published specification or a report
  from the device. A list that names no source is not enough.
- **Changes on a keyboard nobody has tried: experimental, when it takes the same commands as a family in which a
  tester has confirmed at least one keyboard.** Until one is confirmed, a new keyboard of that family is only read.
- **A new family or protocol: an owner asks for it first**, in a
  [device request](https://github.com/hex-dump/perihub/issues/new?template=device_request.yml), and can send a test report.
- **Where the sources disagree**, that part is left out or only read, and the protocol page says so.
- **On Linux, an interface that may also carry typing stays closed** until a descriptor from the device shows that it does not.

One topic per pull request, please, and only a few open at a time: each one is checked against its sources. One that
follows these rules is merged as your own commits, with any corrections of ours in commits after them. If we
cannot merge one, we say which rule it does not meet and what would change that.

## Before opening a pull request

`git config core.hooksPath .githooks` turns on quick checks before every commit. Then run `tools/check.sh`: it mirrors CI (also the Windows clippy, if `mingw-w64-gcc` and the Rust target `x86_64-pc-windows-gnu` are installed), so you see every failure before pushing. The same by hand:

```sh
cargo fmt --all
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace            # also fails if a file generated from the device tables is out of date
cd app && npm run check && npx vitest run
```

- After changing a device table, run `cargo xtask gen`: it rewrites the udev rule, the device list,
  the website and the AppStream metadata. See [docs/development.md](docs/development.md#adding-a-device).
- Add a line to `CHANGELOG.md` under `## Unreleased`, in the right section (New devices, Added,
  Performance, Changed, Fixed…). The release notes are made from it.

Building, the architecture and the release process are described in [docs/development.md](docs/development.md).
By contributing you agree that your contribution is licensed under the [MIT license](LICENSE), and
to follow the [code of conduct](CODE_OF_CONDUCT.md).
