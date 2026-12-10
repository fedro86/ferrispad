# Sign a TEST MSIX package (T0159) with a throwaway self-signed certificate,
# for installing it in a test VM (winvm). Never for a release: the Store
# signs the real package itself.
#
#   packaging/msix/sign-test-msix.ps1 -Msix <package> -Manifest <its AppxManifest.xml> -Cer <out .cer>
#
# The certificate's subject must equal the manifest's Identity Publisher, or
# signtool refuses; so it is read from the manifest, not typed here. The key
# is made in this job and thrown away at the end: only the public .cer
# leaves it, for the VM to trust.
param(
    [Parameter(Mandatory)] [string] $Msix,
    [Parameter(Mandatory)] [string] $Manifest,
    [Parameter(Mandatory)] [string] $Cer
)
$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest

$root = Join-Path ${env:ProgramFiles(x86)} 'Windows Kits\10\bin'
$signtool = Get-ChildItem -Path $root -Directory |
    Where-Object { $_.Name -match '^\d+\.\d+\.\d+\.\d+$' } |
    Sort-Object { [version] $_.Name } -Descending |
    ForEach-Object { Join-Path $_.FullName 'x64\signtool.exe' } |
    Where-Object { Test-Path $_ } |
    Select-Object -First 1
if (-not $signtool) { throw "signtool.exe not found under $root" }

$publisher = ([xml] (Get-Content -Raw $Manifest)).Package.Identity.Publisher
if (-not $publisher) { throw "no Identity Publisher in $Manifest" }

# Code signing (EKU 1.3.6.1.5.5.7.3.3), not a CA (empty basic constraints).
$cert = New-SelfSignedCertificate -Type Custom -Subject $publisher `
    -KeyUsage DigitalSignature -FriendlyName 'FerrisPad MSIX test (throwaway)' `
    -CertStoreLocation 'Cert:\CurrentUser\My' -NotAfter (Get-Date).AddDays(7) `
    -TextExtension @('2.5.29.37={text}1.3.6.1.5.5.7.3.3', '2.5.29.19={text}')
$pfx = Join-Path ([IO.Path]::GetTempPath()) ("msix-test-" + [guid]::NewGuid() + '.pfx')
$password = [guid]::NewGuid().ToString()
try {
    Export-PfxCertificate -Cert $cert -FilePath $pfx `
        -Password (ConvertTo-SecureString $password -AsPlainText -Force) | Out-Null
    & $signtool sign /fd SHA256 /f $pfx /p $password $Msix
    if ($LASTEXITCODE -ne 0) { throw "signtool failed with exit code $LASTEXITCODE" }
    Export-Certificate -Cert $cert -FilePath $Cer | Out-Null
} finally {
    Remove-Item -Force -ErrorAction SilentlyContinue $pfx
    Remove-Item -Force -ErrorAction SilentlyContinue $cert.PSPath
}
Write-Output "signed $Msix with a throwaway certificate for $publisher; public part in $Cer"
