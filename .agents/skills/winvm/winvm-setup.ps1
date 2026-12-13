# winvm: first-logon setup of the base image (run once, by autounattend).
# OpenSSH server with key login only for the test account, no sleep, then
# shut down: winvm.sh build-base waits for that shutdown. On an error the
# machine stays up, so build-base times out and keeps a screenshot.
$ErrorActionPreference = 'Stop'
# The profile is always writable, so the transcript exists even when the
# rest fails (C:\ is not writable without elevation).
Start-Transcript -Path (Join-Path $env:USERPROFILE 'winvm-setup.log')
$src = Split-Path -Parent $MyInvocation.MyCommand.Path
$admin = ([Security.Principal.WindowsPrincipal][Security.Principal.WindowsIdentity]::GetCurrent()).IsInRole(
    [Security.Principal.WindowsBuiltInRole]::Administrator)
if (-not $admin) {
    throw 'winvm-setup.ps1 runs unelevated: the test account is not an administrator'
}

# What the specialize pass did with the account (winvm-account.ps1).
# Setup ignores the exit code of a specialize command, and Windows may
# sign in a sole local account that has no password: so without
# "password set" the setup stops here, before sshd, and the build never
# sees a ready base. (Only an elevated process reads SYSTEM's files in
# C:\Windows\Temp: hence the elevation check first.)
$accountLog = Get-Content -ErrorAction SilentlyContinue 'C:\Windows\Temp\winvm-account.log'
$accountLog
if (-not ($accountLog -match ' password set$')) {
    throw 'winvm-account.ps1 did not set the password (C:\Windows\Temp\winvm-account.log)'
}

# An ARM64 guest's NIC is virtio-net, which Windows has no driver for: the
# unattend CD carries NetKVM (virtio-win, Microsoft-signed), installed
# here, before sshd. An x64 guest's e1000e needs nothing.
$netkvm = Join-Path $src 'netkvm\netkvm.inf'
if (Test-Path $netkvm) {
    Write-Output 'winvm-setup: installing NetKVM (virtio-net) from the CD'
    pnputil.exe /add-driver $netkvm /install
    if ($LASTEXITCODE -ne 0 -and $LASTEXITCODE -ne 3010) { throw "pnputil NetKVM failed: $LASTEXITCODE" }
    $nic = $null
    for ($i = 0; $i -lt 60 -and -not $nic; $i++) {
        $nic = Get-NetAdapter -ErrorAction SilentlyContinue | Where-Object { $_.InterfaceDescription -match 'VirtIO' }
        if (-not $nic) { Start-Sleep -Seconds 1 }
    }
    if (-not $nic) { throw 'NetKVM installed, but no VirtIO network adapter came up' }
    Write-Output "winvm-setup: network adapter: $($nic.InterfaceDescription) ($($nic.Status))"
}

# An ARM64 guest's screen is virtio-gpu, which Windows has no driver for
# either: viogpudo (virtio-win, Microsoft-signed) from the CD. The
# specialize pass installed it already; this checks that it
# drives the screen, since without it every run's screen is blank. It
# installs it only if not: pnputil exits 3 for a driver that is already
# up to date (T0200's first build stopped here on that).
$viogpudo = Join-Path $src 'viogpudo\viogpudo.inf'
if (Test-Path $viogpudo) {
    $gpu = Get-CimInstance Win32_VideoController | Where-Object { $_.Name -match 'VirtIO GPU' }
    if ($gpu) {
        Write-Output "winvm-setup: viogpudo is installed already: $($gpu.Name)"
    } else {
        Write-Output 'winvm-setup: installing viogpudo (virtio-gpu) from the CD'
        pnputil.exe /add-driver $viogpudo /install
        if ($LASTEXITCODE -ne 0 -and $LASTEXITCODE -ne 3010) { throw "pnputil viogpudo failed: $LASTEXITCODE" }
    }
    $gpu = $null
    for ($i = 0; $i -lt 60 -and -not $gpu; $i++) {
        $gpu = Get-CimInstance Win32_VideoController |
            Where-Object { $_.Name -match 'VirtIO GPU' -and $_.Status -eq 'OK' }
        if (-not $gpu) { Start-Sleep -Seconds 1 }
    }
    if (-not $gpu) { throw 'viogpudo installed, but the VirtIO GPU does not drive the screen' }
    Write-Output "winvm-setup: display: $($gpu.Name), $($gpu.CurrentHorizontalResolution)x$($gpu.CurrentVerticalResolution)"
}

