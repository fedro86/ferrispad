# Run the Windows App Certification Kit (WACK) on MSIX packages and
# bundles (T0191), the same checks the Microsoft Store runs on a
# submission.
#
#   packaging/msix/run-wack.ps1 -Package <.msix or .msixbundle>[, ...] -OutDir <dir>
#
# Each package gets its own `appcert.exe reset` and `appcert.exe test`, and
# its XML report is written to -OutDir. A failed test the report marks as
# required (OPTIONAL="FALSE") fails the script; a failed optional test is
# only a warning, as it is for the Store. Run it as an administrator, in an
# interactive session (a GitHub-hosted Windows runner is both).
#
# With -VerdictOnly, it reads existing reports instead of running the kit:
#   packaging/msix/run-wack.ps1 -VerdictOnly -Report <report.xml>[, ...]
param(
    [string[]] $Package,
    [string] $OutDir,
    [switch] $VerdictOnly,
    [string[]] $Report
)
$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest

# The verdict of one WACK report: every test with its result, the required
# tests that did not pass, and the report's own problems. A report the kit
# did not finish (no OVERALL_RESULT, no test at all, a test without a
# RESULT) fails, so a broken run never reads as a pass.
function Get-WackVerdict([string] $Path) {
    # XmlDocument.Load, not an [xml] cast: on a broken report its error
    # names the line and position instead of quoting the whole file.
    $xml = [xml]::new()
    $xml.Load((Resolve-Path $Path).Path)
    $tests = @($xml.SelectNodes('/REPORT/REQUIREMENTS/REQUIREMENT/TEST') | ForEach-Object {
        $result = $_.SelectSingleNode('RESULT')
        [pscustomobject] @{
            Name     = $_.GetAttribute('NAME')
            # A test not marked optional counts as required.
            Required = $_.GetAttribute('OPTIONAL') -ne 'TRUE'
            Result   = if ($result) { $result.InnerText.Trim() } else { 'NO-RESULT' }
            Messages = @($_.SelectNodes('MESSAGES/MESSAGE') | ForEach-Object { $_.GetAttribute('TEXT') })
        }
    })
    $overall = $xml.DocumentElement.GetAttribute('OVERALL_RESULT')
    $problems = @()
    if ($overall -ne 'PASS') { $problems += "overall result '$overall'" }
    if ($tests.Count -eq 0) { $problems += 'no test in the report' }
    [pscustomobject] @{
        Overall        = $overall
        Tests          = $tests
        RequiredFailed = @($tests | Where-Object { $_.Required -and $_.Result -ne 'PASS' })
        Problems       = $problems
    }
}

# Print one report's verdict as a table and as workflow annotations (one
# per failed test, one per report problem), and return whether it passed.
# A report that cannot be read is an error, not an exception, so the other
# reports are still read. Write-Host, not Write-Output: the function's
# output is its return value, and only the boolean may be in it.
function Show-WackVerdict([string] $Path, [string] $Label) {
    try {
        $v = Get-WackVerdict $Path
    } catch {
        $why = $_.Exception.Message -replace '\s+', ' '
        Write-Host "::error::WACK ${Label}: the report cannot be read: $why"
        return $false
    }
    Write-Host "WACK report for ${Label}: overall $($v.Overall), $($v.Tests.Count) tests"
    foreach ($t in $v.Tests) {
        $kind = if ($t.Required) { 'required' } else { 'optional' }
        Write-Host ("  {0,-5} {1,-8} {2}" -f $t.Result, $kind, $t.Name)
        if ($t.Result -ne 'PASS') {
            $level = if ($t.Required) { 'error' } else { 'warning' }
            $detail = ($t.Messages | Select-Object -First 5) -join '; '
            Write-Host "::${level}::WACK ${Label}: $kind test '$($t.Name)' $($t.Result). $detail"
        }
    }
    foreach ($p in $v.Problems) { Write-Host "::error::WACK ${Label}: $p" }
    $v.Problems.Count -eq 0 -and $v.RequiredFailed.Count -eq 0
}

if ($VerdictOnly) {
    $ok = $true
    foreach ($r in $Report) { if (-not (Show-WackVerdict $r (Split-Path -Leaf $r))) { $ok = $false } }
    if (-not $ok) { exit 1 }
    exit 0
}

if (-not $Package -or -not $OutDir) { throw 'give -Package and -OutDir (or -VerdictOnly -Report)' }

$kitsRoot = (Get-ItemProperty -ErrorAction SilentlyContinue `
    'HKLM:\SOFTWARE\Microsoft\Windows Kits\Installed Roots').KitsRoot10
if (-not $kitsRoot) { $kitsRoot = Join-Path ${env:ProgramFiles(x86)} 'Windows Kits\10' }
$appcert = Join-Path $kitsRoot 'App Certification Kit\appcert.exe'
if (-not (Test-Path $appcert)) { throw "appcert.exe not found at $appcert" }
Write-Output "appcert.exe: $appcert, version $((Get-Item $appcert).VersionInfo.ProductVersion)"
$os = Get-CimInstance Win32_OperatingSystem
Write-Output "on $($os.Caption), build $($os.BuildNumber), session $([Diagnostics.Process]::GetCurrentProcess().SessionId)"

New-Item -ItemType Directory -Force -Path $OutDir | Out-Null
$OutDir = (Resolve-Path $OutDir).Path
$ok = $true
# Each package is tested even when an earlier one failed or threw, and the
# kit is reset at the end in every case.
try {
    foreach ($p in $Package) {
        $name = Split-Path -Leaf $p
        try {
            $path = (Resolve-Path $p).Path
            $xml = Join-Path $OutDir ([IO.Path]::GetFileNameWithoutExtension($path) + '.wack.xml')
            & $appcert reset | Out-Null
            if ($LASTEXITCODE -ne 0) { throw "appcert reset failed with exit code $LASTEXITCODE" }
            Write-Output "=== appcert test $name"
            & $appcert test -appxpackagepath $path -reportoutputpath $xml
            # 0 = done. Anything else (1 = needs finalizing, negative = an
            # error) is not a result we can read as a pass.
            if ($LASTEXITCODE -ne 0) { throw "appcert test exited with $LASTEXITCODE" }
            if (-not (Test-Path $xml)) { throw "no report at $xml" }
            if (-not (Show-WackVerdict $xml $name)) { $ok = $false }
        } catch {
            Write-Output "::error::WACK ${name}: $($_.Exception.Message -replace '\s+', ' ')"
            $ok = $false
        }
    }
} finally {
    & $appcert reset | Out-Null
}
if (-not $ok) { throw 'WACK: a required test failed, or the kit did not finish (see the errors above)' }
Write-Output 'WACK: every required test passed.'
