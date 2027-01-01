# Building and developing PeriHub

## Build from source

You need stable [Rust](https://rustup.rs) (≥ 1.88) and [Node.js](https://nodejs.org) ≥ 20.19.
On Linux you also need the development libraries for WebKitGTK 4.1, libayatana-appindicator,
librsvg and libudev:

```sh
# Debian/Ubuntu
sudo apt install libwebkit2gtk-4.1-dev libayatana-appindicator3-dev librsvg2-dev libudev-dev
# Arch/CachyOS
sudo pacman -S webkit2gtk-4.1 libayatana-appindicator librsvg
```

```sh
git clone https://github.com/hex-dump/perihub.git
cd perihub/app
npm install
npm run tauri dev                     # development, with hot reload
npm run tauri build -- --no-bundle    # standalone binary in target/release/perihub
npm run tauri build                   # installers for the current platform
```

Don't build the app with plain `cargo build`: that binary loads the UI from the development
server (`localhost:1420`).

## Tests and checks

Quick checks before every commit (formatting, generated files, CHANGELOG sections, workflow YAML):

```sh
git config core.hooksPath .githooks   # once per clone; git commit --no-verify skips them
```

Run `tools/check.sh` before pushing: it mirrors CI (fmt, clippy on Linux and the Windows target, tests, xtask, CHANGELOG, tools tests, frontend), runs every step and lists what failed; steps for paths you did not touch are skipped (`--all` runs everything, `--no-frontend` skips npm). The Windows clippy needs `mingw-w64-gcc` and `rustup target add x86_64-pc-windows-gnu`. The frontend and the tools tests run beside the cargo steps. The same steps by hand (CI runs them on Linux and Windows):

```sh
cargo fmt --all                 # formatting
cargo test --workspace          # includes tests on sectors read from a real G502 HERO
cargo clippy --workspace --all-targets
cd app && npm run check         # frontend type check
cd app && npx vitest run        # frontend tests
python3 -I -m unittest discover -s tools -p "test_*.py"   # the scripts in tools/ (triage, notify)
cargo xtask check               # generated files up to date
python3 tools/release.py lint   # CHANGELOG sections
```

`cargo test` also replays the transcripts in `crates/perihub-core/tests/fixtures/transcripts`:
what real devices answered, played back to the drivers without the device. A test report of a
device of another brand ends with one; [replay.md](replay.md) says how to turn it into a test.

## Command-line tool

Useful for diagnostics and scripting. It refuses to start while the app is open, since both would
compete for the same devices, and the app waits for it to finish.

```sh
cargo run -p perihub-cli -- status
cargo run -p perihub-cli -- mouse state
cargo run -p perihub-cli -- keyboard keymap
cargo run -p perihub-cli -- mouse backups
cargo run -p perihub-cli -- keyboard light '{"type":"wave","period_ms":3000,"reverse":false}' 10
```

While the app is open, `perihub-cli app ...` asks it to switch a profile, a DPI level or a lighting
preset (see [quick-actions.md](quick-actions.md)).

The command-line tool never saves to a mouse whose memory format is untested, and never uses
experimental lighting.

## Translating the app

The interface texts are in `app/src/lib/i18n/locales/<language>/<area>.ts`: English is the source (`en`), the
others have the same keys. In the code use `t("area.key", { name })`; a message that depends on a count has one
variant per plural category of the language (`key.one`, `key.other`, and `few`/`many` where the language has them) and
is asked with `{ count }`. Text that goes into a report for the maintainer stays English (`inEnglish`, or the
`english` translator). `app/src/lib/i18n/i18n.test.ts` fails on a missing or unused key, a wrong plural variant or a
lost placeholder. The tray menu and the notifications are written in Rust: their texts are in `app/src-tauri/src/tray_text.rs`, one table per language.

## Architecture

```
crates/perihub-core     Rust library: protocols, effects, device detection, configuration
  src/apex/             SteelSeries Apex 3 TKL: RGB (output reports) and key mapping (feature reports)
  src/hidpp/            Logitech HID++ 2.0, LIGHTSPEED receivers, the onboard profile format and the list of mice
                        (see docs/protocols/logitech-onboard-profiles.md)
  src/g300.rs           Logitech G300 (feature reports; see docs/protocols/logitech-g300.md)
  src/corsair/          Corsair mice, keyboards and receivers (see docs/protocols/corsair-bragi.md); the older K55 RGB
                        and K70 RGB MK.2 are in src/peripheral/corsair_legacy.rs (docs/protocols/corsair-legacy.md), and
                        the older SCIMITAR RGB in src/peripheral/corsair_legacy_mouse.rs (docs/protocols/corsair-legacy-mouse.md)
  src/kblayout.rs       keyboard layouts: what keyboards report, and the system's (see docs/protocols/keyboard-layouts.md)
  src/effects.rs        lighting effects rendered on the PC
  src/manager.rs        device hotplug
  src/worker.rs         one thread per device, so requests never interleave
  src/usbcap/           USB recordings for device requests: pcap/usbmon readers, privacy filter, text, and
                        the recorders (USBPcap through an elevated helper on Windows, usbmon through pkexec on Linux)
  tests/fixtures/       real G502 HERO sectors and a USBPcap recording used by the tests
crates/perihub-cli      command-line tool
crates/xtask            generates the device lists from the driver tables (cargo xtask gen)
app/                    UI: Tauri 2 + Svelte 5
packaging/linux         udev rules
docs/protocols          protocols described in our own words, written before the code
docs/captures.md        how a tester records what the official software sends to a device (in the app, or by hand)
docs/device-request.md  what a device request carries, and why reading the feature reports is safe
```

- Device communication goes through [hidapi](https://github.com/libusb/hidapi). On Linux the
  hidraw backend is used, so the keyboard and mouse keep working normally while PeriHub is open.
- On Windows the mouse's short and long HID++ collections are separate devices; PeriHub uses the
  long one (report `0x11`). Behind a LIGHTSPEED receiver it also uses the short one, where the
  receiver answers for a mouse that is asleep.
- Each device family is a separate module in `perihub-core`, which is where new hardware is added.
- New protocols are first described in `docs/protocols/`, in our own words and with their sources,
  and the code is written from that page. No code from other projects is copied.

## Adding a device

The driver tables in `perihub-core` are the only list of devices: `peripheral::models()` for the
other brands, `hidpp::models::MODELS` and `hidpp::receiver::RECEIVERS` for Logitech,
`corsair::models` for Corsair. Everything else that names devices is generated from them:

```sh
cargo xtask gen     # writes the generated files
cargo xtask check   # fails if one is out of date (cargo test runs it too, so CI does)
```

| File | What is generated |
|---|---|
| `packaging/linux/70-perihub.rules` | the whole file: one rule per USB id, with the interface the table names |
| `docs/devices.md`, `README.md` | the tables, lists and counts between `<!-- generated: … -->` and `<!-- end generated -->` |
| `site/index.html` | the same, with a link to each model's page, and the `data-models` the search uses after each `data-catalog` |
| `packaging/linux/…metainfo.xml` | `<modalias>` entries, so software centres suggest PeriHub for a supported device (the `<release>` entries are added by `release.py bump` and checked by `release.py lint`) |
| `site/devices.json` | every device, its level, USB ids and page address, published with the website; `site/build.py` writes one page per model from it (`site/templates/device.html`), one page per brand (`site/templates/brand.html`) and `help-test.html`, then checks every link. The text of the brand pages and the extra facts of some model pages (settings, notes, test reports) are written by hand in `site/device-pages.json`: a brand or model it names that `devices.json` lacks, or a brand without its text, stops the build |
| `app/src/lib/devices.generated.json` | the brands and models Settings lists, imported by the app at build time |

The text around the generated blocks is written by hand. What a block lists is a selector, described in
`crates/xtask/src/select.rs`: a family (`razer`), a brand (`Cooler Master`), a level
(`experimental`), a kind (`mouse`), joined with `:` (all of them) and `+` (either). A new
family needs a header in `crates/xtask/src/udev.rs`, which says what the rule opens and why: the
generator stops until it is there. The level is worked out from the driver: read-only when it may
send only read commands, experimental otherwise.

### Developer helpers

To add a model to a supported family table (`evision`, `wraith`, `yjx`, `sinowealth`,
`sinowealth-keyboard`, `attack-shark`, `mchose`, `asus`, `pulsar`, `corsair-legacy`,
`steelseries-apex`), update `CHANGELOG.md` under `## Unreleased` / `### New devices`, and run
`cargo xtask gen` in one step:

```sh
cargo xtask add-model <family> <vvvv:pppp> --name "<Model Name>" [--issue <N>] [--source "<Source>"] [--dry-run]
```

Pass `--dry-run` to preview the exact entry and changelog line without writing any file. The
command validates lowercase hex IDs, rejects duplicates already in the catalogue, and uses safe
defaults (read-only where the driver supports it per model).

To inspect consecutive steps of a USB recording (from a file, stdin `-`, or a GitHub issue with
`--issue N`), showing constant vs changed byte offsets, `u16` LE/BE interpretations for contiguous
pairs, and candidate sum/XOR checksum offsets:

```sh
python3 tools/diff_capture.py capture.txt
python3 tools/diff_capture.py - < capture.txt
python3 tools/diff_capture.py --issue 123 --json
```

## Confirming a device

A device written from public documentation does not wait for a tester: it goes into main and the next release as
experimental (read-only where the documentation does not allow checking it, its changes behind the No warranty
box, the read-back and the undo). It becomes supported when a tester's report shows it works. A test build
(a `test/…` branch) lets a tester try it earlier; nothing waits for it. The confirmations are data, in one
table: `crates/perihub-core/src/confirmed.rs`, which lists the USB ids of devices of other brands and
Corsair devices, and the Logitech memory formats (profile format and sector size), each with the
issue whose report confirmed it and the GitHub login of its author (`cargo xtask confirm` reads it with `gh`, or takes `--login`; the website thanks them from `site/devices.json`). The catalogue (`cargo xtask gen`) lists a confirmed id as supported,
the interface shows it as tested, and `mouse::support` reads the formats from the same table.
Two more tables of that file, edited by hand, list the models a tester saved to by radio, `BLUETOOTH` and `LIGHTSPEED`
(only for a report whose save checks passed): they change what is said about that connection, not the safeguards.
`FORMAT_10_CABLE` does the same for profile format 10 with the USB cable: `mouse::support` never counts that format as tested, so
a report from another model with it is added there by hand. It also opens saves through the receiver of that model, as an
experimental feature.

```sh
cargo xtask confirm 1532:00b7 --issue 40                 # a device of another brand, or a Corsair device
cargo xtask confirm --memory-format 4:255 --issue 40     # a Logitech memory format (profile format:sector size)
```

It refuses an id PeriHub does not know, a Logitech mouse by USB id (its memory format decides), a
memory format PeriHub does not write, and anything confirmed already. Otherwise it adds the entry
(sorted, one per line), runs `cargo xtask gen`, and adds the line under "New devices" in
`CHANGELOG.md`. A confirmed device keeps the safety checks of an experimental one (No warranty box,
backup, read-back, undo) for now. With `--report FILE` (the text of the issue), the transcript at the
end of its test report also becomes a replay fixture ([replay.md](replay.md)) when it is whole, read-only
and the device's own; its `expect` holds only what the confirmation is about, and the values the tester
confirmed are added by hand. A confirmation must not break a test, since the workflow runs them before it pushes: in
`cargo test`, the mouse code reads a fixed set of tested memory formats (`TESTED_MEMORY_FOR_TESTS` in `mouse.rs`), not
`confirmed::MEMORY`, so the mouse tests and the replays of the transcripts give the same result whatever is confirmed
today. A test that needs a format nobody saved to takes one outside that set; the tests of `xtask` that edit files work on
text of their own (`siterow_fixture.html`, strings), not on the live site.

The same happens by itself for a clean report: `tools/triage.py` (run on every new issue) says a test
report confirms something only if it was made by the app (first line `PeriHub X.Y.Z on …`, from the
test report form, with the report the **Test my device** wizard makes counting the same) from the
latest version (or a test build of a branch, whose first line is `PeriHub X.Y.Z (test build test/x@abc1234) on …`
and which is never told to update), the device is in the latest release's `site/devices.json` and not supported yet, there
or on main (or, for a device that is in no release and not on main, only on a `test/*` branch: the branch is found by the USB id in the
branch's `site/devices.json`, preferring the one the report's first line names; for a Logitech mouse: the memory format is not tested yet, PeriHub can write it, and the
mouse was saved to over the cable), no line of the report is an error (a transcript is skipped, a
cut one confirms nothing), "Messages and errors" and "What is wrong or missing" are empty, and the
tester said what PeriHub shows matches. Since the short test form, that comes from the block **Test my device** adds at
the end of the report (`<!-- perihub:report {JSON} -->`, read by `read_block`): no answer "no" and no check "failed",
the name and at least one value answered "yes" for the other brands, the firmware, polling rate (and DPI on a mouse) for
Corsair, and for a Logitech memory format the profile and DPI answered "yes" with the save test's `write_roundtrip` and
`kept_after_replug` passed. Reports with the boxes of the old forms are read as before (the boxes that say what PeriHub
shows matches are ticked, for a Logitech mouse also the two about saving). A Logitech keyboard PeriHub drives itself (the
G213, whose lighting is only sent and never stored) must also say `Changes: available (experimental)` with at least one
write sent and none refused, and the tester must have seen a change take effect (the save test's change read back, or the
generic saving box of the old form, or its "Other brands" one for Apply). The block also gives the labels of an issue
the app made without them (its `form`), and the USB ID, kind and brand the short form no longer asks for.
Anything doubtful confirms nothing, and a person handles the issue as before. The `Confirm a device`
workflow (`.github/workflows/confirm.yml`) then runs `cargo xtask confirm`, the core and xtask tests
and `cargo xtask check`, pushes `confirm/<id>` and opens a pull request that says "Closes #N"; merging
it is the maintainer's one click. A new device goes into main and the next release as experimental without
waiting for a tester, so this is the normal case; a device that only a test branch has (a test build made it
available before it was merged) takes that branch as the base (input `branch`): the confirmation is pushed to
the branch itself and the pull request from it to main is opened, or the one open already is reused
(`tools/test-branch-devices.sh` lists the devices of the test branches). A push or a pull request made with `GITHUB_TOKEN` starts no CI, which
main's ruleset requires: after pushing, the workflow starts CI on the branch itself (`gh workflow run ci.yml --ref <branch>`,
a `workflow_dispatch` run, also for a confirmation pushed onto a `test/…` branch), so the pull request's checks come from that run
on the head commit and nobody has to push an empty commit; the Changelog check skips `confirm/*` pull requests (the
bot writes the CHANGELOG line). When the repository has no `## Unreleased` section (right after a release),
`cargo xtask confirm` makes it above the newest version, with `### New devices`. If Actions may not create pull requests in the
repository, it pushes the branch and comments with the link to open it. To run it by hand:
**Actions → Confirm a device → Run workflow** with the issue number. `tools/test_triage.py` tests the
decision.

When one confirmation pull request is merged, the others are behind main and conflict on the same lines (CHANGELOG.md,
the rows of `site/index.html`, the table in `confirmed.rs`). The `Refresh confirmation pull requests` workflow (below)
brings main into each of them: `cargo xtask carry-confirm BASE_INDEX BRANCH_INDEX` writes the rows the branch added to
the Supported group of `site/index.html` again on main's page, the way `confirm` wrote them (`crates/xtask/src/siterow.rs`,
`carry_rows`), and puts the two tables of `confirmed.rs` in order again, so nobody merges the page by hand.