# OpenSSH comes from the MSI on the unattend CD: the guest has no network
# way out (build-base downloads the MSI on the host, at a pinned checksum).
Write-Output 'winvm-setup: elevated; installing the OpenSSH server from the CD'
if (-not (Get-Service -Name sshd -ErrorAction SilentlyContinue)) {
    $msi = Join-Path $src 'openssh.msi'
    $p = Start-Process -FilePath msiexec.exe -Wait -PassThru `
        -ArgumentList @('/i', "`"$msi`"", '/qn', '/norestart', '/l*v', (Join-Path $env:USERPROFILE 'winvm-openssh-msi.log'))
    if ($p.ExitCode -ne 0) { throw "msiexec openssh.msi failed: $($p.ExitCode)" }
}
Set-Service -Name sshd -StartupType Automatic
Start-Service -Name sshd   # writes the host keys and sshd_config

$cfg = 'C:\ProgramData\ssh\sshd_config'
$text = Get-Content -Raw $cfg
$text = $text -replace '(?m)^#?\s*PasswordAuthentication\s+\S+', 'PasswordAuthentication no'
$text = $text -replace '(?m)^#?\s*PubkeyAuthentication\s+\S+', 'PubkeyAuthentication yes'
if ($text -notmatch '(?m)^PasswordAuthentication no') { $text += "`r`nPasswordAuthentication no`r`n" }
Set-Content -Path $cfg -Value $text -Encoding ascii

# The test account is an administrator: its key goes to the shared file,
# readable by Administrators and SYSTEM only, or sshd ignores it.
$ak = 'C:\ProgramData\ssh\administrators_authorized_keys'
Copy-Item -Path (Join-Path $src 'winvm.pub') -Destination $ak -Force
icacls.exe $ak /inheritance:r /grant '*S-1-5-32-544:F' /grant '*S-1-5-18:F' | Out-Null

if (-not (Get-NetFirewallRule -Name 'winvm-sshd' -ErrorAction SilentlyContinue)) {
    New-NetFirewallRule -Name 'winvm-sshd' -DisplayName 'OpenSSH (winvm)' -Enabled True `
        -Direction Inbound -Protocol TCP -LocalPort 22 -Action Allow | Out-Null
}
Restart-Service -Name sshd

Write-Output "sshd: $((Get-Service -Name sshd).Status)"

powercfg.exe /hibernate off
powercfg.exe /change standby-timeout-ac 0
powercfg.exe /change monitor-timeout-ac 0

# autounattend sets PreventDeviceEncryption in the specialize pass. A disk
# that BitLocker encrypts anyway would make every run rewrite it into its
# overlay, so the base must not be built on one.
$bde = (manage-bde.exe -status C: | Select-String 'Conversion Status').ToString()
Write-Output "BitLocker C: $bde"
if ($bde -notmatch 'Fully Decrypted') {
    throw "BitLocker is encrypting C: ($bde): device encryption was not prevented"
}

# No plaintext secret stays in the base. Setup keeps copies of the unattend
# file (Panther\unattend.xml, unattend-original.xml), and its UnattendGC log
# records the specialize commands, password included. Autologon reads the
# password from an LSA secret, so a registry DefaultPassword is not needed
# either; build-base's verification scans for the password (winvm-scan.ps1).
Remove-Item -Force -ErrorAction SilentlyContinue 'C:\Windows\Panther\unattend*.xml'
Remove-Item -Recurse -Force -ErrorAction SilentlyContinue 'C:\Windows\Panther\UnattendGC'
Remove-ItemProperty -Path 'HKLM:\SOFTWARE\Microsoft\Windows NT\CurrentVersion\Winlogon' `
    -Name DefaultPassword -ErrorAction SilentlyContinue
Write-Output 'winvm-setup: removed the unattend copies and their log'

Write-Output 'winvm-setup: done, shutting down'
Stop-Transcript
shutdown.exe /s /t 5 /f
