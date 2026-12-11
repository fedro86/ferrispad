# Fails when a Windows executable needs the Visual C++ runtime (T0148).
#
# FerrisPad links the C runtime statically (.cargo/config.toml), so it starts
# on a clean Windows with no redistributable installed. A dynamic CRT shows
# up as an import of a C or C++ runtime DLL, of any Visual C++ version:
# vcruntime*, msvcp*, msvcr* (before 2015), concrt*, vcomp* (OpenMP),
# vccorlib*, or the Universal CRT (ucrtbase, api-ms-win-crt-*). The Universal
# CRT ships with Windows 10 and 11, but it is matched too, so the check
# asserts a fully static C runtime. This lists the executable's imports with
# dumpbin and fails on any of them. Used by ci.yml's "build (windows x64)"
# and release.yml's build-windows, so no build and no tag ships the
# dependency.
#
# With -Machine it also checks the executable's machine type in its PE
# header (T0187): 8664 for x64, AA64 for ARM64. An ARM64 build that came
# out as x64 would run under emulation, and its updater would fetch the x64
# binary.
#
# Usage: pwsh scripts/check-windows-imports.ps1 target\release\FerrisPad.exe [-Machine AA64]

param(
    [Parameter(Mandatory = $true)][string]$Exe,
    [ValidateSet('8664', 'AA64')][string]$Machine
)

$ErrorActionPreference = 'Stop'

if (-not (Test-Path -LiteralPath $Exe)) {
    Write-Host "::error::$Exe does not exist"
    exit 1
}

# dumpbin ships with the MSVC tools, which are not on the runner's PATH.
# The runner's own architecture first (Hostx64\x64 on x64, Hostarm64\arm64
# on ARM64), then any other build of it, which Windows can emulate.
$vswhere = Join-Path ${env:ProgramFiles(x86)} 'Microsoft Visual Studio\Installer\vswhere.exe'
$native = if ($env:PROCESSOR_ARCHITECTURE -eq 'ARM64') { 'arm64' } else { 'x64' }
$found = @(& $vswhere -latest -products * -find 'VC\Tools\MSVC\**\dumpbin.exe')
$dumpbin = @($found | Where-Object { $_ -like "*\bin\Host$native\$native\dumpbin.exe" }) + $found |
    Select-Object -First 1
if (-not $dumpbin) {
    Write-Host '::error::dumpbin.exe not found (MSVC tools)'
    exit 1
}

$out = & $dumpbin /nologo /dependents $Exe
if ($LASTEXITCODE -ne 0) {
    Write-Host "::error::dumpbin /dependents $Exe failed ($LASTEXITCODE)"
    exit 1
}

# The import lines are indented DLL names; -match ignores case.
$imports = @($out | Where-Object { $_ -match '^\s+\S+\.dll\s*$' } | ForEach-Object { $_.Trim() })
if ($imports.Count -eq 0) {
    Write-Host "::error::no imports found in the dumpbin output:"
    $out | ForEach-Object { Write-Host $_ }
    exit 1
}
Write-Host "Imports of ${Exe}:"
$imports | ForEach-Object { Write-Host "  $_" }

# -match ignores case: VCRUNTIME140.dll, ucrtbase.dll, MSVCR120.dll …
$crt = @($imports | Where-Object {
        $_ -match '^(vcruntime|msvcp|msvcr|concrt|vcomp|vccorlib|ucrtbase|api-ms-win-crt-)'
    })
if ($crt.Count -gt 0) {
    Write-Host "::error::$Exe links the C runtime dynamically; a clean Windows lacks the Visual C++ runtime: $($crt -join ', ')"
    exit 1
}
Write-Host 'No Visual C++ runtime import.'

if ($Machine) {
    # The first "<hex> machine (<name>)" line of the FILE HEADER VALUES.
    $headers = & $dumpbin /nologo /headers $Exe
    if ($LASTEXITCODE -ne 0) {
        Write-Host "::error::dumpbin /headers $Exe failed ($LASTEXITCODE)"
        exit 1
    }
    $line = @($headers | Where-Object { $_ -match '^\s+[0-9A-F]+ machine \(' }) | Select-Object -First 1
    if (-not $line -or $line.Trim() -notmatch "^$Machine machine ") {
        Write-Host "::error::$Exe is not a $Machine executable: '$line'"
        exit 1
    }
    Write-Host "Machine: $($line.Trim())"
}
