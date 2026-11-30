# winvm: the password scan of build-base's verification boot. winvm.sh
# sends this script on stdin, after two lines that set $password and
# $canary, so the password is in no command line. It writes the canary
# into C:\Windows\Temp, then reads every file under the roots below as
# bytes and looks for both strings, in ASCII/UTF-8 and in UTF-16LE.
# findstr was not enough: given several folders it stopped early without
# an error, and it skips UTF-16 files.
#
# It also reads the values of the Winlogon key, where Setup can leave an
# autologon DefaultPassword in plaintext.
#
# Output, one item per line: "hit <path>" for a file or registry value
# holding either string, "skip <target>" for a file it could not read (a
# loaded registry hive, say) or a folder it could not list, "root <path>
# files=<n>" per root, then "scan files=<read> skipped=<n>". winvm.sh
# requires the canary's file to be the only hit.
$ErrorActionPreference = 'Continue'
$canaryFile = 'C:\Windows\Temp\winvm-canary.txt'
Set-Content -Path $canaryFile -Value $canary -Encoding ascii

$roots = @('C:\Windows\Panther', 'C:\Windows\System32\Sysprep', 'C:\Windows\Setup',
    'C:\Windows\debug', 'C:\Windows\Temp', 'C:\Users\winvm')
# Latin-1 maps each byte to one char, so a byte search is a string search.
$latin1 = [Text.Encoding]::GetEncoding(28591)
$patterns = foreach ($s in @($password, $canary)) {
    $s
    $latin1.GetString([Text.Encoding]::Unicode.GetBytes($s))
}

$read = 0; $skipped = 0
$files = foreach ($r in $roots) {
    $enumErr = $null
    $found = @(Get-ChildItem -LiteralPath $r -Recurse -File -Force -ErrorAction SilentlyContinue -ErrorVariable enumErr)
    foreach ($e in $enumErr) { $skipped++; "skip $($e.TargetObject)" | Write-Host }
    "root $r files=$($found.Count)" | Write-Host
    $found
}
foreach ($f in $files) {
    try {
        # Shared read: logs that a running process holds open for writing
        # (Panther\UnattendGC's, for one) are read too. Only files opened
        # exclusively, like loaded registry hives, are skipped.
        $fs = [IO.File]::Open($f.FullName, 'Open', 'Read', 'ReadWrite, Delete')
        try {
            $ms = New-Object IO.MemoryStream
            $fs.CopyTo($ms)
            $text = $latin1.GetString($ms.ToArray())
        } finally { $fs.Dispose() }
    } catch {
        $skipped++
        "skip $($f.FullName)"
        continue
    }
    $read++
    foreach ($p in $patterns) {
        if ($text.Contains($p)) { "hit $($f.FullName)"; break }
    }
}
$winlogon = 'HKLM:\SOFTWARE\Microsoft\Windows NT\CurrentVersion\Winlogon'
$values = Get-ItemProperty -LiteralPath $winlogon
foreach ($v in $values.PSObject.Properties) {
    if ($v.Name -like 'PS*') { continue }
    foreach ($p in @($password, $canary)) {
        if ("$($v.Value)".Contains($p)) { "hit $winlogon\$($v.Name)"; break }
    }
}

"scan files=$read skipped=$skipped"