A device request gets its answer from the same script: the level when the latest release knows the
device, "can be added directly" (label `ready to add`: the device goes into the next release as experimental, with a
test build earlier if one is made, posted on the issue to try with **Test my device**; a clean report makes it
supported) when the id is in
`tools/upstream-seen.json` for a vendor PeriHub has a driver for (libratbag for Logitech, OpenRazer for
Razer, rivalcfg for SteelSeries), or when the HID descriptors of the request show the configuration collection of a
device family PeriHub has a driver for (`tools/platforms.py`: the collection, and its report ids and lengths where
the request has them). Otherwise the answer says what was checked (the catalogue and the test branches, the upstream
projects, the vendor collections it saw) and that a recording of the official software is the optional help (label
`needs captures`, linking [captures.md](captures.md)); it promises no search for documentation. An id any upstream
project lists never gets `needs captures`. A device only main has (not the latest release) is told it is already added
and comes with the next release. The ids are read from PeriHub's own report in the request ("USB ID:", and the
"wireless id" of a mouse behind its receiver) and from the form's USB ID field, in any way they are written
(`046D:C094`, `0x046d 0xc094`, `VID_046D&PID_C094`...); where they differ, the report's goes first. A device is
found by any of the catalogue's ids: its USB ids, its `wireless_id` (behind a Logitech receiver) and its
`bluetooth_id`; a mouse is preferred to the receiver it is paired with.

