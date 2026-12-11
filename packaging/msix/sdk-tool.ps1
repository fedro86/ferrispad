# The newest x64 build of a Windows SDK tool on the runner (makepri,
# makeappx, signtool), for the MSIX scripts. Dot-source it:
#
#   . (Join-Path $PSScriptRoot 'sdk-tool.ps1')
#   $makeappx = Find-SdkTool 'makeappx.exe'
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
