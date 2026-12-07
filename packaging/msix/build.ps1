# Packs perihub.exe (from `npm run tauri -- build --no-bundle` in app/) into an MSIX package for the
# Microsoft Store. The Store signs what it publishes, so the Store package stays unsigned; -TestSign
# signs a copy with a throwaway certificate instead, to install it on a test computer (see README.md).
param(
    [Parameter(Mandatory)] [string] $Version,
    [string] $IdentityName = 'PeriHub.Test',
    [string] $Publisher = 'CN=PeriHub Test',
    [string] $PublisherDisplayName = 'hex-dump',
    [string] $Exe = 'target\release\perihub.exe',
    [Parameter(Mandatory)] [string] $Out,
    [switch] $TestSign
)
$ErrorActionPreference = 'Stop'

# The Store takes four numbers and wants the last one 0: 0.10.0 becomes 0.10.0.0.
if ($Version -notmatch '^\d+\.\d+\.\d+$') { throw "version $Version is not X.Y.Z" }

$root = (Resolve-Path "$PSScriptRoot\..\..").Path
$work = Join-Path $root 'target\msix'
$layout = Join-Path $work "layout-$([IO.Path]::GetFileNameWithoutExtension($Out))"
Remove-Item $layout -Recurse -Force -ErrorAction SilentlyContinue
New-Item -ItemType Directory -Force "$layout\Assets" | Out-Null

# What the installer puts next to perihub.exe: the app and the "resources" of tauri.conf.json.
Copy-Item (Join-Path $root $Exe) "$layout\perihub.exe"
Copy-Item "$root\LICENSE" "$layout\LICENSE"
Copy-Item "$root\THIRD-PARTY-NOTICES.md" "$layout\THIRD-PARTY-NOTICES.md"
foreach ($logo in 'Square44x44Logo', 'Square150x150Logo', 'StoreLogo') {
    Copy-Item "$root\app\src-tauri\icons\$logo.png" "$layout\Assets\$logo.png"
}

function Escape([string] $text) { [Security.SecurityElement]::Escape($text) }
$manifest = (Get-Content "$PSScriptRoot\AppxManifest.xml.in" -Raw).
    Replace('@IDENTITY_NAME@', (Escape $IdentityName)).
    Replace('@PUBLISHER_DISPLAY_NAME@', (Escape $PublisherDisplayName)).
    Replace('@PUBLISHER@', (Escape $Publisher)).
    Replace('@VERSION@', "$Version.0")
if ($manifest -match '@[A-Z_]+@') { throw "placeholder left in the manifest: $($Matches[0])" }
[IO.File]::WriteAllText("$layout\AppxManifest.xml", $manifest, [Text.UTF8Encoding]::new($false))

# makeappx and signtool from the newest Windows SDK.
$sdk = Get-ChildItem "${env:ProgramFiles(x86)}\Windows Kits\10\bin\10.*\x64\makeappx.exe" |
    Sort-Object { [version]$_.Directory.Parent.Name } -Descending | Select-Object -First 1
if (-not $sdk) { throw 'makeappx.exe not found: the Windows SDK is needed' }
$bin = $sdk.DirectoryName

New-Item -ItemType Directory -Force (Split-Path $Out) | Out-Null
& "$bin\makeappx.exe" pack /d $layout /p $Out /o
if ($LASTEXITCODE) { throw "makeappx failed ($LASTEXITCODE)" }

if ($TestSign) {
    # A throwaway certificate whose subject is the package's publisher, as signing requires.
    $cert = New-SelfSignedCertificate -Type Custom -Subject $Publisher -KeyUsage DigitalSignature `
        -FriendlyName 'PeriHub MSIX test' -CertStoreLocation Cert:\CurrentUser\My `
        -TextExtension @('2.5.29.37={text}1.3.6.1.5.5.7.3.3', '2.5.29.19={text}')
    $password = ConvertTo-SecureString -String ([guid]::NewGuid().ToString()) -Force -AsPlainText
    $pfx = Join-Path $work 'test-signing.pfx'
    Export-PfxCertificate -Cert $cert -FilePath $pfx -Password $password | Out-Null
    Export-Certificate -Cert $cert -FilePath ([IO.Path]::ChangeExtension($Out, '.cer')) | Out-Null
    $plain = [Net.NetworkCredential]::new('', $password).Password
    & "$bin\signtool.exe" sign /fd SHA256 /f $pfx /p $plain $Out
    $signed = $LASTEXITCODE
    Remove-Item $pfx
    Remove-Item "Cert:\CurrentUser\My\$($cert.Thumbprint)"
    if ($signed) { throw "signtool failed ($signed)" }
}
Write-Output "packed $Out"
