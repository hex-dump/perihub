# Microsoft Store package (MSIX)

PeriHub is [in the Microsoft Store](https://apps.microsoft.com/detail/9PP9VPW4F327) (product id `9PP9VPW4F327`) as an MSIX package: the Store signs it and updates it, so it needs
no code signing certificate of ours. The package holds the same `perihub.exe` as the installer; it
sees that it runs from a package (`app/src-tauri/src/store.rs`) and then:

- leaves updates to the Store (Settings says so, and PeriHub's own updater stays off);
- starts with Windows through the package's startup task (`PeriHubStartup` in the manifest), in the tray;
- does not offer the USB recorder: it installs USBPcap, a driver that is not Microsoft's, which the
  Store's policies do not allow (10.2.4). PeriHub from the website still records;
- shows the folders where Windows really keeps its settings and logs
  (`%LOCALAPPDATA%\Packages\<package>\LocalCache\…`).

## Build

The [Microsoft Store package](../../.github/workflows/msix.yml) workflow builds it once for every release:
the [Release](../../.github/workflows/release.yml) workflow calls it on the version's tag (whoever pushed
the tag, and whether or not the Tag a release workflow did). It also runs on every push to a `store/…`
branch and by hand (Actions → Microsoft Store package → Run workflow), to try a change. Its run has the
`msix` artifact with two files:

- `PeriHub_X.Y.Z_x64-test.msix` and `.cer`: a test identity, signed with a throwaway certificate, to try
  the package on a computer;
- `PeriHub_X.Y.Z_x64.msix`: the identity from Partner Center, unsigned, to upload to the Store. It is
  built only when the repository variables `MSIX_IDENTITY_NAME`, `MSIX_PUBLISHER` and
  `MSIX_PUBLISHER_DISPLAY_NAME` are set (Partner Center, the app, Product identity:
  Package/Identity/Name, Package/Identity/Publisher, Package/Properties/PublisherDisplayName).

By hand on Windows, from the repository's folder:

```powershell
cd app; npm ci; npm run tauri -- build --no-bundle; cd ..
packaging\msix\build.ps1 -Version 0.10.0 -Out target\msix\PeriHub-test.msix -TestSign
```

## Try the test package

In PowerShell as administrator, with the two files of the artifact:

```powershell
Import-Certificate -FilePath PeriHub_X.Y.Z_x64-test.cer -CertStoreLocation Cert:\LocalMachine\TrustedPeople
Add-AppxPackage PeriHub_X.Y.Z_x64-test.msix
```

It installs next to PeriHub from the installer (another identity) and shares its settings folder only
if that folder already exists. Remove it with `Get-AppxPackage PeriHub.Test | Remove-AppxPackage`,
and the certificate from Trusted People (`certlm.msc`).

## Submit to the Store, by hand

Nothing is submitted automatically: Partner Center's API needs a Microsoft Entra tenant and an application
in it, which the project does not have, so the workflow has no submit job. For each release, once it is published:

1. Open the Release workflow's run for the version's tag (Actions → Release) and download the `msix`
   artifact (it holds `PeriHub_X.Y.Z_x64.msix`, the Store package, and the test package and certificate).
2. In Partner Center, open PeriHub (product `9PP9VPW4F327`) and start a new submission. Under Packages, remove
   the old package and upload `PeriHub_X.Y.Z_x64.msix`. The listing, screenshots and answers stay those of
   the last submission; each submission needs the privacy policy
   (`https://hex-dump.github.io/perihub/privacy.html`), the age rating questionnaire, screenshots and the
   description.
3. Submit it. Microsoft certifies it, usually within a day, and then the Store updates the installed copies by itself.

If the artifact has no `PeriHub_X.Y.Z_x64.msix`, the repository variables `MSIX_IDENTITY_NAME`, `MSIX_PUBLISHER`
and `MSIX_PUBLISHER_DISPLAY_NAME` are not set (see Build).

`runFullTrust` is a restricted capability: the submission asks why, and the answer is
that PeriHub is a desktop app that opens the HID interfaces of the user's mice and keyboards.