What a request for a device can be is decided by `request_verdict` in `tools/triage.py` and by `requestVerdict` in
`app/src/lib/requestFilter.ts`, which keeps the app from opening a request at all for a device that is not a mouse,
keyboard or receiver, or that shows only plain collections and no project lists (see
[device-request.md](device-request.md)). The two have the same rules and are tested with the same cases
(`tools/request-filter-cases.json`, run by `tools/test_triage.py` and `app/src/lib/requestFilter.test.ts`): change
one, and the other. A request that is not for an input device is closed as not planned; one with no settings channel
is answered with what was seen (and, when the app asked for it, the program the author named).

## Finding an existing device issue

Run `python3 tools/refresh_report_index.py` from the checkout before a release, then include
`app/src-tauri/src/github/index.json` in the release preparation commit. This needs GitHub CLI
access to public issues and the Rust app test dependencies. Only commit the generated index.
The generator compares candidate lookup against the full matcher for every parseable report.
The input includes closed issues and pull requests so pagination matches GitHub. Pull requests
are excluded from the index. Hashes of public model names are lookup keys, not secrets.

The nightly [report index workflow](../.github/workflows/report-index.yml) publishes only
`v1/index.json` on the separate `report-index` branch. Run it manually on main after the first
merge. Keep the v1 model normalization and candidate rules compatible with released clients.
If those rules change, bump the schema and the path together, regenerate the bundled index,
and check that the previous version can still fall back to its bundled snapshot.

