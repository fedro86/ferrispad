# winvm: set the test account's password, as SYSTEM, in the specialize pass
# (run by autounattend from the unattend CD, after the inline commands that
# create the account and make it an administrator). The password comes
# from a file next to this script, never from a command line: Setup logs
# the command lines it runs in Panther\UnattendGC\setupact.log, and writes
# that log again at shutdown, after winvm-setup.ps1 has removed it.
#
# It logs each step, never the password, to C:\Windows\Temp\winvm-account.log.
$ErrorActionPreference = 'Stop'
$log = 'C:\Windows\Temp\winvm-account.log'
function Note($text) { Add-Content -Path $log -Value "$(Get-Date -Format o) $text" }

try {
    $dir = Split-Path -Parent $MyInvocation.MyCommand.Path
    $user = (Get-Content -Raw (Join-Path $dir 'winvm-user.txt')).Trim()
    $password = (Get-Content -Raw (Join-Path $dir 'winvm-password.txt')).Trim()
    Note "account '$user': setting its password"
    $account = [ADSI]"WinNT://./$user,user"
    $account.SetPassword($password)
    $account.SetInfo()
    Note 'password set'
    $groups = @($account.Groups() | ForEach-Object { $_.GetType().InvokeMember('Name', 'GetProperty', $null, $_, $null) })
    Note "groups: $($groups -join ', ')"
} catch {
    Note "failed: $($_.Exception.Message)"
    exit 1
}
