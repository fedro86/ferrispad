# Pack FerrisPad into an MSIX package (T0159), with the Windows SDK's
# makepri and makeappx. release.yml's build-windows job runs it:
#
#   packaging/msix/build-msix.ps1 -Exe target\release\FerrisPad.exe `
#     -Notices THIRD-PARTY-NOTICES.md -Manifest <rendered AppxManifest.xml> `
#     -Out FerrisPad-vX.Y.Z-windows-x64.msix
#
# The manifest comes from render-appx-manifest.sh. The package is unsigned:
# the Store signs it. sign-test-msix.ps1 signs a test package for winvm.
param(
    [Parameter(Mandatory)] [string] $Exe,
    [Parameter(Mandatory)] [string] $Notices,
    [Parameter(Mandatory)] [string] $Manifest,
    [Parameter(Mandatory)] [string] $Out
)
$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest

# The newest x64 build of an SDK tool on the runner.
function Find-SdkTool([string] $Name) {
    $root = Join-Path ${env:ProgramFiles(x86)} 'Windows Kits\10\bin'
    $tool = Get-ChildItem -Path $root -Directory -ErrorAction SilentlyContinue |
        Where-Object { $_.Name -match '^\d+\.\d+\.\d+\.\d+$' } |
        Sort-Object { [version] $_.Name } -Descending |
        ForEach-Object { Join-Path $_.FullName "x64\$Name" } |
        Where-Object { Test-Path $_ } |
        Select-Object -First 1
    if (-not $tool) { throw "$Name not found under $root" }
    $tool
}

function Invoke-Tool([string] $Tool, [string[]] $Arguments) {
    & $Tool @Arguments
    if ($LASTEXITCODE -ne 0) { throw "$(Split-Path -Leaf $Tool) failed with exit code $LASTEXITCODE" }
}

$here = $PSScriptRoot
$stage = Join-Path ([IO.Path]::GetTempPath()) ("ferrispad-msix-" + [guid]::NewGuid())
New-Item -ItemType Directory -Path $stage | Out-Null
try {
    Copy-Item $Exe (Join-Path $stage 'FerrisPad.exe')
    Copy-Item $Notices (Join-Path $stage 'THIRD-PARTY-NOTICES.md')
    Copy-Item $Manifest (Join-Path $stage 'AppxManifest.xml')
    Copy-Item (Join-Path $here 'Assets') (Join-Path $stage 'Assets') -Recurse

    # resources.pri maps Assets\Square44x44Logo.png to its scale-N and
    # targetsize-N files, so the shell picks the right size.
    $makepri = Find-SdkTool 'makepri.exe'
    $priconfig = Join-Path ([IO.Path]::GetTempPath()) ("priconfig-" + [guid]::NewGuid() + '.xml')
    Invoke-Tool $makepri @('createconfig', '/cf', $priconfig, '/dq', 'en-US', '/o')
    Invoke-Tool $makepri @('new', '/pr', $stage, '/cf', $priconfig,
        '/mn', (Join-Path $stage 'AppxManifest.xml'), '/of', (Join-Path $stage 'resources.pri'), '/o')
    Remove-Item $priconfig

    $makeappx = Find-SdkTool 'makeappx.exe'
    Invoke-Tool $makeappx @('pack', '/d', $stage, '/p', $Out, '/o')
} finally {
    Remove-Item -Recurse -Force $stage
}
Write-Output "packed $Out"