On explicit submission the client tries the public index without credentials. If unavailable
or invalid it uses the bundled snapshot. It reads changes since the snapshot and verifies
candidate issues against the authenticated GitHub API before applying the existing matcher.
The submit lock and cache are local to one running app. Separate installations cannot
atomically create a single GitHub issue. Never automatically retry a write with an unknown
outcome. Check the repository before retrying after an interrupted write.

## Releasing

```sh
python3 tools/release.py bump 0.8.5     # needs a summary paragraph under "## Unreleased" in CHANGELOG.md
git commit -am "Version 0.8.5" && git push
```

`bump` also adds the version's `<release>` to the AppStream metadata
(`packaging/linux/io.github.hex_dump.perihub.metainfo.xml`) from that summary paragraph, and
`python3 tools/release.py lint` (CI, and Tag a release) fails if the metadata does not list the version
in `Cargo.toml` first, with the date of `CHANGELOG.md`; `python3 tools/release.py metainfo` adds any
version the metadata lacks.

Then, once CI is green on that commit, **Actions → Tag a release → Run workflow** on main. It tags the
version and starts the release workflow, which builds the installers and the Flatpak into a draft
release, checks every updater signature against the key in `tauri.conf.json` and `latest.json`
against the files, attaches `SHA256SUMS.txt`, and writes the notes from the version's section of
`CHANGELOG.md` (`python3 tools/release.py notes 0.8.5` shows them). It also builds the Microsoft Store
package, an artifact of the run to upload in Partner Center by hand (`packaging/msix/README.md`). Publishing
the draft is up to you; once it is published the website shows the new downloads, and the AUR workflow commits
the PKGBUILD and .SRCINFO for it to the `aur` branch. To publish on aur.archlinux.org, take those two
files from that branch (`git clone --branch aur https://github.com/hex-dump/perihub.git`) into the AUR
repository, check them with `makepkg`, and push by hand.

