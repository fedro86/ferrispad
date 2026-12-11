# Combine the per-architecture MSIX packages into one .msixbundle (T0187),
# the file Partner Center gets, with the Windows SDK's makeappx.
# release.yml's package-msix job runs it:
#
#   packaging/msix/build-msixbundle.ps1 -Packages <folder with the x64 and
#     arm64 .msix> -Version X.Y.Z -Out FerrisPad-vX.Y.Z-windows.msixbundle
#
# The bundle's version is X.Y.Z.0, the same as its packages'. It is
# unsigned: the Store signs it. sign-test-msix.ps1 signs a test bundle.
param(
    [Parameter(Mandatory)] [string] $Packages,
    [Parameter(Mandatory)] [string] $Version,
    [Parameter(Mandatory)] [string] $Out
)
$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest
. (Join-Path $PSScriptRoot 'sdk-tool.ps1')

if ($Version -notmatch '^\d+\.\d+\.\d+$') { throw "not an X.Y.Z version: $Version" }
$count = @(Get-ChildItem -Path $Packages -Filter '*.msix').Count
if ($count -ne 2) { throw "expected the x64 and arm64 packages in $Packages, found $count .msix" }

$makeappx = Find-SdkTool 'makeappx.exe'
& $makeappx bundle /d $Packages /p $Out /bv "$Version.0" /o
if ($LASTEXITCODE -ne 0) { throw "makeappx bundle failed with exit code $LASTEXITCODE" }
Write-Output "bundled $Out"
