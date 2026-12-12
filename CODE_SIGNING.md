# Code signing policy

## Windows

The Windows installers (`PeriHub_…_x64-setup.exe` and `PeriHub_…_x64_en-US.msi`) are not code-signed, so SmartScreen may warn when you run them (**More info → Run anyway**). PeriHub applied to [SignPath Foundation](https://signpath.org) for its free code signing for open source projects and was not accepted.

[PeriHub from the Microsoft Store](https://apps.microsoft.com/detail/9PP9VPW4F327) (an MSIX package, [packaging/msix](packaging/msix)) is signed by Microsoft when the Store publishes it.

## Linux

The AppImage, `.deb` and `.rpm` packages are not signed with a distribution key. Every release lists the SHA-256 checksum of each file in `SHA256SUMS.txt`, and from the release that added build provenance, every release file has a GitHub attestation that it was built by the release workflow from this repository: `gh attestation verify FILE -R hex-dump/perihub`.

## Update files

The `.sig` files and `latest.json` in each release are for PeriHub's own updater on Windows: it installs a new version only if its signature matches the public key in [tauri.conf.json](app/src-tauri/tauri.conf.json). They are separate from Windows code signing.

The private key is a secret of the repository, used by one job of the [release workflow](.github/workflows/release.yml) that runs no npm or cargo code: the installers are built without the key, and that job only signs them (`tools/sign_updater.py`) and checks the signatures against the public key. How it works and what it does not protect against: [docs/development.md](docs/development.md#the-signing-key).

## Team roles

- Committers and reviewers: [hex-dump](https://github.com/hex-dump), the maintainer
- Approvers: [hex-dump](https://github.com/hex-dump)

Pull requests from other people are reviewed by the maintainer before they are merged.

## Privacy

PeriHub does not transfer any information to other networked systems unless the user asks for it, with one exception on Windows: when it starts and then once a day, PeriHub asks GitHub for the latest release, and it can be turned off in **Settings → Updates**. An update is downloaded only when the user clicks **Update and restart**. On Linux, and on Windows when Scoop or the Microsoft Store installed PeriHub, nothing is checked.

There is no account, no ads and no telemetry. Opening the test form or a macro's website starts the user's browser, which connects on its own. See [Safety](README.md#safety) for what PeriHub reads from the devices.