`CHANGELOG.md` sections, in this order: New devices, Added, Performance, Changed, Fixed, Security,
Removed, Known limitations. `python3 tools/release.py lint` checks them, and CI runs it.

### The signing key

The updater's signature key (`TAURI_SIGNING_PRIVATE_KEY` and `TAURI_SIGNING_PRIVATE_KEY_PASSWORD`, repository
secrets) is used by one job only, **Sign the update files** of the Release workflow. The jobs that run
npm and cargo code (`build`, `flatpak`) have a read-only token and no secret, and the job that writes the
draft release has no secret but the workflow's token. The build makes the installers with no updater
files (`tauri.conf.json` does not ask for them); the sign job downloads them from the run, runs only
`tools/sign_updater.py` (Python's standard library and `openssl`: no `npm ci`, no `cargo`, no third-party
action besides checkout and artifact transfer), checks each signature against the public key in
`tauri.conf.json`, and writes the `.sig` files and `latest.json` in the format `tauri-action` wrote
(`tools/test_sign_updater.py` checks it, with a key and a signature made by `tauri signer`). The Finish job then
runs `release.py check` on everything as before.

What this protects: a compromised dependency can no longer read the key while the app is built. What it does
not: the installers it builds are what gets signed, so a compromised build can still produce a signed
installer. The job uses `environment: release`: in Settings → Environments, the maintainer can add a required
reviewer (the job then waits for approval, a last look at the run before the key is used) and move the two
secrets there; without that, the job runs at once with the repository secrets.

