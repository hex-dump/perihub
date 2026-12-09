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

The [Microsoft Store package](../../.github/workflows/msix.yml) workflow builds it on every push to a
`store/…` branch, on every release tag (the Tag a release workflow starts it), when a release is published and by hand, with two files in its artifact:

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

## Submit to the Store

In Partner Center the app is an MSIX app. Each submission needs the package, the privacy policy
(`https://hex-dump.github.io/perihub/privacy.html`), the age rating questionnaire, screenshots and the
description.

Each release goes to the Store by itself: when a release is published on GitHub, the workflow above
builds the Store package of its tag and sends it to Partner Center as a new submission (`msstore publish`,
from the [Microsoft Store Developer CLI](https://learn.microsoft.com/windows/apps/publish/msstore-dev-cli/overview)).
It keeps the listing of the last submission and replaces a draft left in Partner Center. Microsoft checks it
before the Store offers it, usually within a day, and the Store then updates the installed copies by itself.
Actions → Microsoft Store package → Run workflow, with **Submit to the Microsoft Store** ticked, submits the
package of any tag or branch by hand.

It needs, once, a Microsoft Entra application that Partner Center lets manage the app:

1. Partner Center → Account settings → Tenants: associate a tenant (the one of the Microsoft account, or a new
   one made there).
2. [Microsoft Entra admin center](https://entra.microsoft.com) → App registrations → New registration (any
   name, single tenant). Note its **Application (client) ID** and the **Directory (tenant) ID**; under
   Certificates & secrets, add a client secret and copy its value (it is shown once).
3. Partner Center → Account settings → User management → Microsoft Entra applications → Add: pick the
   application and give it the **Manager** role.
4. Partner Center → Account settings → Identifiers (or Legal info): the **Seller ID**.
5. The four values as repository secrets: `PARTNER_CENTER_TENANT_ID`, `PARTNER_CENTER_CLIENT_ID`,
   `PARTNER_CENTER_CLIENT_SECRET`, `PARTNER_CENTER_SELLER_ID` (`gh secret set NAME` asks for the value).

Without them the submit job only says so, and the package of the run's `msix` artifact is uploaded by hand
in a new submission. A client secret expires (two years at most): renew it in Entra and in the secret.

`runFullTrust` is a restricted capability: the submission asks why, and the answer is
that PeriHub is a desktop app that opens the HID interfaces of the user's mice and keyboards.
