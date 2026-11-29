<#
.SYNOPSIS
    Removes log files older than a given number of days.
#>
param(
    [string]$Path = "C:\logs",
    [int]$Days = 30
)

# Files last written before this date are removed
$cutoff = (Get-Date).AddDays(-$Days)
$old = Get-ChildItem -Path $Path -Filter '*.log' |
    Where-Object { $_.LastWriteTime -lt $cutoff }

function Write-Report([string]$Name, [int]$Count) {
    $body = @"
Hello $env:USERNAME,
$Count files were removed from $Name.
"@
    Write-Output $body
}

if ($old.Count -gt 0) {
    $old | Remove-Item -Force
}
Write-Report -Name $Path -Count $old.Count