To sign by hand with the same code, with the key at hand:
`TAURI_SIGNING_PRIVATE_KEY=… TAURI_SIGNING_PRIVATE_KEY_PASSWORD=… python3 tools/sign_updater.py sign DIR X.Y.Z OUT`,
where `DIR` holds the five installers of the release.

## Automations

| Workflow | When | What it does |
|---|---|---|
| CI | every push and pull request | tests, formatting, clippy, generated files, CHANGELOG sections; dependency licenses and advisories (`deny.toml`, `tools/check_npm_licenses.py`). The work is in the Frontend and Rust jobs, side by side; "Test (ubuntu-22.04)" and "Test (windows-latest)", the names main's ruleset requires, only say whether they all passed |
| Changelog | pull requests (not `bot/*` or `confirm/*`) | a change to what PeriHub does needs a CHANGELOG line, or the `no changelog` label |
| Test build | every push to `test/…`, or by hand; for early testing, nothing waits for it. On main it only makes the Rust cache the test branches start from, when Cargo.lock or Rust changed | Windows installer, AppImage, .deb and Flatpak as run artifacts, which know their branch and commit (`PERIHUB_BUILD`, shown in the test report's first line; the Flatpak build tries twice); then one comment with the run link on each open issue the branch's commits name (`#30`), unless one already has it |
| Tag a release | by hand, on main | tags the version once CI is green, starts Release |
| Release | the tag | builds without the signing key, signs the update files in a separate job (see The signing key), draft release, signature and `latest.json` checks, `SHA256SUMS.txt`, notes from CHANGELOG.md; publishing opens an Announcements discussion; calls Microsoft Store package |
| Microsoft Store package | called by Release (once per release), a push to `store/…`, or by hand | the MSIX package of the commit as a run artifact, to upload in Partner Center by hand (`packaging/msix/README.md`); it submits nothing |
| Release comment | a release is published | one comment on each open issue the notes or commits name, saying the version is out; nothing is closed |
| AUR package | a release is published | PKGBUILD and .SRCINFO for it, committed to the `aur` branch (not main, which takes no pushes from bots) |
| Website | main, a published release | builds and publishes `site/` |
| Triage | a new issue | answers requests (and, when other issues open or closed in the last 60 days have the same USB id, adds one line "Same device as #X (open) and #Y."; the id is compared, never the titles; nothing is closed or labelled for it; the device's level; "ready to add" when a project documents it or its descriptors show the collection of a family PeriHub has a driver for, `tools/platforms.py`; else "needs captures" with what was checked), asks old test reports to retry, labels brand and kind; a clean test report starts Confirm a device, and an id that can be added without a person starts Auto-add a device |
| Refresh test branches | a release is published, or by hand (one `test/…` branch or all) | every `test/…` branch whose own commits name an open issue with `Test: #N` gets main merged in (`tools/refresh-test-branches.sh`, the merge is `tools/merge-main.sh`: generated files from main and `cargo xtask gen`, files with generated blocks keep both sides' lines, the branch's CHANGELOG entries move under Unreleased with `tools/changelog_carry.py`), then its Test build is started, whose notify job posts the new link and deletes the old one. A branch with any other conflict is left alone and named in the run's summary with a warning: that is a state of the branch, and the run still succeeds (it fails only for an error of its own: git, gen, the push). A branch whose commits are all in main already (`git cherry` shows no `+`) is skipped with a log line |
| Refresh confirmation pull requests | every push to main, or by hand (one `confirm/…` branch or all) | each open pull request to main from a `confirm/…` branch of the Confirm a device bot (its commits all the bot's: a person's commit on it leaves it alone) that is behind main gets main merged in (`tools/refresh-confirm-prs.sh`, the same `tools/merge-main.sh` as the test branches): generated files from `cargo xtask gen`, the CHANGELOG line under Unreleased, the website row and the `confirmed.rs` table written again by `cargo xtask carry-confirm` instead of merged by hand. The merge is pushed with `GITHUB_TOKEN`, which starts no workflow, so CI is started on the branch with `gh workflow run ci.yml` (its checks count for the ruleset's required checks, which are matched by name and by the GitHub Actions app). A pull request with conflicts it cannot solve is left as it is, with a warning in the run |
| Clean test branches | Sundays, or by hand (a dry run unless `dry_run` is unticked) | `tools/clean_test_branches.py` deletes a `test/…` branch when every commit of it is in the latest release tag (`git cherry TAG BRANCH` shows no `+`), no open pull request has it as its head, and every issue named in the `Test: #N` lines of its own commits is closed (or it names none). One whose work is released but whose issue is still open is only listed in the summary. `main`, `assets`, `aur` and `confirm/…` are never touched; the summary gives the commit of each deleted branch (`git push origin SHA:refs/heads/NAME` makes it again). `python3 tools/clean_test_branches.py` alone says what it would do |
| Auto-add a device | triage when a request is "ready to add" with an id that can be added without a person, or by hand (`issue`, `usb`, and `family` for a request whose collection matches but has no report descriptor) | two ways (`tools/auto_add.py`): OpenRazer's mice (`tools/triage.py` `MECHANICAL`, `GENERATORS`): the id goes in `tools/auto-add.json` and `tools/openrazer_facts.py` writes the table from the source at the commit the table names; a sibling id of a family whose configuration collection and reports the request shows (`tools/platforms.py`, checked again from the issue): the id goes into the family's table in its driver, read only, named after the request's Device model, and keeps the family's Linux rule. Then `cargo xtask gen`, a line under New devices in CHANGELOG.md, the checks, and the commit (`Test: #N`) on `test/auto-VVVV-PPPP`; the branch is pushed, Test build is started by hand (a push made with the workflow token starts nothing), and a pull request to main (not a draft) is opened for the maintainer to merge after CI (started on the branch with `gh workflow run ci.yml`: a pull request opened by a workflow starts no CI), so the device is in the next release; a clean test report makes it supported. If it cannot be written or a check fails, nothing is commented and the issue gets the label `needs maintainer`. Nothing is pushed to main |
| Confirm a device | triage, or by hand | `cargo xtask confirm` for the report in an issue, checks, and a pull request that makes the device supported; for a device only on a `test/…` branch, the commit goes to that branch and the pull request is from it to main; then CI is started on the pushed branch by hand (`gh workflow run ci.yml`, a `workflow_dispatch` run), since a push or pull request made with `GITHUB_TOKEN` starts none |
| Status board | issues, new comments, releases, main's catalogue, daily, or by hand | `tools/status_board.py` keeps the pinned, locked issue "Device support: where every request stands": every open device request grouped by where it stands (latest release, next release, test build, being written, needs a recording), with the requests and test reports that share a USB id marked and listed together, and "Waiting on the maintainer": open issues whose last comment by a person (bots do not count) is not the maintainer's and that are not "waiting for reporter", longest first, with the days; edited only when something moved (the days move daily) |
| Reminders | every day | `tools/remind.py`: a reminder when an author has not answered the maintainer's question or request (`asks()` in `tools/notify.py`: a question mark, "if you can …", "it would help …", "tell me …", "paste the report here" …) for 7 days (device requests, test reports and unlabeled issues). Where closing is surely right it says so; a reminder sent when it was not (test branch, unsafe label) is followed by one more with the warning once it is, never more than two, and the issue is closed as "not planned" with the label `no answer` 14 days after the question and at least 7 after that warning. Only then: the label `waiting for reporter`, no label but device request, test report, needs captures, mouse, keyboard, question and `brand: …` (so never `ready to add`, `needs maintainer`, `keep open`, bugs, packaging), no open pull request or `test/…` branch names it (a branch counts until a release newer than its commit is announced on the issue), not the maintainer's own. When its author comments, Waiting for reporter reopens it |
| Waiting for reporter | a new comment on an issue | the label `waiting for reporter` when the maintainer asks something, removed when the reporter answers |
| Upstream device ids | Mondays | ids other projects know and PeriHub has not looked at, in one issue |
| Links | Mondays | broken links in the README, docs and website, in one issue |
| Security advisories | Mondays | known vulnerabilities in the Rust crates and npm packages |
| Dependabot | weekly | one pull request per ecosystem (Cargo, npm, Actions) |
| Screenshots | by hand, a published release | `docs/screenshots` and the social preview from the interface with simulated devices (`npm run screenshots`, `app/preview`; Chrome or Chromium, else Firefox, Zen or LibreWolf, see `FIREFOX`), committed to the `assets` branch (`screenshots/`, `social-preview.png`) when they change, then starts Website; the README and the website read them from there |

### Devices added without a person

Which ids can be added by the Auto-add workflow is decided in two places that agree (a test keeps them in step):
`tools/triage.py` (`MECHANICAL` and `tools/platforms.py`, a pure function `auto_addable` that needs only the catalogue,
the ids the upstream projects list and the request's descriptors) and `tools/auto_add.py` (`GENERATORS`, the
(project, vendor) pairs whose table a script writes from the project's source, and the same `tools/platforms.py`).

**Sibling ids.** `tools/platforms.py` is the one table of the configuration collections of the families PeriHub has a
driver for, each with the driver it comes from (`tools/test_platforms.py` checks the driver still has that interface,
usage page and report): the Artery W669 keyboards (`wraith.rs`), EVision (`evision.rs`), YJX (`yjx.rs`), and,
recognized but never added without a person, Logitech HID++ (models written by hand) and QMK (found by its collection,
whatever the id). A request whose collection, report ids and lengths match exactly one family that has `sibling` is
added read only, as `2e3c:c365` (#123) was by hand; one with the collection but no report descriptor (PeriHub older than
0.9.7) is "ready to add" for a maintainer, who can start Auto-add with `family`. Razer and SteelSeries have no vendor
collection that tells their protocol apart (Razer uses a feature report of the mouse's own collection), so they are
not in it. To try it without GitHub: `python3 tools/auto_add.py 2e3c:c365 123 --request issue.json --dry-run`, with
the issue from `gh api repos/hex-dump/perihub/issues/123` (in a checkout where the id is not in the catalogue yet).

**OpenRazer.** Only OpenRazer's mice (1532) are such a pair today: at the commit the table
names, every Razer mouse is in the table except the receivers, docks and wireless dongles the generator leaves out,
and `tools/auto-add.json` (`{"allow": ["1532:00c1"]}`) lets an id through. Not the others: libratbag's Logitech
devices and the other brands have no generator (their drivers and models are written by hand), rivalcfg's table
already has every id of its pinned commit (a newer one needs the pin bumped, which brings every new id and changed
fact, so a person reads it), the Razer keyboard table leaves out only laptops and ids another driver shares, and
OpenRGB is for lights only. The generator's output may only gain the one device (`auto_add.check_diff`), else a
person takes over.

To try it without GitHub, in a clean checkout: `python3 tools/auto_add.py 1532:00c1 85 --src /tmp/openrazer --dry-run`
(it fetches the pinned commit into `--src`, builds the branch in a throwaway worktree, runs the checks, prints
the commit and removes everything; `--keep` keeps the worktree, `--skip-checks` leaves out the cargo checks).

## Performance measurements

The [Measure on Windows](../.github/workflows/measure-windows.yml) workflow installs a release (or
builds a branch) on a fresh Windows Server 2025 virtual machine on GitHub Actions, with no devices
connected, and measures memory and CPU. Memory is the private working set, which is what Task
Manager shows in the Memory column, of PeriHub and, with the window open, the WebView2 processes it
starts. CPU is their processor time over 2 minutes.

| Version | Date | WebView2 | Tray | Window open |
|---|---|---|---|---|
| 0.9.8 | 26 November 2026 | 157 | 3 MB, 0.04% of a core | 45 MB, 0.55% |
| 0.8.2 | 13 November 2026 | 156 | 3 MB, 0.08% of a core | 39 MB, 0.35% |
| 0.5.5 | 8 November 2026 | 156 | 3 MB, 0.05% of a core | 39 MB, 0.2% |
| 0.4.0 | 20 October 2026 | 154 | 2 MB | 42 MB |
| 0.3.0 | 19 October 2026 | | 49 MB, about 2% | |

On a real PC (Windows 11) with both devices connected and the wave effect,
PeriHub 0.4.1 used 0.57–0.68% of one core in the tray, almost all of it to animate the wave.

On a real PC (Windows 11) with both devices connected, PeriHub 0.8.2 had been in the tray for 30
minutes and used 4.1 MB of memory and 0.37 to 0.68% of one core over 30 to 60 seconds
(13 November 2026). Whether an animated effect was on was not noted.
