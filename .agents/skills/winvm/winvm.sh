#!/usr/bin/env bash
# winvm: a headless Windows 11 test VM under QEMU (KVM on Linux x86_64,
# hvf on macOS arm64). Build an unattended
# base image once, then boot throwaway copies of it, copy files in and out
# and run commands over SSH. Self-contained: it knows nothing about the
# project that uses it.
#
#   winvm.sh build-base --iso <Win11.iso> [--force]
#   winvm.sh up [--view] | down | status
#   winvm.sh view                    # a person only: see and use the VM (T0152)
#   winvm.sh run <command…>          # remote exit code and output
#   winvm.sh put <local> <remote>    # e.g. C:\t\t.exe
#   winvm.sh get <remote> <local>
#   winvm.sh verify-base             # the base still matches its checksum
#   winvm.sh upgrade-base            # ARM64: add viogpudo to an older base (T0200)
#   winvm.sh print-cmd build|up|view [iso]  # the exact command line, not run
#   winvm.sh --selftest              # the barriers, without booting Windows
#   GUI, in the logged-on desktop session (T0141):
#   winvm.sh launch <exe> [args…] | explorer-open <path>
#   winvm.sh shot <out.png> | windows | wait-window <regex> [seconds]
#   winvm.sh focus <regex> [seconds] | foreground   # give / show the keyboard
#   winvm.sh close <regex>                           # WM_CLOSE, from the session
#   winvm.sh console-host terminal|conhost           # where cmd windows open
#   winvm.sh key <combo>… | type <text> | click|dclick|rclick|move X Y
#   winvm.sh scenario <scenario.sh> <outdir> [--app <local exe>]
#   winvm.sh montage <before> <after> <outdir> [labels] | fetch-build <ref> <outdir>
#
# Barriers: the VM must never reach the user's desktop or network. Every
# QEMU start goes through qemu_args() and start_vm(), which --selftest
# checks:
#   1. no display at all: -nodefaults -display none, no VNC, no SPICE, no
#      monitor or serial on stdio. The guest's screen exists only inside
#      QEMU, reachable through QMP on a Unix socket in the run's directory.
#      The one exception is `view` (`up --view`), for a person at a
#      terminal: one VNC server on a Unix socket in that same directory,
#      never on TCP, and a viewer only with a TTY and no agent marker;
#   2. a cleared environment (env -i): no DISPLAY, WAYLAND_DISPLAY,
#      WAYLAND_SOCKET or session bus, and a private, empty XDG_RUNTIME_DIR;
#   3. one process group (setsid; perl's POSIX::setsid on macOS) for swtpm
#      and QEMU, killed by `down`,
#      which then checks that nothing of the run is left;
#   4. user-mode networking whose only forward is 127.0.0.1:<port> to the
#      guest's SSH; no shared folders;
#   5. a run writes to a qcow2 overlay, never to the base, which is
#      read-only once built.
#
# Environment: WINVM_HOME (default ~/.local/share/winvm, outside any repo),
# WINVM_CPUS (4), WINVM_MEM (6G), WINVM_DISK (64G), WINVM_TIMEOUT (600 s
# per command), WINVM_BUILD_HOURS (2: a hard bound on the install),
# WINVM_KEEP_FAILED (1: a failed build keeps its base for diagnosis),
# WINVM_EDITION ("Windows 11 Pro"), WINVM_OVMF_DIR (the firmware: OVMF with
# Secure Boot on Linux, default nixpkgs#OVMFFull.fd; edk2's aarch64 build
# on macOS, default Homebrew qemu's share/qemu), WINVM_NIX_FLAGS (extra
# flags for `nix shell`/`nix build`, e.g. "--inputs-from ." to pin nixpkgs),
# WINVM_SCREEN (WIDTHxHEIGHT, e.g. 1920x1080: the screen a run boots
# with; default 1280x800).
#
# Hosts (T0195): Linux x86_64 with KVM (an x64 Windows base), and macOS
# arm64 with Apple's Hypervisor framework (an ARM64 Windows base). The
# host profile comes from uname; WINVM_PROFILE=linux-x86_64|darwin-arm64
# overrides it for print-cmd only. On Linux, tools missing from PATH are
# taken from nixpkgs with `nix shell`; on macOS they come from Homebrew
# (brew install qemu swtpm xorriso socat).
#
# bash 4 or later (macOS ships 3.2 as /bin/bash): re-run with a newer one.
if [ -z "${BASH_VERSINFO:-}" ] || [ "${BASH_VERSINFO[0]}" -lt 4 ]; then
  for b in /opt/homebrew/bin/bash /usr/local/bin/bash; do
    [ -x "$b" ] && exec "$b" "$0" "$@"
  done
  echo "winvm: needs bash 4 or later (macOS: brew install bash)" >&2
  exit 1
fi
# -E: the ERR trap of build-base (a diagnostic line) fires inside the
# functions it calls too.
set -Eeuo pipefail

HERE=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
WINVM_HOME=${WINVM_HOME:-$HOME/.local/share/winvm}
BASE=$WINVM_HOME/base
RUN=$WINVM_HOME/run
CPUS=${WINVM_CPUS:-4}
MEM=${WINVM_MEM:-6G}
DISK_SIZE=${WINVM_DISK:-64G}
SCREEN=${WINVM_SCREEN:-}
CMD_TIMEOUT=${WINVM_TIMEOUT:-600}
EDITION=${WINVM_EDITION:-Windows 11 Pro}
# It goes into autounattend.xml through sed: letters, digits, spaces and
# ". _ -" only.
[[ $EDITION =~ ^[A-Za-z0-9\ ._-]+$ ]] || { echo "winvm: WINVM_EDITION may hold only letters, digits, spaces and . _ -" >&2; exit 1; }
GUEST_USER=winvm
read -r -a NIX_FLAGS <<< "${WINVM_NIX_FLAGS:-}"

die() { echo "winvm: $*" >&2; exit 1; }
log() { echo "winvm: $*" >&2; }

# ---------------------------------------------------------------------------
# Tools
# ---------------------------------------------------------------------------

# The host profile (T0195): the QEMU, firmware, devices and guest
# architecture for this host. linux-x86_64: KVM and an x64 Windows;
# darwin-arm64: Apple's Hypervisor framework (hvf) and an ARM64 Windows,
# which runs at native speed there (an x64 guest would be emulated).
host_profile() {
  case $(uname -s)/$(uname -m) in
    Linux/x86_64) echo linux-x86_64 ;;
    Darwin/arm64) echo darwin-arm64 ;;
    *) echo "unsupported:$(uname -s)/$(uname -m)" ;;
  esac
}
PROFILE=$(host_profile)
# set_profile NAME: the variables that differ between the profiles.
set_profile() {
  PROFILE=$1
  case $PROFILE in
    linux-x86_64)
      QEMU_BIN=qemu-system-x86_64 GUEST_ARCH=amd64
      TOOLS=(qemu-system-x86_64 qemu-img swtpm xorriso socat jq ssh scp ssh-keygen ssh-keyscan curl sha256sum script perl timeout)
      TIMEOUT=(timeout)
      ;;
    darwin-arm64)
      QEMU_BIN=qemu-system-aarch64 GUEST_ARCH=arm64
      # setsid, timeout and flock are not on macOS: perl (in the base
      # system) stands in for them (HOST_SETSID_PL and the two below).
      TOOLS=(qemu-system-aarch64 qemu-img swtpm xorriso socat jq ssh scp ssh-keygen ssh-keyscan curl shasum script perl)
      TIMEOUT=(perl -e "$HOST_TIMEOUT_PL")
      ;;
    *) return 1 ;;
  esac
  # The guest's OpenSSH pins, in this shell: build-base checks the MSI
  # against them after openssh_msi's $(…) subshell has gone.
  guest_pins
}

# Re-run inside `nix shell` when a tool is missing (once). On macOS the
# tools come from Homebrew.
ensure_tools() {
  local t missing=()
  set_profile "$PROFILE" || die "unsupported host ${PROFILE#unsupported:}: winvm runs on Linux x86_64 (KVM) or macOS arm64 (hvf)"
  for t in "${TOOLS[@]}"; do command -v "$t" >/dev/null || missing+=("$t"); done
  [[ ${#missing[@]} -eq 0 ]] && return 0
  if [[ $PROFILE == darwin-arm64 ]]; then
    die "missing tools: ${missing[*]} (brew install qemu swtpm xorriso socat jq)"
  fi
  [[ -z ${WINVM_IN_NIX:-} ]] || die "missing even inside nix shell: ${missing[*]}"
  command -v nix >/dev/null || die "missing tools (${missing[*]}) and no nix"
  log "taking ${missing[*]} from nixpkgs"
  exec nix shell "${NIX_FLAGS[@]}" nixpkgs#qemu_kvm nixpkgs#swtpm nixpkgs#xorriso \
    nixpkgs#socat nixpkgs#jq nixpkgs#openssh nixpkgs#curl nixpkgs#coreutils nixpkgs#util-linux nixpkgs#perl --command env WINVM_IN_NIX=1 bash "$0" "$@"
}

# OVMF with Secure Boot and Microsoft's keys enrolled (OVMF_VARS.ms.fd).
ovmf_dir() {
  if [[ -n ${WINVM_OVMF_DIR:-} ]]; then
    echo "$WINVM_OVMF_DIR"
  else
    local out
    out=$(nix build "${NIX_FLAGS[@]}" --no-link --print-out-paths nixpkgs#OVMFFull.fd) \
      || die "cannot get OVMF from nixpkgs; set WINVM_OVMF_DIR"
    echo "$out/FV"
  fi
}

# firmware -> FW_CODE (read-only) and FW_VARS (the template each base and
# run copies). Linux: OVMF with Secure Boot and Microsoft's keys. macOS:
# edk2's aarch64 build that Homebrew's qemu ships (share/qemu), which has
# no Secure Boot keys enrolled; the unattend's LabConfig bypass covers
# Windows 11's check, and with no Secure Boot BitLocker does not start
# device encryption by itself (PreventDeviceEncryption is set anyway).
firmware() {
  local dir
  case $PROFILE in
    linux-x86_64)
      dir=$(ovmf_dir); FW_CODE=$dir/OVMF_CODE.fd FW_VARS=$dir/OVMF_VARS.ms.fd ;;
    darwin-arm64)
      if [[ -n ${WINVM_OVMF_DIR:-} ]]; then dir=$WINVM_OVMF_DIR
      else
        local q; q=$(command -v qemu-system-aarch64) || die "no qemu-system-aarch64 (brew install qemu)"
        dir=$(cd "$(dirname "$q")/../share/qemu" 2>/dev/null && pwd) || die "no share/qemu beside $q; set WINVM_OVMF_DIR"
      fi
      FW_CODE=$dir/edk2-aarch64-code.fd FW_VARS=$dir/edk2-arm-vars.fd ;;
  esac
  [[ -f $FW_CODE && -f $FW_VARS ]] || die "no firmware: $FW_CODE / $FW_VARS (set WINVM_OVMF_DIR)"
}

# Host tools that differ: macOS has no setsid, timeout or flock, and its
# sha256sum has no -c. perl stands in for them there; the launcher's
# setsid is perl's on both hosts (see launcher).
# HOST_SETSID_PL (perl -e … CMD…): CMD leads a process group of its own,
# under the same pid, never a forked child: in a new session (setsid), or,
# when it already leads its group (a job under set -m, where setsid would
# fail), in that group as it is.
# shellcheck disable=SC2016  # perl code: its $ are perl's
HOST_SETSID_PL='use POSIX (); if (getpgrp() != $$) { POSIX::setsid() > 0 or die "setsid: $!" } exec { $ARGV[0] } @ARGV or die "exec $ARGV[0]: $!"'
# HOST_TIMEOUT_PL (perl -e … SECONDS CMD…), macOS's TIMEOUT: as GNU timeout,
# exit 124 when it ran out, and a TERM, INT or HUP passed on to CMD.
# shellcheck disable=SC2016  # perl code: its $ are perl's
HOST_TIMEOUT_PL='my $t = shift; my $p = fork() // die "fork: $!"; if (!$p) { exec { $ARGV[0] } @ARGV or exit 127 } my %n = (TERM => 15, INT => 2, HUP => 1); for my $s (keys %n) { $SIG{$s} = sub { kill $s, $p; waitpid($p, 0); exit 128 + $n{$s} } } $SIG{ALRM} = sub { kill "TERM", $p; sleep 2; kill "KILL", $p; waitpid($p, 0); exit 124 }; alarm $t; waitpid($p, 0); exit($? & 127 ? 128 + ($? & 127) : $? >> 8)'
# HOST_FLOCK_PL (perl -e … FILE CMD…): CMD holding an exclusive lock on FILE.
# shellcheck disable=SC2016  # perl code: its $ are perl's
HOST_FLOCK_PL='use Fcntl qw(:flock); open(my $f, ">>", shift) or die "lock: $!"; flock($f, LOCK_EX) or die "flock: $!"; exec { $ARGV[0] } @ARGV or die "exec: $!"'
# sha256_of FILE -> the hex digest; sha256_check SUM FILE.
sha256_of() {
  if [[ $PROFILE == darwin-arm64 ]]; then shasum -a 256 "$1" | cut -d' ' -f1; else sha256sum "$1" | cut -d' ' -f1; fi
}
sha256_check() { [[ $(sha256_of "$2") == "$1" ]]; }
# A unique-enough stamp for task names (BSD date has no %N).
stamp() { if [[ -n ${EPOCHREALTIME:-} ]]; then printf '%s' "${EPOCHREALTIME/[.,]/}"; else date +%s%N; fi; }
# strip_bom: a UTF-8 byte order mark off the first line of stdin (bytes,
# so BSD sed takes it too).
strip_bom() { LC_ALL=C sed "1s/^$(printf '\357\273\277')//"; }

# OpenSSH for the guest: PowerShell's Win32-OpenSSH MSI, at a pinned
# version and checksum, downloaded on the host (the guest has no way out)
# and kept in $WINVM_HOME/cache. One per guest architecture, from the same
# release (the sha256 values are GitHub's asset digests).
OPENSSH_URL_AMD64=https://github.com/PowerShell/Win32-OpenSSH/releases/download/10.4.0.0p1-Preview/OpenSSH-Win64-v10.4.0.0.msi
OPENSSH_SHA256_AMD64=788d8643464a01eb63640a2fd746f9ed23d106b5a901a35f88dc8cd40e446ac9
OPENSSH_URL_ARM64=https://github.com/PowerShell/Win32-OpenSSH/releases/download/10.4.0.0p1-Preview/OpenSSH-ARM64-v10.4.0.0.msi
OPENSSH_SHA256_ARM64=75fa139d8975eedb706d9180f454e2148af09d417692825f383fe00610b00e21
# The ARM64 guest's network driver: Windows ARM64 drives none of QEMU's
# emulated NICs, so its virtio-net card needs NetKVM, from the virtio-win
# ISO (Fedora's build of Red Hat's drivers), pinned the same way. Only its
# NetKVM\w11\ARM64 folder goes on the unattend CD, with viogpudo\w11\ARM64:
# the display driver for its virtio-gpu (T0200), which Windows has none
# for either.
VIRTIO_WIN_URL=https://fedorapeople.org/groups/virt/virtio-win/direct-downloads/archive-virtio/virtio-win-0.1.302-1/virtio-win-0.1.302.iso
VIRTIO_WIN_SHA256=303f7ae40dad495d6ae474fdc571df58958a4dbc5c37a522d80f9a203867949d
VIRTIO_WIN_NETKVM=/NetKVM/w11/ARM64
VIRTIO_WIN_VIOGPUDO=/viogpudo/w11/ARM64
# The ARM64 build's ramfb (T0200): Setup's screen, which the build's
# screendumps read (build_shot).
BUILD_FB=fb0

# guest_pins -> OPENSSH_URL, OPENSSH_SHA256 for this profile's guest.
guest_pins() {
  if [[ $GUEST_ARCH == arm64 ]]; then
    OPENSSH_URL=$OPENSSH_URL_ARM64 OPENSSH_SHA256=$OPENSSH_SHA256_ARM64
  else
    OPENSSH_URL=$OPENSSH_URL_AMD64 OPENSSH_SHA256=$OPENSSH_SHA256_AMD64
  fi
}

# fetch_pinned URL SHA256 WHAT -> the verified file's path on stdout, from
# $WINVM_HOME/cache (downloaded there first if missing). A file that does
# not match its pin is removed.
fetch_pinned() {
  local url=$1 sum=$2 what=$3 cache=$WINVM_HOME/cache f part
  f=$cache/${url##*/}
  mkdir -p "$cache"
  if [[ ! -f $f ]]; then
    log "downloading ${url##*/} ($what)"
    part=$f.part
    curl -fsSL --proto '=https' --proto-redir '=https' --max-time 1800 -o "$part" "$url" \
      || { rm -f "$part"; die "cannot download $url"; }
    mv "$part" "$f"
  fi
  if ! sha256_check "$sum" "$f"; then
    rm -f "$f"
    die "${f##*/} does not match its pinned sha256; removed it"
  fi
  echo "$f"
}

# The profile's variables, the guest's pins included, for every command
# (ensure_tools refuses an unsupported host).
set_profile "$PROFILE" || true

# openssh_msi -> the verified MSI's path on stdout
openssh_msi() { fetch_pinned "$OPENSSH_URL" "$OPENSSH_SHA256" "the guest's OpenSSH"; }

# virtio_win_iso -> the verified virtio-win ISO's path on stdout
virtio_win_iso() { fetch_pinned "$VIRTIO_WIN_URL" "$VIRTIO_WIN_SHA256" "the ARM64 guest's network and display drivers"; }

# virtio_extract ISO FOLDER DEST INF: FOLDER of the (verified) virtio-win
# ISO into DEST, which must then hold INF.
virtio_extract() {
  local iso=$1 folder=$2 dest=$3 inf=$4
  xorriso -osirrox on -indev "$iso" -extract "$folder" "$dest" >/dev/null 2>&1 \
    || die "cannot extract $folder from ${iso##*/}"
  chmod -R u+w "$dest"
  [[ -f $dest/$inf ]] || die "no $inf in $folder of ${iso##*/}"
}

# ---------------------------------------------------------------------------
# The QEMU command line and environment (checked by --selftest)
# ---------------------------------------------------------------------------

# qemu_args MODE DISK VARS RUNDIR PORT [ISO UNATTEND_ISO] -> QEMU_ARGS
# MODE is "build" (installs from the ISOs onto DISK), "up", or "view": up
# plus one VNC server on RUNDIR/vnc.sock, for `view` (T0152).
qemu_args() {
  local mode=$1 disk=$2 vars=$3 rundir=$4 port=$5 iso=${6:-} uiso=${7:-}
  # The guest reaches nothing, in a build as in a run: restrict=on cuts
  # every outbound connection (LAN, internet, the host's own services
  # through 10.0.2.2), and the SSH forward still comes in. What the guest
  # needs comes from the host: OpenSSH on the unattend CD, files by `put`.
  # (A build with a way out met Windows Update in OOBE: it installed an
  # update and restarted, and the first-logon setup never ran.)
  local net="user,id=net0,hostfwd=tcp:127.0.0.1:$port-:22,restrict=on"
  case $PROFILE in
    linux-x86_64) qemu_args_x86_64 "$@" ;;
    darwin-arm64) qemu_args_arm64 "$@" ;;
    *) die "no QEMU command line for host $PROFILE" ;;
  esac
  # The only display in this file: a VNC server on a Unix socket in the
  # run's own 0700 folder, never on TCP. QEMU can't add one at runtime
  # ("Can not find vnc display" from display-update, QEMU 11.1), so the
  # run starts with it.
  if [[ $mode == view ]]; then
    QEMU_ARGS+=(-vnc "unix:$rundir/vnc.sock")
  fi
  # Test seam for --selftest (never set it by hand).
  case ${WINVM_SELFTEST_MUTATE:-} in
    display) local i a=(); for i in "${QEMU_ARGS[@]}"; do [[ $i == none && ${a[-1]:-} == -display ]] && { unset 'a[-1]'; continue; }; a+=("$i"); done; QEMU_ARGS=("${a[@]}") ;;
    fwd) QEMU_ARGS=("${QEMU_ARGS[@]/hostfwd=tcp:127.0.0.1:/hostfwd=tcp::}") ;;
    disk) local pat="file=$disk" rep="file=$BASE/base.qcow2"; QEMU_ARGS=("${QEMU_ARGS[@]/"$pat"/"$rep"}") ;;
    net) QEMU_ARGS=("${QEMU_ARGS[@]/,restrict=on/}") ;;
  esac
}

# screen_mode -> "WIDTH HEIGHT" from WINVM_SCREEN (default 1280x800), or
# dies on a malformed value.
screen_mode() {
  local s=${SCREEN:-1280x800}
  [[ $s =~ ^([1-9][0-9]{2,3})x([1-9][0-9]{2,3})$ ]] || die "WINVM_SCREEN must be WIDTHxHEIGHT, e.g. 1920x1080 (got: $s)"
  echo "${BASH_REMATCH[1]} ${BASH_REMATCH[2]}"
}

# qemu_args_x86_64 MODE DISK VARS RUNDIR PORT [ISO UNATTEND_ISO]: the Linux
# x86_64 profile's devices (KVM, q35, OVMF with Secure Boot, AHCI, e1000e,
# VGA). $net comes from qemu_args.
qemu_args_x86_64() {
  local mode=$1 disk=$2 vars=$3 rundir=$4 port=$5 iso=${6:-} uiso=${7:-}
  # WINVM_SCREEN: the VGA's preferred mode, which OVMF reads from its EDID
  # and boots with. Windows still shows the base's 1280x800 desktop, scaled,
  # until a program in the session sets the new size (ChangeDisplaySettings).
  local VGA_OPTS=""
  if [[ -n $SCREEN ]]; then
    local w h; read -r w h < <(screen_mode) || exit 1
    # The VGA's memory holds one frame at 4 bytes a pixel: at least 32 MiB,
    # a power of two (3840x2160 fits in 32, 5120x2880 needs 64).
    local need=$(( (w * h * 4 + 1048575) / 1048576 )) mb=32
    while (( mb < need )); do mb=$(( mb * 2 )); done
    VGA_OPTS=",xres=$w,yres=$h,vgamem_mb=$mb"
  fi
  # shellcheck disable=SC2054  # the commas are QEMU's own option syntax
  QEMU_ARGS=(
    -name winvm
    -nodefaults
    -machine q35,smm=on,accel=kvm
    -cpu host -smp "$CPUS" -m "$MEM"
    -global driver=cfi.pflash01,property=secure,value=on
    -global ICH9-LPC.disable_s3=1
    -drive "if=pflash,format=raw,unit=0,readonly=on,file=$FW_CODE"
    -drive "if=pflash,format=raw,unit=1,file=$vars"
    -chardev "socket,id=chrtpm,path=$rundir/swtpm.sock"
    -tpmdev emulator,id=tpm0,chardev=chrtpm
    -device tpm-tis,tpmdev=tpm0
    -device ahci,id=ahci
    -drive "if=none,id=disk0,format=qcow2,file=$disk"
    -device ide-hd,drive=disk0,bus=ahci.0,bootindex=1
    -netdev "$net"
    -device e1000e,netdev=net0
    -device qemu-xhci -device usb-tablet
    -device "VGA$VGA_OPTS"
    -display none -monitor none -serial none -parallel none
    -qmp "unix:$rundir/qmp.sock,server=on,wait=off"
    -pidfile "$rundir/qemu.pid"
  )
  if [[ $mode == build ]]; then
    # shellcheck disable=SC2054  # the commas are QEMU's own option syntax
    QEMU_ARGS+=(
      -drive "if=none,id=cd0,media=cdrom,readonly=on,file=$iso"
      -device ide-cd,drive=cd0,bus=ahci.1,bootindex=0
      -drive "if=none,id=cd1,media=cdrom,readonly=on,file=$uiso"
      -device ide-cd,drive=cd1,bus=ahci.2
    )
  fi
}

# qemu_args_arm64 MODE DISK VARS RUNDIR PORT [ISO UNATTEND_ISO]: the macOS
# arm64 profile's devices (T0195), all of which Windows 11 ARM64 drives
# with its own drivers except the NIC: hvf on the virt machine, edk2's
# aarch64 firmware, the sysbus TPM (tpm-tis-device), NVMe for the disk,
# the CDs as SCSI CD-ROMs on USB (usb-bot), virtio-net (NetKVM from the
# unattend CD), a USB keyboard (virt has no PS/2 one) and tablet, and
# virtio-gpu (T0200): edk2's VirtioGpuDxe drives it before Windows, and
# viogpudo (from the unattend CD too) in Windows; QMP's screendump reads
# it. WINVM_SCREEN (default 1280x800) is its preferred mode (xres/yres,
# which its EDID gives the guest). A build adds ramfb (id fb0): the
# install CD's boot loader stops after 1.4 MB on virtio-gpu alone, and
# Setup draws on ramfb, where the build's screendumps read it.
qemu_args_arm64() {
  local mode=$1 disk=$2 vars=$3 rundir=$4 port=$5 iso=${6:-} uiso=${7:-}
  local w h; read -r w h < <(screen_mode) || exit 1
  # shellcheck disable=SC2054  # the commas are QEMU's own option syntax
  QEMU_ARGS=(
    -name winvm
    -nodefaults
    -machine virt,accel=hvf,highmem=on,gic-version=3
    -cpu host -smp "$CPUS" -m "$MEM"
    -drive "if=pflash,format=raw,unit=0,readonly=on,file=$FW_CODE"
    -drive "if=pflash,format=raw,unit=1,file=$vars"
    -chardev "socket,id=chrtpm,path=$rundir/swtpm.sock"
    -tpmdev emulator,id=tpm0,chardev=chrtpm
    -device tpm-tis-device,tpmdev=tpm0,ppi=off
    -drive "if=none,id=disk0,format=qcow2,file=$disk"
    -device nvme,serial=winvm0,drive=disk0,bootindex=1
    -netdev "$net"
    -device virtio-net-pci,netdev=net0
    -device qemu-xhci,id=xhci -device usb-kbd,bus=xhci.0 -device usb-tablet,bus=xhci.0
    -device "virtio-gpu-pci,xres=$w,yres=$h"
    -display none -monitor none -serial none -parallel none
    -qmp "unix:$rundir/qmp.sock,server=on,wait=off"
    -pidfile "$rundir/qemu.pid"
  )
  if [[ $mode == build ]]; then
    # shellcheck disable=SC2054  # the commas are QEMU's own option syntax
    QEMU_ARGS+=(
      -device ramfb,id=$BUILD_FB
      -drive "if=none,id=cd0,media=cdrom,readonly=on,file=$iso"
      -device usb-bot,id=bot0,bus=xhci.0 -device scsi-cd,bus=bot0.0,drive=cd0,bootindex=0
      -drive "if=none,id=cd1,media=cdrom,readonly=on,file=$uiso"
      -device usb-bot,id=bot1,bus=xhci.0 -device scsi-cd,bus=bot1.0,drive=cd1
    )
  fi
}

# vm_env XDG_DIR -> VM_ENV: the only environment QEMU and swtpm get.
vm_env() {
  VM_ENV=(env -i "HOME=$HOME" "PATH=$PATH" "LANG=C" "XDG_RUNTIME_DIR=$1")
  if [[ ${WINVM_SELFTEST_MUTATE:-} == env ]]; then
    VM_ENV+=("DISPLAY=${DISPLAY:-:0}")
  fi
}

# launcher XDG_DIR -> LAUNCH: the cleared environment, then setsid, so what
# follows runs in a process group of its own, led by the pid the caller
# records, on both hosts. perl's POSIX::setsid does it (HOST_SETSID_PL):
# macOS has no setsid, and util-linux's forks away from that pid when the
# caller has job control on (set -m), leaving the group it would kill.
# --selftest starts a `sleep` through it, with and without set -m, and
# checks that it leads the recorded group.
launcher() {
  vm_env "$1"
  LAUNCH=("${VM_ENV[@]}" perl -e "$HOST_SETSID_PL")
  if [[ ${WINVM_SELFTEST_MUTATE:-} == setsid ]]; then
    LAUNCH=("${VM_ENV[@]}")
  fi
}

# start_vm RUNDIR TPMDIR: swtpm and QEMU in one new process group.
start_vm() {
  local rundir=$1 tpmdir=$2
  # A Unix socket's path has room for 103 bytes on macOS (107 on Linux):
  # say so, rather than QEMU's error after the start.
  (( ${#rundir} + 12 <= 103 )) || die "the run's folder is too long for its sockets ($rundir): use a shorter WINVM_HOME"
  mkdir -m 700 "$rundir/xdg"
  launcher "$rundir/xdg"
  # shellcheck disable=SC2016  # expanded by the inner bash, on purpose
  "${LAUNCH[@]}" bash -c '
    tpm=$1 dir=$2 qemu=$3; shift 3
    swtpm socket --tpm2 --tpmstate "dir=$tpm" \
      --ctrl "type=unixio,path=$dir/swtpm.sock" --terminate \
      --log "file=$dir/swtpm.log" &
    for _ in $(seq 100); do [ -S "$dir/swtpm.sock" ] && break; sleep 0.1; done
    exec "$qemu" "$@"
  ' winvm "$tpmdir" "$rundir" "$QEMU_BIN" "${QEMU_ARGS[@]}" > "$rundir/qemu.log" 2>&1 < /dev/null &
  echo $! > "$rundir/group.pid"
  local _
  for _ in $(seq 100); do
    [[ -s $rundir/qemu.pid ]] && return 0
    kill -0 "$(cat "$rundir/group.pid")" 2>/dev/null || break
    sleep 0.1
  done
  [[ -s $rundir/qemu.pid ]] || { cat "$rundir/qemu.log" >&2; die "QEMU did not start (log above)"; }
}

# stop_group RUNDIR: kill the run's process group and check it is gone.
stop_group() {
  local rundir=$1 pg _
  [[ -s $rundir/group.pid ]] || return 0
  pg=$(cat "$rundir/group.pid")
  [[ $pg =~ ^[0-9]+$ ]] || die "not a process id in $rundir/group.pid: $pg"
  # The group, and its recorded leader by pid as well: stopped between
  # group.pid and its setsid, it is not leading a group yet.
  kill -TERM -- "-$pg" 2>/dev/null || true
  kill -TERM "$pg" 2>/dev/null || true
  for _ in $(seq 50); do group_left "$pg" || return 0; sleep 0.2; done
  kill -KILL -- "-$pg" 2>/dev/null || true
  kill -KILL "$pg" 2>/dev/null || true
  sleep 0.5
  if group_left "$pg"; then
    ps -o pid=,pgid=,command= -p "$( { pgrep -g "$pg"; echo "$pg"; } | paste -sd , -)" >&2 || true
    die "processes of the run are left (above)"
  fi
}

# group_left PG: a process of group PG, or PG itself, is still running.
group_left() { pgrep -g "$1" >/dev/null || kill -0 "$1" 2>/dev/null; }

# remove_tree DIR: delete DIR and everything in it, read-only parts too.
# Only a path below $WINVM_HOME; anything else is refused.
remove_tree() {
  local d=$1
  [[ ! -L $d ]] || die "refusing to remove a symlink: $d"
  [[ -e $d ]] || return 0
  [[ $WINVM_HOME == /* && $WINVM_HOME != / && $d == "$WINVM_HOME"/?* && $d != *..* ]] \
    || die "refusing to remove $d"
  chmod -R u+w "$d"
  find "$d" -mindepth 1 -delete
  rmdir "$d"
}

# build_cleanup STATUS: build-base's EXIT trap. When the build failed, stop
# its VMs, keep the last screen as $WINVM_HOME/failed-build.ppm, and delete
# the build directory (the unattend CD holds the password; the verification
# overlay can grow to tens of GB) and the base, which is not ready. With
# WINVM_KEEP_FAILED=1 the base stays, for diagnosis.
# From build_traps on, a failure of any kind removes what the build made,
# and one that is not a `die` still says where it happened. A signal goes
# through `exit` with its own status: killed by TERM/INT/HUP, bash still
# runs the EXIT trap, but there $? is the last command's status, often 0,
# which build_cleanup takes for a success (a TERM once left the build's
# QEMU running that way).
build_traps() {
  trap 'build_cleanup $?' EXIT
  trap 'log "build-base stopped at line $LINENO: $BASH_COMMAND"' ERR
  trap 'exit 143' TERM
  trap 'exit 130' INT
  trap 'exit 129' HUP
}

build_cleanup() {
  local status=$1 build=$WINVM_HOME/build shot
  (( status == 0 )) && return 0
  # A second signal must not cut the cleanup short.
  trap '' TERM INT HUP
  ( stop_group "$build/verify" ) || true
  ( stop_group "$build" ) || true
  for shot in verify-stuck stuck progress; do
    if [[ -f $build/$shot.ppm ]]; then
      mv -f "$build/$shot.ppm" "$WINVM_HOME/failed-build.ppm"
      break
    fi
  done
  remove_tree "$build"
  if [[ ${WINVM_KEEP_FAILED:-0} == 1 ]]; then
    log "kept the failed base for diagnosis: $BASE (not ready; build-base --force replaces it)"
  else
    remove_tree "$BASE"
    log "removed the failed base and the build directory; last screen: $WINVM_HOME/failed-build.ppm"
  fi
}

# build_shot RUNDIR FILE: a screendump of the install's screen. On the
# ARM64 profile Setup draws on the build's ramfb, not on virtio-gpu
# (console 0), which stays blank until Windows has viogpudo.
build_shot() {
  local dev=""
  [[ $PROFILE == darwin-arm64 ]] && dev=",\"device\":\"$BUILD_FB\""
  qmp "$1" "{\"execute\":\"screendump\",\"arguments\":{\"filename\":\"$2\"$dev}}" >/dev/null 2>&1 || true
}

# qmp RUNDIR JSON: one QMP command on the run's own socket.
qmp() {
  printf '%s\n%s\n' '{"execute":"qmp_capabilities"}' "$2" \
    | socat -t 2 - "UNIX-CONNECT:$1/qmp.sock"
}

free_port() {
  local p
  for p in $(seq 22200 22299); do
    if ! (exec 3<>"/dev/tcp/127.0.0.1/$p") 2>/dev/null; then echo "$p"; return; fi
  done
  die "no free port in 22200-22299"
}

# ---------------------------------------------------------------------------
# SSH
# ---------------------------------------------------------------------------

# The guest's host key is pinned: build-base records it in
# $BASE/known_hosts during the verification boot, under the alias "winvm",
# and every later connection must match it. Another process listening on
# the forwarded port (after a crash, say) is refused.
ssh_opts() {
  SSH_OPTS=(-F /dev/null -i "$BASE/id_ed25519" -o IdentitiesOnly=yes
    -o BatchMode=yes -o HostKeyAlias=winvm -o "UserKnownHostsFile=$BASE/known_hosts"
    -o StrictHostKeyChecking=yes -o LogLevel=ERROR -o ConnectTimeout=10)
}

run_port() { [[ -s $RUN/ssh_port ]] || die "no run is up (winvm.sh up)"; cat "$RUN/ssh_port"; }

# Windows paths as scp wants them: C:\t\t.exe -> C:/t/t.exe
fwd() { printf '%s' "${1//\\//}"; }

cmd_run() {
  [[ $# -gt 0 ]] || die "run: no command"
  local port; port=$(run_port); ssh_opts
  env -u SSH_AUTH_SOCK "${TIMEOUT[@]}" "$CMD_TIMEOUT" \
    ssh "${SSH_OPTS[@]}" -p "$port" "$GUEST_USER@127.0.0.1" -- "$*"
}

cmd_put() {
  [[ $# -eq 2 ]] || die "put <local> <remote>"
  local port win dir; port=$(run_port); ssh_opts
  # The guest's shell is cmd.exe: make the folder with its own `mkdir`
  # (which makes the parents too), on the path with backslashes. A failed
  # mkdir stops here (set -e).
  win=${2//\//\\}
  dir=${win%\\*}
  if [[ $dir != "$win" && -n $dir ]]; then
    cmd_run "if not exist \"$dir\" mkdir \"$dir\""
  fi
  env -u SSH_AUTH_SOCK "${TIMEOUT[@]}" "$CMD_TIMEOUT" \
    scp "${SSH_OPTS[@]}" -P "$port" "$1" "$GUEST_USER@127.0.0.1:$(fwd "$2")"
}

cmd_get() {
  [[ $# -eq 2 ]] || die "get <remote> <local>"
  local port; port=$(run_port); ssh_opts
  env -u SSH_AUTH_SOCK "${TIMEOUT[@]}" "$CMD_TIMEOUT" \
    scp "${SSH_OPTS[@]}" -P "$port" "$GUEST_USER@127.0.0.1:$(fwd "$1")" "$2"
}

# ---------------------------------------------------------------------------
# GUI: the guest's desktop session, its screen and its input (T0141)
# ---------------------------------------------------------------------------
#
# Every screen and input command goes through qmp_session, on the run's own
# QMP socket ($RUN/qmp.sock): nothing else is ever addressed. Programs are
# started in the logged-on desktop session by a scheduled task with an
# Interactive principal, since a program started over SSH runs in a
# session with no desktop.

# qmp_session: QMP commands from stdin, one JSON object per line, in one
# session on the run's socket, a little apart so the guest sees each key.
# Fails on a QMP error.
qmp_session() {
  local sock=$RUN/qmp.sock out line
  [[ -S $sock ]] || die "no QMP socket in $RUN: is a run up? (winvm.sh up)"
  out=$({
    printf '%s\n' '{"execute":"qmp_capabilities"}'
    while IFS= read -r line; do
      printf '%s\n' "$line"
      sleep "${QMP_GAP:-0.04}"
    done
  } | socat -t 1 - "UNIX-CONNECT:$sock") || die "QMP: cannot talk to $sock"
  if grep -q '"error"' <<< "$out"; then
    die "QMP: $(grep -o '"desc": *"[^"]*"' <<< "$out" | head -1)"
  fi
}

# The guest's screen size, read from a screendump's PNG header once per
# run: pointer coordinates are screen pixels.
screen_size() {
  if [[ ! -s $RUN/screen ]]; then
    local png=$RUN/size.png
    rm -f "$png"
    printf '{"execute":"screendump","arguments":{"filename":"%s","format":"png"}}\n' "$png" | qmp_session
    wait_file "$png"
    # IHDR: width and height are the big-endian 32-bit words at bytes 16-23.
    od -An -tu1 -j16 -N8 "$png" \
      | awk '{print $1*16777216+$2*65536+$3*256+$4, $5*16777216+$6*65536+$7*256+$8}' > "$RUN/screen"
    rm -f "$png"
  fi
  read -r SCREEN_W SCREEN_H < "$RUN/screen"
}

wait_file() {
  local _
  for _ in $(seq 100); do [[ -s $1 ]] && return 0; sleep 0.05; done
  die "QEMU wrote no $1"
}

# shot OUT.png: the guest's screen.
cmd_shot() {
  [[ $# -eq 1 ]] || die "shot <out.png>"
  local tmp=$RUN/shot.png
  rm -f "$tmp"
  printf '{"execute":"screendump","arguments":{"filename":"%s","format":"png"}}\n' "$tmp" | qmp_session
  wait_file "$tmp"
  mkdir -p "$(dirname "$1")"
  mv -f "$tmp" "$1"
  echo "$1"
}

# A key name, as xdotool writes it (ctrl, alt, shift, super, Return, Escape,
# Tab, F5, a, 7…), to QEMU's qcode.
qcode() {
  local k=${1,,}
  case $k in
    ctrl|control) echo ctrl ;;
    alt) echo alt ;;
    shift) echo shift ;;
    super|win|meta|cmd) echo meta_l ;;
    return|enter|ret) echo ret ;;
    escape|esc) echo esc ;;
    tab) echo tab ;;
    space|spc) echo spc ;;
    backspace) echo backspace ;;
    delete|del) echo delete ;;
    insert|home|end|up|down|left|right|menu) echo "$k" ;;
    pageup|page_up|prior|pgup) echo pgup ;;
    pagedown|page_down|next|pgdn) echo pgdn ;;
    f[1-9]|f1[0-2]) echo "$k" ;;
    [a-z0-9]) echo "$k" ;;
    minus|equal|comma|dot|slash|semicolon|apostrophe|backslash|grave_accent|bracket_left|bracket_right) echo "$k" ;;
    -) echo minus ;; =) echo equal ;; ,) echo comma ;; .) echo dot ;; /) echo slash ;;
    \;) echo semicolon ;; \') echo apostrophe ;; \\) echo backslash ;; \`) echo grave_accent ;;
    \[) echo bracket_left ;; \]) echo bracket_right ;;
    *) die "unknown key: $1" ;;
  esac
}

# send_key QCODE…: one send-key command, the keys pressed together.
send_key_json() {
  local keys="" k
  for k in "$@"; do keys+="${keys:+,}{\"type\":\"qcode\",\"data\":\"$k\"}"; done
  printf '{"execute":"send-key","arguments":{"keys":[%s]}}\n' "$keys"
}

# key COMBO…: e.g. `key ctrl+s`, `key super+m Return`.
cmd_key() {
  [[ $# -ge 1 ]] || die "key <combo>… (e.g. ctrl+s, alt+F4, Return)"
  local combo part lines="" codes parts
  for combo in "$@"; do
    codes=()
    IFS=+ read -r -a parts <<< "$combo"
    for part in "${parts[@]}"; do codes+=("$(qcode "$part")"); done
    lines+=$(send_key_json "${codes[@]}")$'\n'
  done
  QMP_GAP=0.15 qmp_session <<< "${lines%$'\n'}"
}

# The keys that type one ASCII character on a US keyboard layout.
char_keys() {
  local c=$1
  case $c in
    [a-z0-9]) echo "$c" ;;
    [A-Z]) echo "shift ${c,,}" ;;
    ' ') echo spc ;;
    $'\n') echo ret ;;
    $'\t') echo tab ;;
    -) echo minus ;; =) echo equal ;; ,) echo comma ;; .) echo dot ;; /) echo slash ;;
    \;) echo semicolon ;; \') echo apostrophe ;; \\) echo backslash ;; \`) echo grave_accent ;;
    \[) echo bracket_left ;; \]) echo bracket_right ;;
    '!') echo "shift 1" ;; @) echo "shift 2" ;; '#') echo "shift 3" ;; '$') echo "shift 4" ;;
    %) echo "shift 5" ;; ^) echo "shift 6" ;; '&') echo "shift 7" ;; '*') echo "shift 8" ;;
    '(') echo "shift 9" ;; ')') echo "shift 0" ;; _) echo "shift minus" ;; +) echo "shift equal" ;;
    '{') echo "shift bracket_left" ;; '}') echo "shift bracket_right" ;; '|') echo "shift backslash" ;;
    :) echo "shift semicolon" ;; '"') echo "shift apostrophe" ;; '<') echo "shift comma" ;;
    '>') echo "shift dot" ;; '?') echo "shift slash" ;; '~') echo "shift grave_accent" ;;
    *) return 1 ;;
  esac
}

# type TEXT…: ASCII text, as key presses (the guest's layout is US).
cmd_type() {
  local text=$* lines="" i c keys
  for (( i = 0; i < ${#text}; i++ )); do
    c=${text:i:1}
    keys=$(char_keys "$c") || die "type: no key for $(printf '%q' "$c") (ASCII only)"
    # shellcheck disable=SC2086  # the key list splits on purpose
    lines+=$(send_key_json $keys)$'\n'
  done
  [[ -n $lines ]] && qmp_session <<< "${lines%$'\n'}"
}

# Pointer events on the absolute usb-tablet: screen pixels to 0..32767.
abs_json() {
  local x=$1 y=$2
  [[ $x =~ ^[0-9]+$ && $y =~ ^[0-9]+$ ]] || die "coordinates must be whole pixels: $x $y"
  screen_size
  (( x < SCREEN_W && y < SCREEN_H )) || die "($x, $y) is off the ${SCREEN_W}x$SCREEN_H screen"
  printf '{"execute":"input-send-event","arguments":{"events":[{"type":"abs","data":{"axis":"x","value":%d}},{"type":"abs","data":{"axis":"y","value":%d}}]}}\n' \
    $(( x * 32767 / (SCREEN_W - 1) )) $(( y * 32767 / (SCREEN_H - 1) ))
}
btn_json() {
  printf '{"execute":"input-send-event","arguments":{"events":[{"type":"btn","data":{"down":%s,"button":"%s"}}]}}\n' "$2" "$1"
}

# pointer_at X Y [BUTTON [COUNT]]: the pointer to (X, Y), then COUNT clicks
# of BUTTON (0: a move only). Every line is computed before the session
# opens: abs_json may need a screendump for the screen size, in a QMP
# session of its own, and QEMU serves one session at a time. A producer
# piped into qmp_session would hold that one session while it waits for
# its screendump (T0155).
pointer_at() {
  local x=$1 y=$2 button=${3:-left} count=${4:-1} lines i
  lines=$(abs_json "$x" "$y")$'\n'
  for (( i = 0; i < count; i++ )); do
    lines+=$(btn_json "$button" true)$'\n'$(btn_json "$button" false)$'\n'
  done
  QMP_GAP=0.06 qmp_session <<< "${lines%$'\n'}"
}
cmd_move() { [[ $# -eq 2 ]] || die "move X Y"; pointer_at "$1" "$2" left 0; }
cmd_click() { [[ $# -eq 2 ]] || die "click X Y"; pointer_at "$1" "$2" left 1; }
cmd_dclick() { [[ $# -eq 2 ]] || die "dclick X Y"; pointer_at "$1" "$2" left 2; }
cmd_rclick() { [[ $# -eq 2 ]] || die "rclick X Y"; pointer_at "$1" "$2" right 1; }

# run_ps SCRIPT: a PowerShell script in the guest, over SSH. The script
# goes in on stdin (UTF-8), so no quoting of the host's or of cmd.exe can
# touch it and its length is not bound by cmd's 8191-character command
# line (an -EncodedCommand of the window-listing script went past it).
# Progress records are off: over SSH they come out as CLIXML.
run_ps() {
  printf '$ProgressPreference = %s\r\n%s\r\n' "'SilentlyContinue'" "$1" \
    | cmd_run 'powershell -NoProfile -NonInteractive -Command "[Console]::InputEncoding = [Text.Encoding]::UTF8; Invoke-Expression ([Console]::In.ReadToEnd())"'
}

# A PowerShell single-quoted string.
# PowerShell ends a single-quoted string at ' and at the typographic
# quotes U+2018–U+201B as well (‘ ’ ‚ ‛): each is doubled, so a name like
# "John’s notes.txt" stays one string.
ps_quote() {
  local s=$1
  s=${s//\'/\'\'}
  s=${s//‘/‘‘}; s=${s//’/’’}; s=${s//‚/‚‚}; s=${s//‛/‛‛}
  printf "'%s'" "$s"
}

# One argument on a Windows command line, as CommandLineToArgvW reads it
# back: quoted when it is empty or holds a space, a tab or a double quote.
# Inside quotes, backslashes before a " are doubled and the " escaped, and
# trailing backslashes are doubled before the closing quote; other
# backslashes stay as they are.
win_arg() {
  local a=$1 out='"' n=0 i c
  if [[ -n $a && $a != *[[:space:]\"]* ]]; then
    printf '%s' "$a"
    return
  fi
  for (( i = 0; i < ${#a}; i++ )); do
    c=${a:i:1}
    if [[ $c == \\ ]]; then
      (( n += 1 ))
    elif [[ $c == \" ]]; then
      out+=$(printf '%*s' $(( 2 * n + 1 )) '' | tr ' ' '\\')\"
      n=0
    else
      (( n > 0 )) && out+=$(printf '%*s' "$n" '' | tr ' ' '\\')
      out+=$c
      n=0
    fi
  done
  (( n > 0 )) && out+=$(printf '%*s' $(( 2 * n )) '' | tr ' ' '\\')
  printf '%s"' "$out"
}

# in_session EXE ARGS [WAIT]: start EXE in the desktop session, the way the
# user starting it there would (unelevated), through a scheduled task with
# an Interactive principal. With WAIT=1, wait for it to end. The user is
# named with its computer: the base's computer is WINVM and its user
# winvm, so a bare "winvm" does not resolve.
in_session() {
  local exe=$1 args=$2 wait=${3:-0} name dir=""
  name="winvm-$(stamp)"
  [[ $exe == *\\* ]] && dir=${exe%\\*}
  run_ps "\$ErrorActionPreference = 'Stop'
\$a = New-ScheduledTaskAction -Execute $(ps_quote "$exe")$([[ -n $args ]] && printf ' -Argument %s' "$(ps_quote "$args")")$([[ -n $dir ]] && printf ' -WorkingDirectory %s' "$(ps_quote "$dir")")
\$p = New-ScheduledTaskPrincipal -UserId \"\$env:COMPUTERNAME\\$GUEST_USER\" -LogonType Interactive -RunLevel Limited
\$s = New-ScheduledTaskSettingsSet -AllowStartIfOnBatteries -DontStopIfGoingOnBatteries -ExecutionTimeLimit ([TimeSpan]::Zero)
Register-ScheduledTask -TaskName '$name' -Action \$a -Principal \$p -Settings \$s -Force | Out-Null
Start-ScheduledTask -TaskName '$name'
if ($wait) {
  \$t = 0
  do { Start-Sleep -Milliseconds 200; \$t++ } while ((Get-ScheduledTask -TaskName '$name').State -eq 'Running' -and \$t -lt 150)
  Unregister-ScheduledTask -TaskName '$name' -Confirm:\$false
}"
}

# launch EXE [ARGS…]: start a program in the desktop session.
cmd_launch() {
  [[ $# -ge 1 ]] || die "launch <exe> [args…]"
  local exe=$1 args="" a
  shift
  for a in "$@"; do args+="${args:+ }$(win_arg "$a")"; done
  in_session "$exe" "$args"
}

# explorer-open PATH: what a double-click in Explorer does: the file opens
# in the app registered for its type.
cmd_explorer_open() {
  [[ $# -eq 1 ]] || die "explorer-open <path>"
  in_session 'C:\Windows\explorer.exe' "$(win_arg "$1")"
}

# windows: the desktop's visible top-level windows, one per line, as
# "win<TAB>title<TAB>left,top,right,bottom" (screen pixels), or "min…"
# for a minimized one. Read in the session by a
# task with no window of its own (conhost --headless), so it takes no focus.
WINDOWS_LIST='C:\Users\Public\winvm-windows.txt'
WINDOWS_FG='C:\Users\Public\winvm-foreground.txt'
cmd_windows() {
  list_windows
  cmd_run "type $WINDOWS_LIST" | tr -d '\r' | strip_bom
}

# foreground: the foreground window, as "fg<TAB>title<TAB>rect<TAB>pid=N
# process active=Class:title focus=Class:title" (its thread's active
# window and the window with the Win32 keyboard focus, from
# GetGUIThreadInfo); "fg<TAB>(none)" when there is none. Read the same way
# as `windows`.
cmd_foreground() {
  list_windows
  cmd_run "type $WINDOWS_FG" | tr -d '\r' | strip_bom
}

# list_windows: run the lister in the session; it writes WINDOWS_LIST and
# WINDOWS_FG.
list_windows() {
  local list=$WINDOWS_LIST fg=$WINDOWS_FG lister='C:\Users\Public\winvm-windows.ps1' script
  script="Add-Type -TypeDefinition @'
using System; using System.Text; using System.Collections.Generic; using System.Runtime.InteropServices;
public static class WinvmWindows {
  delegate bool Each(IntPtr h, IntPtr l);
  [DllImport(\"user32.dll\")] static extern bool EnumWindows(Each f, IntPtr l);
  [DllImport(\"user32.dll\")] static extern bool IsWindowVisible(IntPtr h);
  [DllImport(\"user32.dll\")] static extern bool IsIconic(IntPtr h);
  [DllImport(\"user32.dll\", CharSet = CharSet.Unicode)] static extern int GetWindowText(IntPtr h, StringBuilder s, int n);
  [StructLayout(LayoutKind.Sequential)] struct Rect { public int L, T, R, B; }
  [DllImport(\"user32.dll\")] static extern bool GetWindowRect(IntPtr h, out Rect r);
  [DllImport(\"user32.dll\")] static extern IntPtr GetForegroundWindow();
  [DllImport(\"user32.dll\")] static extern uint GetWindowThreadProcessId(IntPtr h, out uint pid);
  [DllImport(\"user32.dll\", CharSet = CharSet.Unicode)] static extern int GetClassName(IntPtr h, StringBuilder s, int n);
  [StructLayout(LayoutKind.Sequential)] struct GuiInfo {
    public int Size, Flags; public IntPtr Active, Focus, Capture, MenuOwner, MoveSize, Caret; public Rect CaretRect;
  }
  [DllImport(\"user32.dll\")] static extern bool GetGUIThreadInfo(uint tid, ref GuiInfo g);
  static string Describe(IntPtr h) {
    if (h == IntPtr.Zero) return \"(none)\";
    var c = new StringBuilder(256); var t = new StringBuilder(256);
    GetClassName(h, c, 256); GetWindowText(h, t, 256);
    return c.ToString() + \":\" + t.ToString();
  }
  public static string Foreground() {
    var h = GetForegroundWindow();
    var s = new StringBuilder(512);
    Rect b;
    if (h == IntPtr.Zero || !GetWindowRect(h, out b)) return \"fg\\t(none)\\t\";
    GetWindowText(h, s, 512);
    uint pid; uint tid = GetWindowThreadProcessId(h, out pid);
    var g = new GuiInfo(); g.Size = Marshal.SizeOf(typeof(GuiInfo));
    string extra = \"\";
    if (GetGUIThreadInfo(tid, ref g)) extra = \" active=\" + Describe(g.Active) + \" focus=\" + Describe(g.Focus);
    string proc = \"?\";
    try { proc = System.Diagnostics.Process.GetProcessById((int)pid).ProcessName; } catch {}
    return \"fg\\t\" + s.ToString() + \"\\t\" + b.L + \",\" + b.T + \",\" + b.R + \",\" + b.B + \"\\tpid=\" + pid + \" \" + proc + extra;
  }
  public static List<string> All() {
    var r = new List<string>();
    EnumWindows((h, l) => {
      if (IsWindowVisible(h)) {
        var s = new StringBuilder(512);
        Rect b;
        if (GetWindowText(h, s, 512) > 0 && GetWindowRect(h, out b))
          r.Add((IsIconic(h) ? \"min\" : \"win\") + \"\\t\" + s.ToString() + \"\\t\" + b.L + \",\" + b.T + \",\" + b.R + \",\" + b.B);
      }
      return true;
    }, IntPtr.Zero);
    return r;
  }
}
'@
[WinvmWindows]::All() | Set-Content -Encoding UTF8 $(ps_quote "$list")
[WinvmWindows]::Foreground() | Set-Content -Encoding UTF8 $(ps_quote "$fg")"
  # The lister goes to a file (through run_ps's stdin), and the task runs
  # that file: no script on any command line.
  run_ps "Set-Content -Encoding UTF8 -Path $(ps_quote "$lister") -Value $(ps_quote "$script")
Remove-Item -Force -ErrorAction SilentlyContinue $(ps_quote "$list"), $(ps_quote "$fg")" >/dev/null
  in_session 'C:\Windows\System32\conhost.exe' "--headless powershell.exe -NoProfile -NonInteractive -ExecutionPolicy Bypass -File $lister" 1 >/dev/null
}

# wait-window REGEX [SECONDS]: wait until a visible window's title matches
# REGEX (extended, as bash's =~), and print that line.
cmd_wait_window() {
  [[ $# -ge 1 && $# -le 2 ]] || die "wait-window <title regex> [seconds]"
  local re=$1 limit=${2:-30} start=$SECONDS line title
  while (( SECONDS - start < limit )); do
    while IFS= read -r line; do
      title=${line#*$'\t'}; title=${title%$'\t'*}
      if [[ $title =~ $re ]]; then
        echo "$line"
        return 0
      fi
    done < <(cmd_windows)
    sleep 1
  done
  log "no window matches /$re/ after $limit s; visible:"
  cmd_windows >&2
  return 1
}

# console-host terminal|conhost: which host a console program (cmd,
# PowerShell) opens in for the test user, so a scenario does not depend on
# Windows' "Let Windows decide" default: Windows Terminal, or the classic
# console. It sets HKCU\Console\%%Startup (through PowerShell: cmd would
# read the %% as a variable).
cmd_console_host() {
  [[ $# -eq 1 ]] || die "console-host terminal|conhost"
  local console terminal
  case $1 in
    terminal) console='{2EACA947-7F5F-4CFA-BA87-8F7FBEEFBE69}'; terminal='{E12CFF52-A866-4C77-9A90-F570A7AA2C6B}' ;;
    conhost) console='{B23D10C0-E52E-411E-9D5B-C09FDF709C7D}'; terminal=$console ;;
    *) die "console-host terminal|conhost" ;;
  esac
  run_ps "\$ErrorActionPreference = 'Stop'
\$k = 'HKCU:\\Console\\%%Startup'
New-Item -Path \$k -Force | Out-Null
Set-ItemProperty -Path \$k -Name DelegationConsole -Value '$console'
Set-ItemProperty -Path \$k -Name DelegationTerminal -Value '$terminal'" >/dev/null
}

# close_script PATTERN-FILE RESULT-FILE: the closer's PowerShell, which
# reads the pattern and writes what it closed (checked by --selftest).
close_script() {
  local pattern=$1 result=$2
  printf '%s\n' "Add-Type -TypeDefinition @'
using System; using System.Text; using System.Runtime.InteropServices; using System.Text.RegularExpressions;
public static class WinvmClose {
  delegate bool Each(IntPtr h, IntPtr l);
  [DllImport(\"user32.dll\")] static extern bool EnumWindows(Each f, IntPtr l);
  [DllImport(\"user32.dll\")] static extern bool IsWindowVisible(IntPtr h);
  [DllImport(\"user32.dll\", CharSet = CharSet.Unicode)] static extern int GetWindowText(IntPtr h, StringBuilder s, int n);
  [DllImport(\"user32.dll\")] static extern bool PostMessage(IntPtr h, uint m, IntPtr w, IntPtr l);
  public static string First(string pattern) {
    Regex re;
    try { re = new Regex(pattern, RegexOptions.None, TimeSpan.FromSeconds(2)); }
    catch (ArgumentException e) { return \"ERROR invalid regex: \" + e.Message; }
    string done = null;
    EnumWindows((h, l) => {
      if (!IsWindowVisible(h)) return true;
      var s = new StringBuilder(512);
      bool hit;
      try { hit = GetWindowText(h, s, 512) > 0 && re.IsMatch(s.ToString()); }
      catch (RegexMatchTimeoutException) { done = \"ERROR regex timed out\"; return false; }
      if (hit) {
        PostMessage(h, 0x0010, IntPtr.Zero, IntPtr.Zero); done = s.ToString(); return false;
      }
      return true;
    }, IntPtr.Zero);
    return done ?? \"\";
  }
}
'@
[WinvmClose]::First(((Get-Content -Raw -Encoding UTF8 $(ps_quote "$pattern")) -replace '[\r\n]+$', '')) | Set-Content -Encoding UTF8 $(ps_quote "$result")"
}

# close REGEX: ask the first visible window whose title matches (a .NET
# regex, matched with a 2 s timeout; an invalid one is reported) to close
# (WM_CLOSE, what its close button does), from inside the desktop session:
# over SSH the session's window titles cannot be seen, so `taskkill /fi
# "windowtitle eq …"` finds nothing. Prints the title it closed; fails
# when none matches.
cmd_close() {
  [[ $# -eq 1 ]] || die "close <title regex>"
  local closer='C:\Users\Public\winvm-close.ps1' pattern='C:\Users\Public\winvm-close.txt' result='C:\Users\Public\winvm-closed.txt' script out
  script=$(close_script "$pattern" "$result")
  run_ps "Set-Content -Encoding UTF8 -Path $(ps_quote "$closer") -Value $(ps_quote "$script")
Set-Content -Encoding UTF8 -Path $(ps_quote "$pattern") -Value $(ps_quote "$1")
Remove-Item -Force -ErrorAction SilentlyContinue $(ps_quote "$result")" >/dev/null
  in_session 'C:\Windows\System32\conhost.exe' "--headless powershell.exe -NoProfile -NonInteractive -ExecutionPolicy Bypass -File $closer" 1 >/dev/null
  out=$(cmd_run "type $result" 2>/dev/null | tr -d '\r' | strip_bom)
  [[ -n $out ]] || { log "close: no visible window matches /$1/"; return 1; }
  [[ $out != ERROR* ]] || { log "close: ${out#ERROR }: /$1/"; return 1; }
  echo "closed: $out"
}

# focus REGEX [SECONDS]: give the keyboard to the first visible window
# whose title matches, by clicking its title bar (QMP input is real
# input, so Windows lets it take the foreground; a program started by
# `launch` does not get it by itself, and keys typed before would go
# elsewhere). The click lands on a part of the title bar that no window
# above it covers (`windows` lists them top first), away from the caption
# buttons; if the whole bar is covered, on an uncovered point inside the
# window; with none, it fails rather than click another window.
cmd_focus() {
  [[ $# -ge 1 && $# -le 2 ]] || die "focus <title regex> [seconds]"
  local re=$1 limit=${2:-30} start=$SECONDS line title state rect l t r b x y
  local -a above=()
  while (( SECONDS - start < limit )); do
    above=()
    while IFS= read -r line; do
      state=${line%%$'\t'*}; rect=${line##*$'\t'}
      title=${line#*$'\t'}; title=${title%$'\t'*}
      if [[ $title =~ $re ]]; then
        [[ $state == win ]] || die "focus: the window is minimized: $line"
        IFS=, read -r l t r b <<< "$rect"
        [[ $l =~ ^-?[0-9]+$ && $t =~ ^-?[0-9]+$ && $r =~ ^-?[0-9]+$ ]] || die "focus: no rectangle in: $line"
        (( t < 0 )) && t=0   # a maximized window starts at -8
        y=$(( t + 15 ))
        for (( x = r - 160; x >= l + 20; x -= 30 )); do
          title_point_free "$x" "$y" "${above[@]}" || continue
          pointer_at "$x" "$y" left 1
          return 0
        done
        # The whole title bar is covered: an uncovered point inside the
        # window activates it too (in an editor it also moves the caret).
        for (( y = b - 30; y >= t + 60; y -= 40 )); do
          for (( x = r - 30; x >= l + 30; x -= 40 )); do
            title_point_free "$x" "$y" "${above[@]}" || continue
            log "focus: the title bar is covered; clicking inside the window at $x,$y"
            pointer_at "$x" "$y" left 1
            return 0
          done
        done
        die "focus: /$re/ is covered by other windows: $line"
      fi
      # `windows` lists titled windows only: an untitled menu or flyout
      # above the target is not in this list, so a click could land on it.
      [[ $state == win ]] && above+=("$rect")
    done < <(cmd_windows)
    sleep 1
  done
  log "no window matches /$re/ after $limit s; visible:"
  cmd_windows >&2
  return 1
}

# title_point_free X Y RECT…: X,Y lies in none of the rectangles.
title_point_free() {
  local x=$1 y=$2 rect l t r b
  shift 2
  for rect in "$@"; do
    IFS=, read -r l t r b <<< "$rect"
    (( x >= l && x < r && y >= t && y < b )) && return 1
  done
  return 0
}

# scenario SCRIPT OUTDIR [--app LOCAL.exe]: up, run SCRIPT's scenario()
# with the helpers below, down. With --app, the program is put into the
# guest first, as $APP.
# scenario_traps: a scenario ends with `down`, also when it fails or is
# stopped by TERM/INT/HUP, and a second signal does not cut the `down`
# short. (The signals go through `exit` as in build_traps, so the EXIT
# trap sees their status, not the last command's.)
scenario_traps() {
  trap 'trap "" TERM INT HUP; [[ -z ${SCENARIO_PID:-} ]] || kill_tree "$SCENARIO_PID"; cmd_down' EXIT
  trap 'exit 143' TERM
  trap 'exit 130' INT
  trap 'exit 129' HUP
}

# kill_tree PID: TERM PID and everything below it, children first.
kill_tree() {
  local c
  for c in $(pgrep -P "$1" 2>/dev/null); do kill_tree "$c"; done
  kill -TERM "$1" 2>/dev/null || true
}

cmd_scenario() {
  [[ $# -eq 2 || $# -eq 4 ]] || die "scenario <scenario.sh> <outdir> [--app <local exe>]"
  local scen=$1 out=$2 app=""
  [[ $# -eq 4 ]] && { [[ $3 == --app ]] || die "scenario: unknown argument $3"; app=$4; }
  [[ -f $scen ]] || die "no scenario $scen"
  [[ -z $app || -f $app ]] || die "no app $app"
  [[ ! -e $RUN ]] || die "a run is up; scenario boots its own (winvm.sh down)"
  mkdir -p "$out"
  out=$(cd "$out" && pwd)
  # The agent marker: nothing a scenario starts can open a viewer.
  export WINVM_AGENT=1
  cmd_up
  scenario_traps
  APP=""
  if [[ -n $app ]]; then
    APP='C:\app\'"$(basename "$app")"
    cmd_put "$app" "$APP"
  fi
  # The scenario's helpers: the commands above, and `shot NAME`.
  # shellcheck disable=SC2317  # called by the scenario
  {
    shot() { cmd_shot "$out/$1.png"; }
    key() { cmd_key "$@"; }
    type_text() { cmd_type "$@"; }
    click() { cmd_click "$@"; }
    dclick() { cmd_dclick "$@"; }
    rclick() { cmd_rclick "$@"; }
    move() { cmd_move "$@"; }
    launch() { cmd_launch "$@"; }
    explorer_open() { cmd_explorer_open "$@"; }
    wait_window() { cmd_wait_window "$@"; }
    focus() { cmd_focus "$@"; }
    close() { cmd_close "$@"; }
    foreground() { cmd_foreground; }
    console_host() { cmd_console_host "$@"; }
    windows() { cmd_windows; }
    run() { cmd_run "$@"; }
    put() { cmd_put "$@"; }
    get() { cmd_get "$@"; }
  }
  # shellcheck source=/dev/null
  source "$scen"
  declare -F scenario >/dev/null || die "$scen defines no scenario()"
  # In the background, so a TERM is handled at once (bash runs a trap only
  # after a foreground pipeline ends, but interrupts `wait`).
  ( scenario 2>&1 | tee "$out/scenario.log"; exit "${PIPESTATUS[0]}" ) &
  SCENARIO_PID=$!
  wait "$SCENARIO_PID" || die "the scenario failed (log: $out/scenario.log)"
  SCENARIO_PID=
}

# montage BEFORE_DIR AFTER_DIR OUTDIR [BEFORE_LABEL AFTER_LABEL]: one
# labelled before|after image per shot found in both folders.
cmd_montage() {
  [[ $# -eq 3 || $# -eq 5 ]] || die "montage <before dir> <after dir> <outdir> [before label] [after label]"
  local before=$1 after=$2 out=$3 lb=${4:-before} la=${5:-after} b n
  local -a im=()
  if ! command -v magick >/dev/null; then
    [[ $PROFILE != darwin-arm64 ]] || die "montage needs ImageMagick: brew install imagemagick"
    im=(nix shell "${NIX_FLAGS[@]}" nixpkgs#imagemagick --command)
  fi
  mkdir -p "$out"
  for b in "$before"/*.png; do
    n=$(basename "$b" .png)
    [[ -f $after/$n.png ]] || { log "no after shot for $n"; continue; }
    "${im[@]}" montage -pointsize 22 -background '#d8dde3' \
      -label "$lb" "$b" -label "$la" "$after/$n.png" \
      -tile 2x1 -geometry '+12+12' "$out/$n-compare.png"
    "${im[@]}" magick "$out/$n-compare.png" -resize '1600x>' -strip "$out/$n-compare.png"
    echo "$out/$n-compare.png"
  done
}

# fetch-build REF OUTDIR: download the Windows build a CI run made for REF
# (a branch, a commit SHA or pr/<n>), with gh. WINVM_FETCH_WORKFLOW (ci.yml)
# and WINVM_FETCH_ARTIFACT (*windows*) choose the run and the artifact.
cmd_fetch_build() {
  [[ $# -eq 2 ]] || die "fetch-build <branch | sha | pr/N> <outdir>"
  command -v gh >/dev/null || die "fetch-build needs gh"
  local ref=$1 out=$2 wf=${WINVM_FETCH_WORKFLOW:-ci.yml} pat=${WINVM_FETCH_ARTIFACT:-*windows*} sha run name digest
  # An empty outdir: a stale artifact must not be found as this one.
  if [[ -e $out ]]; then
    [[ -d $out && -z $(ls -A "$out") ]] || die "fetch-build: $out is not an empty folder"
  fi
  # Always one commit: a PR's head, a SHA, or a branch's head now. The
  # build is that commit's, never an older run of the branch.
  if [[ $ref == pr/* ]]; then
    sha=$(gh pr view "${ref#pr/}" --json headRefOid --jq .headRefOid) || die "no PR ${ref#pr/}"
  else
    sha=$(gh api "repos/{owner}/{repo}/commits/$ref" --jq .sha) || die "no commit for $ref"
  fi
  [[ $sha =~ ^[0-9a-f]{40}$ ]] || die "fetch-build: $ref did not resolve to a commit ($sha)"
  run=$(gh run list --workflow "$wf" --commit "$sha" --status success --limit 1 --json databaseId --jq '.[0].databaseId')
  [[ -n $run ]] || die "no successful $wf run for $ref at $sha (yet)"
  log "run $run for $sha"
  while IFS=$'\t' read -r name digest; do
    # shellcheck disable=SC2053  # $pat is a glob on purpose
    [[ $name == $pat ]] && log "artifact $name ${digest:-(no digest)}"
  done < <(gh api "repos/{owner}/{repo}/actions/runs/$run/artifacts" --jq '.artifacts[] | [.name, (.digest // "")] | @tsv')
  mkdir -p "$out"
  gh run download "$run" --pattern "$pat" --dir "$out" || die "no artifact matching $pat in run $run"
  find "$out" -name '*.exe' -print
}

# ---------------------------------------------------------------------------
# build-base
# ---------------------------------------------------------------------------

# password_scan PORT PASSWORD: run winvm-scan.ps1 in the guest, with the
# password and a fresh canary (random, not a secret) on stdin before it,
# so neither is in an argv on the host (other local users could read it
# with ps). The canary's file must be the only hit: a scan that finds
# nothing at all proves nothing. Like password_check, it runs only in the
# verification boot (script block logging may record the script).
# Prints the hits, the skipped files and the counts.
password_scan() {
  local port=$1 password=$2 canary out hits
  canary="winvm-canary-$(head -c 12 /dev/urandom | od -An -tx1 | tr -d ' \n')"
  out=$( { printf "\$password = '%s'\r\n\$canary = '%s'\r\n" "$password" "$canary"; cat "$HERE/winvm-scan.ps1"; } \
      | env -u SSH_AUTH_SOCK ssh "${SSH_OPTS[@]}" -o ConnectTimeout=5 -p "$port" "$GUEST_USER@127.0.0.1" -- \
        'powershell -NoProfile -NonInteractive -Command "Invoke-Expression ([Console]::In.ReadToEnd())"' 2>&1 \
      | tr -d '\r' | grep -E '^(hit|skip|root|scan) ' || true)
  echo "$out"
  hits=$(grep '^hit ' <<< "$out" || true)
  [[ $out == *$'\n'"scan files="* || $out == "scan files="* ]] && [[ $hits == 'hit C:\Windows\Temp\winvm-canary.txt' ]]
}

# winlogon_check PORT: autologon keeps its password as the LSA secret
# DefaultPassword (encrypted in the SECURITY hive, SYSTEM only), which it
# needs at every boot for the console session. A plaintext DefaultPassword
# value in the Winlogon key must not exist. Prints AutoAdminLogon,
# AutoLogonCount and DefaultUserName for the record; fails if the
# plaintext value is there.
winlogon_check() {
  local port=$1 key='HKLM\SOFTWARE\Microsoft\Windows NT\CurrentVersion\Winlogon' out
  out=$(env -u SSH_AUTH_SOCK ssh "${SSH_OPTS[@]}" -o ConnectTimeout=5 -p "$port" "$GUEST_USER@127.0.0.1" -- \
      "reg query \"$key\"" 2>&1 | tr -d '\r' \
      | awk '$1 ~ /^(AutoAdminLogon|AutoLogonCount|DefaultUserName|DefaultPassword)$/ {print $1 "=" ($3 == "" ? "(empty)" : $3)}' || true)
  # Never print a DefaultPassword's value.
  if [[ -z $out ]]; then
    echo "no answer from the guest"
  else
    echo "$(grep -v '^DefaultPassword=' <<< "$out" | tr '\n' ' ')$(grep -q '^DefaultPassword=' <<< "$out" && echo 'DefaultPassword=PRESENT' || echo 'DefaultPassword=absent')"
  fi
  # The guest must say "absent" itself: an ssh failure is not an answer.
  local probe
  probe=$(env -u SSH_AUTH_SOCK ssh "${SSH_OPTS[@]}" -o ConnectTimeout=5 -p "$port" "$GUEST_USER@127.0.0.1" -- \
      "reg query \"$key\" /v DefaultPassword >nul 2>&1 && echo present || echo absent" 2>/dev/null | tr -d '\r ' || true)
  [[ $probe == absent ]]
}

# password_check PORT PASSWORD: the test account must log on with its
# password, and not with an empty one. LogonUser answers 1326 (wrong
# password) for an account that has a password, and 1327 (blank password
# restriction) for one that has none. The script goes in on stdin, so the
# password is on no command line; PowerShell's script block logging may
# still record it in the guest's event log. So it runs only in the
# verification boot, whose overlay is thrown away, never in a run. Prints the verdict; fails unless it is
# "password=True empty=False/1326".
password_check() {
  local port=$1 password=$2 out
  out=$(env -u SSH_AUTH_SOCK ssh "${SSH_OPTS[@]}" -o ConnectTimeout=5 -p "$port" "$GUEST_USER@127.0.0.1" -- \
      powershell -NoProfile -NonInteractive -Command - 2>&1 <<EOF | tr -d '\r' | grep '^password=' || true
\$sig = '[DllImport("advapi32.dll", SetLastError = true, CharSet = CharSet.Unicode)] public static extern bool LogonUser(string u, string d, string p, int t, int v, out System.IntPtr h); [DllImport("kernel32.dll")] public static extern bool CloseHandle(System.IntPtr h);'
\$w = Add-Type -MemberDefinition \$sig -Name Logon -Namespace Winvm -PassThru
\$h = [IntPtr]::Zero
\$good = \$w::LogonUser('$GUEST_USER', '.', '$password', 2, 0, [ref]\$h); if (\$good) { [void]\$w::CloseHandle(\$h) }
\$empty = \$w::LogonUser('$GUEST_USER', '.', '', 2, 0, [ref]\$h); \$err = [Runtime.InteropServices.Marshal]::GetLastWin32Error(); if (\$empty) { [void]\$w::CloseHandle(\$h) }
"password=\$good empty=\$empty/\$err"
exit
EOF
)
  echo "$out"
  [[ $out == "password=True empty=False/1326" ]]
}

cmd_build_base() {
  local iso="" force=0
  while [[ $# -gt 0 ]]; do
    case $1 in
      --iso) iso=$2; shift 2 ;;
      --force) force=1; shift ;;
      *) die "build-base: unknown argument $1" ;;
    esac
  done
  [[ -f $iso ]] || die "build-base: --iso <Windows 11 ISO> is required"
  [[ ! -e $RUN ]] || die "a run is up; winvm.sh down first"
  if [[ -e $BASE/base.qcow2 ]]; then
    [[ $force == 1 ]] || die "a base exists in $BASE (--force rebuilds it)"
  fi
  # Everything that can fail before the install comes first: the
  # firmware and each pinned download (the ARM64 guest's NIC driver is
  # 840 MB). Only then does the old base go, so a failure leaves it as it
  # was (checked by --selftest).
  local msi virtio=""
  msi=$(openssh_msi)
  firmware
  if [[ $GUEST_ARCH == arm64 ]]; then
    virtio=$(virtio_win_iso)
  fi
  remove_tree "$BASE"

  umask 077
  mkdir -p "$BASE" "$BASE/tpm"
  local build=$WINVM_HOME/build
  remove_tree "$build"
  rm -f "$WINVM_HOME/failed-build.ppm"
  mkdir -p "$build/cd"
  build_traps

  ssh-keygen -q -t ed25519 -N '' -C winvm -f "$BASE/id_ed25519"
  local password
  password="Wv$(head -c 32 /dev/urandom | base64 | tr -dc 'A-Za-z0-9' | head -c 20)9"
  printf '%s\n' "$password" > "$BASE/password"
  sed -e "s/@USER@/$GUEST_USER/g" -e "s/@PASSWORD@/$password/g" \
    -e "s/@EDITION@/$EDITION/g" -e "s/@ARCH@/$GUEST_ARCH/g" "$HERE/autounattend.xml.in" > "$build/cd/autounattend.xml"
  cp "$HERE/winvm-setup.ps1" "$build/cd/winvm-setup.ps1"
  cp "$HERE/winvm-account.ps1" "$build/cd/winvm-account.ps1"
  printf '%s' "$GUEST_USER" > "$build/cd/winvm-user.txt"
  printf '%s' "$password" > "$build/cd/winvm-password.txt"
  cp "$BASE/id_ed25519.pub" "$build/cd/winvm.pub"
  cp "$msi" "$build/cd/openssh.msi"
  sha256_check "$OPENSSH_SHA256" "$build/cd/openssh.msi" \
    || die "the OpenSSH MSI on the unattend CD does not match its pinned sha256"
  if [[ -n $virtio ]]; then
    # NetKVM for Windows 11 ARM64; winvm-setup.ps1 installs it (pnputil)
    # before sshd.
    virtio_extract "$virtio" "$VIRTIO_WIN_NETKVM" "$build/cd/netkvm" netkvm.inf
    # viogpudo, the virtio-gpu display driver (T0200): the specialize pass
    # and winvm-setup.ps1 install it, bound to the virtio-gpu device the
    # build has next to its ramfb, the same one every run boots with.
    virtio_extract "$virtio" "$VIRTIO_WIN_VIOGPUDO" "$build/cd/viogpudo" viogpudo.inf
  fi
  xorriso -as mkisofs -quiet -J -R -V WINVM -o "$build/unattend.iso" "$build/cd"

  qemu-img create -q -f qcow2 "$BASE/base.qcow2" "$DISK_SIZE"
  install -m 600 "$FW_VARS" "$BASE/OVMF_VARS.fd"

  local port; port=$(free_port)
  qemu_args build "$BASE/base.qcow2" "$BASE/OVMF_VARS.fd" "$build" "$port" "$iso" "$build/unattend.iso"
  log "installing Windows into $BASE/base.qcow2 (headless; this takes a while)"
  start_vm "$build" "$BASE/tpm"

  # "Press any key to boot from CD or DVD": press Enter only until the
  # boot manager has read Windows PE from the CD (well over 50 MB), then
  # stop. A key pressed later lands in Setup's own window: on the first
  # build, late presses opened its Support link and its Cancel dialog.
  local i cd_read=0
  for i in $(seq 120); do
    cd_read=$(qmp "$build" '{"execute":"query-blockstats"}' 2>/dev/null \
      | jq -r 'select(.return | type == "array") | .return[] | select(.device == "cd0") | .stats.rd_bytes' 2>/dev/null || true)
    (( ${cd_read:-0} > 50000000 )) && break
    qmp "$build" '{"execute":"send-key","arguments":{"keys":[{"type":"qcode","data":"ret"}]}}' >/dev/null 2>&1 || true
    sleep 0.5
  done
  log "booted from the ISO (read ${cd_read:-0} bytes); no more key presses"

  # Wait for the guest to power off (winvm-setup.ps1's last step).
  local start=$SECONDS limit=$(( ${WINVM_BUILD_HOURS:-2} * 3600 )) qpid next_shot=$SECONDS
  qpid=$(cat "$build/qemu.pid")
  while kill -0 "$qpid" 2>/dev/null; do
    if (( SECONDS - start > limit )); then
      build_shot "$build" "$build/stuck.ppm"
      stop_group "$build"
      die "the install did not finish in ${WINVM_BUILD_HOURS:-2} h; last screen: $WINVM_HOME/failed-build.ppm"
    fi
    if (( SECONDS >= next_shot )); then
      build_shot "$build" "$build/progress.ppm"
      log "still installing ($(( (SECONDS - start) / 60 )) min; screen: $build/progress.ppm)"
      next_shot=$(( SECONDS + 300 ))
    fi
    sleep 10
  done
  stop_group "$build"

  # The guest powered itself off. Before the base counts as ready, boot it
  # once from a throwaway overlay and check that SSH answers: a setup that
  # failed inside the guest must not leave a "ready" base behind.
  log "verifying the base: boot it, wait for SSH, stop it"
  local vdir=$build/verify vport ok=0 vstart
  mkdir -p "$vdir"
  qemu-img create -q -f qcow2 -F qcow2 -b "$BASE/base.qcow2" "$vdir/overlay.qcow2"
  install -m 600 "$BASE/OVMF_VARS.fd" "$vdir/OVMF_VARS.fd"
  cp -r "$BASE/tpm" "$vdir/tpm"
  vport=$(free_port)
  qemu_args up "$vdir/overlay.qcow2" "$vdir/OVMF_VARS.fd" "$vdir" "$vport"
  start_vm "$vdir" "$vdir/tpm"
  ssh_opts
  vstart=$SECONDS
  # First contact: record the new guest's host key (the port is this
  # build's own, and the guest was installed a minute ago), then talk to it
  # only through the pinned key. The guest's SSH shell is cmd.exe already:
  # the command is `ver`, not `cmd /c ver` (a nested cmd gets the quoting
  # wrong and fails).
  local scanned
  while (( SECONDS - vstart < ${WINVM_BOOT_TIMEOUT:-900} )); do
    # Until sshd answers, ssh-keyscan fails: that is not an error here.
    scanned=$(ssh-keyscan -T 5 -t ed25519 -p "$vport" 127.0.0.1 2>/dev/null | awk '$2 == "ssh-ed25519" {print "winvm", $2, $3; exit}') || scanned=""
    if [[ -n $scanned ]]; then
      printf '%s\n' "$scanned" > "$BASE/known_hosts"
      if env -u SSH_AUTH_SOCK ssh "${SSH_OPTS[@]}" -o ConnectTimeout=5 -p "$vport" \
          "$GUEST_USER@127.0.0.1" -- ver >/dev/null 2>&1; then
        ok=1
        break
      fi
    fi
    sleep 5
  done
  if (( ! ok )); then
    qmp "$vdir" "{\"execute\":\"screendump\",\"arguments\":{\"filename\":\"$build/verify-stuck.ppm\"}}" >/dev/null 2>&1 || true
    stop_group "$vdir"
    die "the installed base gives no SSH (not marked ready); screen: $WINVM_HOME/failed-build.ppm"
  fi
  # BitLocker device encryption would rewrite the whole disk into every
  # run's overlay: the base must boot with C: fully decrypted.
  local bde
  bde=$(env -u SSH_AUTH_SOCK ssh "${SSH_OPTS[@]}" -o ConnectTimeout=5 -p "$vport" \
      "$GUEST_USER@127.0.0.1" -- manage-bde -status C: 2>&1 | tr -d '\r' | grep 'Conversion Status' || true)
  # The status alone can read "Fully Decrypted" just before encryption
  # starts, so the policy that prevents it must be set too.
  local prevent
  prevent=$(env -u SSH_AUTH_SOCK ssh "${SSH_OPTS[@]}" -o ConnectTimeout=5 -p "$vport" \
      "$GUEST_USER@127.0.0.1" -- reg query 'HKLM\SYSTEM\CurrentControlSet\Control\BitLocker' \
      /v PreventDeviceEncryption 2>&1 | tr -d '\r' | grep PreventDeviceEncryption || true)
  if [[ $bde != *"Fully Decrypted"* || $prevent != *0x1 ]]; then
    stop_group "$vdir"
    die "the installed base encrypts its disk (${bde:-no BitLocker status}; ${prevent:-PreventDeviceEncryption unset}; not marked ready)"
  fi
  # No plaintext secret in the base: Setup's copies of the unattend file
  # and its logs held the password; winvm-setup.ps1 removes them.
  # password_scan reads Setup's folders, Windows' temp folder and the test
  # user's profile. It runs before password_check, so it does not look at
  # what that check leaves.
  local scan
  if ! scan=$(password_scan "$vport" "$password"); then
    stop_group "$vdir"
    die "the password scan did not come out clean (only the canary may hit; not marked ready): ${scan//$'\n'/; }"
  fi
  log "password scan: ${scan//$'\n'/; }"
  # The account's password is set: never an administrator without one.
  local pw
  if ! pw=$(password_check "$vport" "$password"); then
    stop_group "$vdir"
    die "the test account's password is not what build-base set (${pw:-no answer}; not marked ready)"
  fi
  log "password check: $pw"
  # No plaintext autologon password in the registry (the LSA secret stays:
  # autologon reads it at every boot).
  local wl
  if ! wl=$(winlogon_check "$vport"); then
    stop_group "$vdir"
    die "the Winlogon key holds a plaintext DefaultPassword ($wl; not marked ready)"
  fi
  log "winlogon: $wl"
  # For the record: what the guest's setup said (the account script's log
  # is copied into it) and how the OpenSSH MSI ended.
  local line
  while IFS= read -r line; do log "guest: $line"; done < <(
    env -u SSH_AUTH_SOCK ssh "${SSH_OPTS[@]}" -o ConnectTimeout=5 -p "$vport" "$GUEST_USER@127.0.0.1" -- \
      "type C:\\Users\\$GUEST_USER\\winvm-setup.log & type C:\\Users\\$GUEST_USER\\winvm-openssh-msi.log" 2>/dev/null \
      | tr -d '\r' | grep -E 'account|password set|groups:|winvm-setup:|sshd:|BitLocker|Installation success or error status' || true)
  # The desktop session: autologon (from an LSA secret, not the registry)
  # must bring the test user's console session up, for GUI tests.
  local session="" _
  for _ in $(seq 24); do
    session=$(env -u SSH_AUTH_SOCK ssh "${SSH_OPTS[@]}" -o ConnectTimeout=5 -p "$vport" \
        "$GUEST_USER@127.0.0.1" -- query user 2>&1 | tr -d '\r' | grep -i "^ *$GUEST_USER *console .*Active" || true)
    [[ -n $session ]] && break
    sleep 5
  done
  if [[ -z $session ]]; then
    stop_group "$vdir"
    die "the installed base logs nobody on at the console (not marked ready)"
  fi
  stop_group "$vdir"

  # The unattend CD holds the password: it goes with the build directory.
  remove_tree "$build"
  sha256_of "$BASE/base.qcow2" > "$BASE/base.sha256"
  chmod 444 "$BASE/base.qcow2" "$BASE/OVMF_VARS.fd" "$BASE/base.sha256" "$BASE/known_hosts"
  chmod -R a-w "$BASE/tpm"
  trap - EXIT ERR TERM INT HUP
  log "base ready: $BASE ($(( (SECONDS - start) / 60 )) min)"
}

# print-cmd build|up|view: the exact environment and command line a start would
# use, from the same functions, without starting anything.
cmd_print() {
  local mode=${1:-up}
  # WINVM_PROFILE: print another host's command line (nothing is started).
  if [[ -n ${WINVM_PROFILE:-} ]]; then
    set_profile "$WINVM_PROFILE" || die "WINVM_PROFILE: linux-x86_64 or darwin-arm64"
  fi
  set_profile "$PROFILE" || die "unsupported host ${PROFILE#unsupported:}"
  if [[ -n ${WINVM_PROFILE:-} && $WINVM_PROFILE != "$(host_profile)" ]]; then
    FW_CODE="<$PROFILE firmware code>"
  else
    firmware
  fi
  case $mode in
    build) qemu_args build "$BASE/base.qcow2" "$BASE/OVMF_VARS.fd" "$WINVM_HOME/build" 22200 \
             "${2:-<Win11.iso>}" "$WINVM_HOME/build/unattend.iso"
           launcher "$WINVM_HOME/build/xdg" ;;
    up|view) qemu_args "$mode" "$RUN/overlay.qcow2" "$RUN/OVMF_VARS.fd" "$RUN" 22200
        launcher "$RUN/xdg" ;;
    *) die "print-cmd build|up|view" ;;
  esac
  echo "# profile $PROFILE"
  printf '%q ' "${LAUNCH[@]}" bash -c "<swtpm socket --tpm2 … --terminate &; exec $QEMU_BIN \"\$@\">" winvm
  echo
  printf '  %q' "$QEMU_BIN" "${QEMU_ARGS[@]}"
  echo
}

cmd_verify_base() {
  [[ -f $BASE/base.sha256 ]] || die "no base"
  local now; now=$(sha256_of "$BASE/base.qcow2")
  [[ $now == "$(cat "$BASE/base.sha256")" ]] || die "the base changed: $now"
  echo "base unchanged: $now"
}

# upgrade-base (T0200): put viogpudo, the virtio-gpu display driver, into
# an ARM64 base built before build-base installed it, without a rebuild.
# The base itself is never booted: a run boots an overlay on it as `up`
# does, the driver is installed there over SSH and Windows shuts down
# cleanly. The overlay is then committed into an APFS clone of the base
# (cp -c: instant, no extra space), which takes the base's place by a
# rename. A verification boot of the new base must show the VirtIO GPU
# and the desktop session, or the old base is put back.
#
# Autologon: the base holds AutoLogonCount=1, and each boot from it uses
# that one logon (a run sees 0). A boot from a state with 0 turns
# autologon off for good (AutoAdminLogon=0). So before the shutdown the
# count is set back to what the base had: the count seen now, plus one.
cmd_upgrade_base() {
  [[ $# -eq 0 ]] || die "upgrade-base takes no arguments"
  [[ $GUEST_ARCH == arm64 ]] || die "upgrade-base: only an ARM64 base (macOS profile) needs viogpudo"
  [[ ! -e $RUN ]] || die "a run is up; winvm.sh down first"
  cmd_verify_base >/dev/null
  local start=$SECONDS iso drv=$WINVM_HOME/upgrade new=$BASE/base.qcow2.upgrade old=$BASE/base.qcow2.old
  iso=$(virtio_win_iso)
  remove_tree "$drv"
  virtio_extract "$iso" "$VIRTIO_WIN_VIOGPUDO" "$drv" viogpudo.inf
  rm -f "$new"
  [[ ! -e $old ]] || die "upgrade-base: $old is left from an interrupted upgrade: put it back as base.qcow2 or remove it"
  # cmd_up in a subshell: its own traps stay there, and this one's
  # cleanup handles its failure too.
  trap 'upgrade_cleanup $?' EXIT
  trap 'exit 143' TERM
  trap 'exit 130' INT
  trap 'exit 129' HUP
  ( cmd_up ) || die "upgrade-base: the base did not boot"
  # The base must be healthy before anything of it is kept: the desktop
  # session up through autologon, from a count the shutdown can restore.
  console_session || die "upgrade-base: the base logs nobody on at the console; not changing it"
  local count
  count=$(cmd_run 'reg query "HKLM\SOFTWARE\Microsoft\Windows NT\CurrentVersion\Winlogon" /v AutoLogonCount' 2>/dev/null \
    | tr -d '\r' | awk '$1 == "AutoLogonCount" {print $3}' || true)
  local gpu
  gpu=$(run_ps '(Get-CimInstance Win32_VideoController).Name' | tr -d '\r')
  if [[ $gpu == *"VirtIO GPU"* ]]; then
    log "upgrade-base: the base has viogpudo already ($gpu); nothing to do"
    trap - EXIT TERM INT HUP
    cmd_down
    remove_tree "$drv"
    return 0
  fi
  log "upgrade-base: display now: ${gpu:-none}; installing viogpudo"
  local f
  for f in viogpudo.inf viogpudo.sys viogpudo.cat; do
    cmd_put "$drv/$f" "C:\\Windows\\Temp\\winvm-viogpudo\\$f" >/dev/null
  done
  local out rc=0
  out=$(cmd_run 'pnputil /add-driver C:\Windows\Temp\winvm-viogpudo\viogpudo.inf /install' 2>&1 | tr -d '\r') || rc=$?
  # 3010: installed, a restart pending (the shutdown below is one).
  [[ $rc == 0 || $rc == 3010 ]] || die "upgrade-base: pnputil failed ($rc): ${out//$'\n'/; }"
  gpu=$(virtio_gpu_check) || die "upgrade-base: viogpudo is installed, but the VirtIO GPU does not drive the screen"
  log "upgrade-base: display: $gpu"
  cmd_run 'rmdir /s /q C:\Windows\Temp\winvm-viogpudo' >/dev/null 2>&1 || true
  if [[ $count =~ ^0x([0-9a-f]+)$ ]]; then
    count=$(( 16#${BASH_REMATCH[1]} + 1 ))
    cmd_run "reg add \"HKLM\\SOFTWARE\\Microsoft\\Windows NT\\CurrentVersion\\Winlogon\" /v AutoLogonCount /t REG_DWORD /d $count /f" >/dev/null
    log "upgrade-base: AutoLogonCount set back to $count"
  fi
  # A clean shutdown, so the commit holds a consistent disk.
  local qpid i; qpid=$(cat "$RUN/qemu.pid")
  cmd_run 'shutdown /s /t 0' >/dev/null 2>&1 || true
  for i in $(seq 180); do kill -0 "$qpid" 2>/dev/null || break; sleep 1; done
  ! kill -0 "$qpid" 2>/dev/null || die "upgrade-base: Windows did not power off in 180 s"
  stop_group "$RUN"
  # The overlay goes into a clone of the base, which then replaces it.
  cp -c "$BASE/base.qcow2" "$new" 2>/dev/null || cp "$BASE/base.qcow2" "$new"
  chmod u+w "$new"
  qemu-img rebase -q -u -F qcow2 -b "$new" "$RUN/overlay.qcow2"
  qemu-img commit -q "$RUN/overlay.qcow2"
  qemu-img check -q "$new"
  remove_tree "$RUN"
  chmod 444 "$new"
  chmod u+w "$BASE/base.sha256"
  cp "$BASE/base.sha256" "$old.sha256"
  mv "$BASE/base.qcow2" "$old"
  mv "$new" "$BASE/base.qcow2"
  sha256_of "$BASE/base.qcow2" > "$BASE/base.sha256"
  # The verification boot; a failure from here puts the old base back.
  log "upgrade-base: verifying the new base: boot it, the VirtIO GPU, the desktop session"
  ( cmd_up ) || die "upgrade-base: the new base did not boot"
  gpu=$(virtio_gpu_check) || die "upgrade-base: the new base does not drive its screen with viogpudo"
  console_session || die "upgrade-base: the new base logs nobody on at the console"
  cmd_down
  chmod 444 "$BASE/base.sha256"
  rm -f "$old" "$old.sha256"
  trap - EXIT TERM INT HUP
  remove_tree "$drv"
  log "upgrade-base: base ready with viogpudo ($gpu): $BASE ($(( SECONDS - start )) s)"
}

# virtio_gpu_check: on the run, the VirtIO GPU drives the screen (within
# 60 s); prints "<name> <width>x<height>".
virtio_gpu_check() {
  local gpu="" _
  for _ in $(seq 30); do
    gpu=$(run_ps 'Get-CimInstance Win32_VideoController | Where-Object { $_.Name -match "VirtIO GPU" -and $_.Status -eq "OK" } | ForEach-Object { "$($_.Name) $($_.CurrentHorizontalResolution)x$($_.CurrentVerticalResolution)" }' | tr -d '\r') || gpu=""
    [[ -n $gpu ]] && { echo "$gpu"; return 0; }
    sleep 2
  done
  return 1
}

# console_session: on the run, the test user's console session is active
# (autologon; within 2 min).
console_session() {
  local _ users
  for _ in $(seq 24); do
    # Whatever query's exit code, its words decide (grep -q would cut the
    # pipe short, and pipefail would read that as a failure).
    users=$(cmd_run query user 2>&1 | tr -d '\r' || true)
    grep -i "^ *$GUEST_USER *console .*Active" <<< "$users" >/dev/null && return 0
    sleep 5
  done
  return 1
}

# upgrade_cleanup STATUS: upgrade-base's EXIT trap. On a failure, stop the
# run and remove it, the clone and the extracted driver, and put the old
# base back if it was already replaced; before that, remove the copy of
# its sha256 and make that file read-only again.
upgrade_cleanup() {
  local status=$1 old=$BASE/base.qcow2.old
  (( status == 0 )) && return 0
  trap '' TERM INT HUP
  ( stop_group "$RUN" ) || true
  remove_tree "$RUN"
  rm -f "$BASE/base.qcow2.upgrade"
  if [[ -f $old && -f $old.sha256 ]]; then
    chmod u+w "$BASE/base.qcow2" "$BASE/base.sha256" 2>/dev/null || true
    mv -f "$old" "$BASE/base.qcow2"
    mv -f "$old.sha256" "$BASE/base.sha256"
    chmod 444 "$BASE/base.qcow2" "$BASE/base.sha256"
    log "upgrade-base did not finish: the old base is back"
  else
    # Stopped before the old base moved: its sha256 may have been copied
    # and made writable already.
    rm -f "$old.sha256"
    [[ ! -f $BASE/base.sha256 ]] || chmod 444 "$BASE/base.sha256"
    log "upgrade-base did not finish: the base is unchanged"
  fi
  remove_tree "$WINVM_HOME/upgrade"
}

# ---------------------------------------------------------------------------
# up / down / status
# ---------------------------------------------------------------------------

# up_traps: until `up` is done, a failure or a TERM/INT/HUP stops the run
# and removes it, so a killed `up` never leaves QEMU or swtpm behind.
up_traps() {
  trap 'up_cleanup $?' EXIT
  trap 'exit 143' TERM
  trap 'exit 130' INT
  trap 'exit 129' HUP
}

up_cleanup() {
  local status=$1
  (( status == 0 )) && return 0
  trap '' TERM INT HUP
  ( stop_group "$RUN" ) || true
  remove_tree "$RUN"
  log "up did not finish: the run is stopped and removed"
}

cmd_up() {
  local mode=up
  case ${1:-} in
    "") ;;
    --view) mode=view ;;
    *) die "up [--view]" ;;
  esac
  [[ -f $BASE/base.sha256 ]] || die "no base (winvm.sh build-base --iso …)"
  [[ -s $BASE/known_hosts ]] || die "the base has no pinned host key: rebuild it (build-base --force)"
  mkdir "$RUN" 2>/dev/null || die "a run is already up ($RUN); winvm.sh down"
  up_traps
  chmod 700 "$RUN"
  firmware
  qemu-img create -q -f qcow2 -F qcow2 -b "$BASE/base.qcow2" "$RUN/overlay.qcow2"
  install -m 600 "$BASE/OVMF_VARS.fd" "$RUN/OVMF_VARS.fd"
  cp -r "$BASE/tpm" "$RUN/tpm"; chmod -R u+w "$RUN/tpm"
  local port; port=$(free_port); echo "$port" > "$RUN/ssh_port"
  qemu_args "$mode" "$RUN/overlay.qcow2" "$RUN/OVMF_VARS.fd" "$RUN" "$port"
  start_vm "$RUN" "$RUN/tpm"
  if [[ $mode == view ]]; then
    local _
    for _ in $(seq 50); do [[ -S $RUN/vnc.sock ]] && break; sleep 0.1; done
    [[ -S $RUN/vnc.sock ]] || die "QEMU made no VNC socket at $RUN/vnc.sock"
    chmod 600 "$RUN/vnc.sock"
  fi
  ssh_opts
  local start=$SECONDS
  until env -u SSH_AUTH_SOCK ssh "${SSH_OPTS[@]}" -o ConnectTimeout=5 -p "$port" \
      "$GUEST_USER@127.0.0.1" -- exit 0 2>/dev/null; do
    if (( SECONDS - start > ${WINVM_BOOT_TIMEOUT:-600} )); then
      qmp "$RUN" "{\"execute\":\"screendump\",\"arguments\":{\"filename\":\"$WINVM_HOME/boot-stuck.ppm\"}}" >/dev/null 2>&1 || true
      die "no SSH after ${WINVM_BOOT_TIMEOUT:-600} s; screen: $WINVM_HOME/boot-stuck.ppm"
    fi
    sleep 3
  done
  trap - EXIT TERM INT HUP
  local shown=""
  [[ $mode == view ]] && shown="; VNC on $RUN/vnc.sock (winvm.sh view)"
  log "up: ssh on 127.0.0.1:$port ($(( SECONDS - start )) s)$shown"
}

cmd_down() {
  [[ -d $RUN ]] || { log "no run"; return 0; }
  close_viewer
  stop_group "$RUN"
  remove_tree "$RUN"
  log "down: the run and its overlay are gone"
}

cmd_status() {
  if [[ -d $RUN ]]; then
    echo "up: ssh on 127.0.0.1:$(cat "$RUN/ssh_port" 2>/dev/null), group $(cat "$RUN/group.pid" 2>/dev/null)"
    [[ -S $RUN/vnc.sock ]] && echo "view: VNC on $RUN/vnc.sock"
  else
    echo "down"
  fi
  [[ -f $BASE/base.sha256 ]] && echo "base: $BASE" || echo "no base"
}

# ---------------------------------------------------------------------------
# view: for a person at a terminal, never for an agent (T0152)
# ---------------------------------------------------------------------------

# require_person: refuse unless stdin is a TTY and no agent marker is set.
# WINVM_AGENT is exported by `scenario` for its scenario, and any
# automation may set it; CLAUDECODE is set by Claude Code in every command
# it runs. flatpak-spawn --host drops both, so the TTY is the main guard.
require_person() {
  [[ -t 0 ]] || die "view is for a person at a terminal, and stdin is not a TTY: refused (agents and scripts never open a viewer)"
  local m
  for m in WINVM_AGENT CLAUDECODE; do
    [[ -z ${!m:-} ]] || die "view is for a person only, and $m is set (an agent or a scenario): refused"
  done
}

# no_desktop_msg: why view refuses without a desktop, named as this host
# checks it.
no_desktop_msg() {
  if [[ $PROFILE == darwin-arm64 ]]; then
    echo "no desktop in this shell (SSH_CONNECTION is set: it came in over SSH): run view from a terminal on your Mac"
  else
    echo "no desktop in this shell (DISPLAY and WAYLAND_DISPLAY are unset): run view from a terminal on your desktop"
  fi
}

# have_desktop: this shell can open a window on the person's desktop. On
# macOS a desktop has no variable of its own: a shell there has one unless
# it came in over SSH.
have_desktop() {
  if [[ $PROFILE == darwin-arm64 ]]; then [[ -z ${SSH_CONNECTION:-} ]]; else [[ -n ${DISPLAY:-}${WAYLAND_DISPLAY:-} ]]; fi
}

# open_viewer SOCKET: TigerVNC's vncviewer (nixpkgs#tigervnc), which takes
# a Unix socket path as its server; remote-viewer and gvncviewer take only
# host:port for VNC. In the foreground; its pid goes to $RUN/viewer.pid, so
# `down` closes it. -RemoteResize=0 keeps the guest's resolution.
open_viewer() {
  local sock=$1
  local args=(-RemoteResize=0 -ReconnectOnError=0 -AlertOnFatalError=0 "$sock")
  local viewer=(nix shell "${NIX_FLAGS[@]}" nixpkgs#tigervnc --command vncviewer)
  # macOS: TigerVNC's viewer from Homebrew (brew install tiger-vnc), if any.
  if [[ $PROFILE == darwin-arm64 ]]; then
    if command -v vncviewer >/dev/null; then viewer=(vncviewer)
    else
      log "no vncviewer; install TigerVNC's (brew install tiger-vnc) and run:"
      printf '  vncviewer'; printf ' %q' "${args[@]}"; echo
      return 0
    fi
  elif ! command -v nix >/dev/null; then
    log "no nix to fetch a viewer; run TigerVNC's (1.11 or later) yourself:"
    printf '  vncviewer'; printf ' %q' "${args[@]}"; echo
    return 0
  fi
  log "view: TigerVNC's vncviewer on $sock; closing its window leaves the VM running (winvm.sh down ends it)"
  # shellcheck disable=SC2016  # expanded by the inner bash, on purpose
  bash -c 'echo $$ > "$1"; shift; exec "$@"' winvm-view "$RUN/viewer.pid" \
    "${viewer[@]}" "${args[@]}" || true
  rm -f "$RUN/viewer.pid"
}

# close_viewer: end this run's viewer, if one is open. Only a process
# with this run's socket as one whole argument is touched (not, say,
# "$RUN/vnc.sock.bak").
close_viewer() {
  local pid _
  [[ -s $RUN/viewer.pid ]] || return 0
  pid=$(cat "$RUN/viewer.pid")
  [[ $pid =~ ^[0-9]+$ ]] || return 0
  if [[ -r /proc/$pid/cmdline ]]; then
    tr '\0' '\n' < "/proc/$pid/cmdline" 2>/dev/null | grep -qxF -- "$RUN/vnc.sock" || return 0
  else
    # No /proc (macOS): ps gives the arguments joined by spaces, so the
    # socket must be the last one, whole (as open_viewer puts it).
    [[ $(ps -ww -o args= -p "$pid" 2>/dev/null) == *" $RUN/vnc.sock" ]] || return 0
  fi
  kill -TERM "$pid" 2>/dev/null || true
  for _ in $(seq 20); do kill -0 "$pid" 2>/dev/null || return 0; sleep 0.1; done
  kill -KILL "$pid" 2>/dev/null || true
}

# view: show the run's screen in a viewer, with mouse and keyboard. With no
# run up, it boots one with a display (up --view); a run started without
# one can't get it later.
cmd_view() {
  require_person
  have_desktop || die "$(no_desktop_msg)"
  if [[ ! -d $RUN ]]; then
    log "view: no run is up; booting one with a display (up --view)"
    cmd_up --view
  fi
  [[ -S $RUN/vnc.sock ]] || die "this run was started without a display (plain up): winvm.sh down, then winvm.sh view"
  open_viewer "$RUN/vnc.sock"
}

# ---------------------------------------------------------------------------
# --selftest: the barriers, without starting anything
# ---------------------------------------------------------------------------

cmd_selftest() {
  local fails=0
  ok() { echo "ok    $*"; }
  bad() { echo "FAIL  $*"; fails=$((fails + 1)); }
  has() { local w=$1 a; shift; for a in "$@"; do [[ $a == "$w" ]] && return 0; done; return 1; }
  pair() { local k=$1 v=$2 i; shift 2; local a=("$@"); for ((i = 0; i + 1 < ${#a[@]}; i++)); do [[ ${a[i]} == "$k" && ${a[i+1]} == "$v" ]] && return 0; done; return 1; }

  FW_CODE=/selftest/OVMF_CODE.fd
  # Both hosts' command lines carry every barrier, whichever host this is
  # (T0195); the rest of the self-test runs this host's profile. WINVM_SCREEN
  # is left out here, and checked on its own below.
  local SCREEN="" host prof mode
  host=$(host_profile)
  set_profile "$host" || die "unsupported host ${host#unsupported:}"
  for prof in linux-x86_64 darwin-arm64; do
  set_profile "$prof"
  for mode in up build; do
    local disk=$RUN/overlay.qcow2
    [[ $mode == build ]] && disk=$BASE/base.qcow2
    qemu_args "$mode" "$disk" /selftest/vars.fd /selftest/run 22222 /selftest/win.iso /selftest/u.iso
    local all=" ${QEMU_ARGS[*]} "
    [[ $prof == "$host" ]] || mode="$prof $mode"
    pair -display none "${QEMU_ARGS[@]}" && ok "$mode: -display none" || bad "$mode: no -display none"
    [[ $(grep -o -- ' -display ' <<< "$all" | wc -l) -eq 1 ]] && ok "$mode: one -display" || bad "$mode: another -display"
    if grep -Eq -- ' -(vnc|spice|sdl|curses|nographic) |gtk|egl-headless|dbus' <<< "$all"; then bad "$mode: a display backend is named"; else ok "$mode: no VNC/SPICE/GTK/SDL"; fi
    pair -monitor none "${QEMU_ARGS[@]}" && pair -serial none "${QEMU_ARGS[@]}" && ok "$mode: no monitor or serial on stdio" || bad "$mode: monitor or serial not none"
    has -nodefaults "${QEMU_ARGS[@]}" && ok "$mode: -nodefaults" || bad "$mode: no -nodefaults"
    if grep -q 'hostfwd=' <<< "$all" && ! grep -Eq 'hostfwd=(tcp|udp):[^1]|hostfwd=(tcp|udp)::|hostfwd=(tcp|udp):0\.0\.0\.0' <<< "$all" \
        && [[ $(grep -o 'hostfwd=' <<< "$all" | wc -l) -eq 1 ]] && grep -q 'hostfwd=tcp:127.0.0.1:22222-:22' <<< "$all"; then
      ok "$mode: one forward, 127.0.0.1 → guest 22"
    else bad "$mode: the forward is not 127.0.0.1-only"; fi
    if grep -Eq -- ' -(virtfs|fsdev) |smb=|guestfwd' <<< "$all"; then bad "$mode: a shared folder or guest forward"; else ok "$mode: no shared folders"; fi
    grep -q "unix:/selftest/run/qmp.sock" <<< "$all" && ok "$mode: QMP on the run's own socket" || bad "$mode: QMP elsewhere"
    if [[ $mode == *up ]]; then
      if grep -q "file=$RUN/overlay.qcow2" <<< "$all" && ! grep -q "file=$BASE/base.qcow2" <<< "$all"; then
        ok "$mode: the disk is the run's overlay, never the base"
      else bad "$mode: the disk is not the overlay"; fi
      [[ $all == *",restrict=on "* ]] && ok "$mode: restrict=on (no outbound network)" || bad "$mode: the guest can reach out"
    else
      [[ $all == *",restrict=on "* ]] && ok "$mode: restrict=on (OpenSSH comes on the CD)" || bad "$mode: the guest can reach out"
    fi
  done
  done
  # The arm64 screen (T0200): virtio-gpu at WINVM_SCREEN's size (1280x800
  # by default). A run has no ramfb; a build has one, id fb0, for the
  # install CD's boot loader and Setup.
  set_profile darwin-arm64
  local want got
  for SCREEN in "" 1920x1080; do
    want=virtio-gpu-pci,xres=1280,yres=800
    [[ -n $SCREEN ]] && want=virtio-gpu-pci,xres=1920,yres=1080
    for mode in up build; do
      qemu_args "$mode" /selftest/o.qcow2 /selftest/vars.fd /selftest/run 22222 /selftest/win.iso /selftest/u.iso
      got=" ${QEMU_ARGS[*]} "
      if ! pair -device "$want" "${QEMU_ARGS[@]}" || [[ $(grep -o -- 'virtio-gpu' <<< "$got" | wc -l) -ne 1 ]]; then
        bad "darwin-arm64 $mode${SCREEN:+ ($SCREEN)}: not one -device $want"
      elif [[ $mode == up && $got == *ramfb* ]]; then
        bad "darwin-arm64 up${SCREEN:+ ($SCREEN)}: a ramfb in a run"
      elif [[ $mode == build ]] && ! { pair -device ramfb,id=fb0 "${QEMU_ARGS[@]}" && [[ $(grep -o -- 'ramfb' <<< "$got" | wc -l) -eq 1 ]]; }; then
        bad "darwin-arm64 build${SCREEN:+ ($SCREEN)}: not one -device ramfb,id=fb0"
      elif [[ $mode == up ]]; then
        ok "darwin-arm64 up${SCREEN:+ ($SCREEN)}: -device $want, no ramfb"
      else
        ok "darwin-arm64 build${SCREEN:+ ($SCREEN)}: -device $want and -device ramfb,id=fb0"
      fi
    done
  done
  # 0800x0600: a leading zero would read as octal in the x64 profile's
  # arithmetic.
  local bad_screen
  for bad_screen in 1920x1080x2 0800x0600; do
    got=$(SCREEN=$bad_screen; qemu_args up /selftest/o.qcow2 /selftest/vars.fd /selftest/run 22222 2>&1 && echo accepted) || true
    [[ $got == *"WINVM_SCREEN must be WIDTHxHEIGHT"* && $got != *accepted* ]] && ok "darwin-arm64: a malformed WINVM_SCREEN ($bad_screen) is refused" \
      || bad "darwin-arm64: a malformed WINVM_SCREEN ($bad_screen) was not refused: $got"
  done
  SCREEN=""
  set_profile "$host"

  vm_env /selftest/run/xdg
  local env_all=" ${VM_ENV[*]} "
  [[ ${VM_ENV[0]} == env && ${VM_ENV[1]} == -i ]] && ok "env: cleared (env -i)" || bad "env: not cleared"
  if grep -Eq ' (DISPLAY|WAYLAND_DISPLAY|WAYLAND_SOCKET|DBUS_SESSION_BUS_ADDRESS)=' <<< "$env_all"; then
    bad "env: a display or session-bus variable"
  else ok "env: no DISPLAY, WAYLAND_*, session bus"; fi
  grep -q ' XDG_RUNTIME_DIR=/selftest/run/xdg ' <<< "$env_all" && ok "env: private XDG_RUNTIME_DIR" || bad "env: XDG_RUNTIME_DIR not the run's own"
  # The launcher, tried: a harmless sleep started through it must lead a
  # process group of its own.
  local lx lpid lpgid
  lx=$(mktemp -d)
  launcher "$lx"
  "${LAUNCH[@]}" sleep 30 &
  lpid=$!
  sleep 0.3
  lpgid=$(ps -o pgid= -p "$lpid" | tr -d ' ') || lpgid=""
  kill -- "-$lpid" 2>/dev/null || kill "$lpid" 2>/dev/null || true
  wait "$lpid" 2>/dev/null || true
  rmdir "$lx"
  [[ $lpgid == "$lpid" ]] && ok "start: own process group (a sleep through the launcher leads its group)" \
    || bad "start: the launcher's child is in group $lpgid, not its own ($lpid)"
  # A command's time limit (GNU timeout, or its perl stand-in on macOS):
  # 124 when it runs out, the command's own status otherwise.
  local t1=0 t2=0
  "${TIMEOUT[@]}" 1 sleep 5 || t1=$?
  "${TIMEOUT[@]}" 5 sh -c 'exit 3' || t2=$?
  [[ $t1 == 124 && $t2 == 3 ]] && ok "run: the time limit exits 124, else the command's status" \
    || bad "run: the time limit gave $t1 (want 124) and $t2 (want 3)"

  # What the guest gets comes from pinned downloads: OpenSSH for both
  # architectures, and the ARM64 guest's NIC driver.
  [[ $OPENSSH_URL_AMD64 == https://github.com/PowerShell/Win32-OpenSSH/releases/download/*/OpenSSH-Win64-* && $OPENSSH_SHA256_AMD64 =~ ^[0-9a-f]{64}$ \
      && $OPENSSH_URL_ARM64 == https://github.com/PowerShell/Win32-OpenSSH/releases/download/*/OpenSSH-ARM64-* && $OPENSSH_SHA256_ARM64 =~ ^[0-9a-f]{64}$ \
      && $VIRTIO_WIN_URL == https://fedorapeople.org/groups/virt/virtio-win/direct-downloads/archive-virtio/* && $VIRTIO_WIN_SHA256 =~ ^[0-9a-f]{64}$ ]] \
    && ok "OpenSSH MSIs (x64, ARM64) and virtio-win: pinned release URLs and sha256" || bad "a guest download is not pinned"
  guest_pins
  # The pin, tried: a cached MSI with the wrong content is refused and
  # removed. The file is there, so nothing is downloaded.
  local mt mres
  mt=$(mktemp -d)
  mres=$(
    WINVM_HOME=$mt
    mkdir -p "$mt/cache"; echo 'not the MSI' > "$mt/cache/${OPENSSH_URL##*/}"
    ( openssh_msi ) >/dev/null 2>&1 && echo accepted
    [[ -e $mt/cache/${OPENSSH_URL##*/} ]] && echo kept
    true
  )
  find "$mt" -mindepth 1 -delete; rmdir "$mt"
  [[ -z $mres ]] && ok "OpenSSH MSI: a wrong cached file is refused and removed" \
    || bad "OpenSSH MSI: a wrong cached file is ${mres//$'\n'/, }"

  # GUI commands talk only to the run's own QMP socket: a listener there
  # records what they send.
  local g glog
  g=$(mktemp -d)
  glog=$(
    RUN=$g/run
    mkdir -p "$RUN"
    printf '1280 800\n' > "$RUN/screen"
    socat -u "UNIX-LISTEN:$RUN/qmp.sock,fork" "OPEN:$g/qmp.log,creat,append" >/dev/null 2>&1 &
    sp=$!
    for _ in $(seq 50); do [[ -S $RUN/qmp.sock ]] && break; sleep 0.05; done
    # Each in a subshell: a command that dies must not skip the kill below.
    ( cmd_key ctrl+s ) >/dev/null 2>&1 || true
    ( cmd_type 'Hi' ) >/dev/null 2>&1 || true
    ( cmd_click 639 399 ) >/dev/null 2>&1 || true
    kill "$sp" 2>/dev/null
    wait "$sp" 2>/dev/null
    cat "$g/qmp.log" 2>/dev/null || true
  )
  find "$g" -mindepth 1 -delete; rmdir "$g"
  if [[ $glog == *'"data":"ctrl"},{"type":"qcode","data":"s"'* && $glog == *'"data":"shift"},{"type":"qcode","data":"h"'* \
      && $glog == *'"axis":"x","value":16370'* && $glog == *'"axis":"y","value":16362'* && $glog == *'"button":"left"'* ]]; then
    ok "gui: key, type and click reach the run's own QMP socket, in screen pixels"
  else bad "gui: the input commands did not reach \$RUN/qmp.sock as expected"; fi

  # `move` as a run's first pointer command (T0155): the screen size is not
  # known yet, so it needs a screendump first. The stub serves one QMP
  # connection at a time, as QEMU does (the others wait), answers every
  # command, and writes a 1280x800 PNG header for a screendump. A command
  # that holds the connection while it still needs a screendump hangs.
  local mlog
  g=$(mktemp -d)
  mlog=$(
    RUN=$g/run
    mkdir -p "$RUN"
    cat > "$g/qmp-stub.sh" <<'STUB'
log=$1
while IFS= read -r line; do
  printf '%s\n' "$line" >> "$log"
  if [[ $line == *'"screendump"'* ]]; then
    f=$(sed -n 's/.*"filename":"\([^"]*\)".*/\1/p' <<< "$line")
    printf '\x89PNG\r\n\x1a\n\x00\x00\x00\x0dIHDR\x00\x00\x05\x00\x00\x00\x03\x20' > "$f"
  fi
  printf '{"return": {}}\n'
done
STUB
    # socat's EXEC splits its command on spaces, with no quoting: the
    # lock (flock, or perl's on macOS) goes in a file.
    lockcmd=flock
    if [[ $PROFILE == darwin-arm64 ]]; then printf '%s\n' "$HOST_FLOCK_PL" > "$g/flock.pl"; lockcmd="perl $g/flock.pl"; fi
    socat "UNIX-LISTEN:$RUN/qmp.sock,fork" "EXEC:$lockcmd $g/one bash $g/qmp-stub.sh $g/qmp.log" >/dev/null 2>&1 &
    sp=$!
    for _ in $(seq 50); do [[ -S $RUN/qmp.sock ]] && break; sleep 0.05; done
    ( cmd_move 639 399 ) >"$g/move.out" 2>&1 &
    mp=$!
    # The command, or 15 s: on a hang, the stub's handlers are left behind
    # with the socat that forked them, so both go.
    for _ in $(seq 150); do kill -0 "$mp" 2>/dev/null || break; sleep 0.1; done
    if kill -0 "$mp" 2>/dev/null; then echo "move: still running after 15 s"; kill "$mp" 2>/dev/null; fi
    wait "$mp" 2>/dev/null && echo "move: exit 0" || echo "move: failed: $(tail -1 "$g/move.out" 2>/dev/null)"
    pkill -P "$sp" 2>/dev/null
    kill "$sp" 2>/dev/null
    wait "$sp" 2>/dev/null
    cat "$g/qmp.log" 2>/dev/null || true
  )
  find "$g" -mindepth 1 -delete; rmdir "$g"
  if [[ $mlog == *'move: exit 0'* && $mlog == *'"screendump"'* \
      && $(grep -c '"type":"abs"' <<< "$mlog") -eq 1 \
      && $mlog == *'"axis":"x","value":16370'* && $mlog == *'"axis":"y","value":16362'* ]]; then
    ok "gui: move as a run's first pointer command reads the screen size, then moves"
  else
    bad "gui: move as a run's first pointer command: $(grep -E '^move: ' <<< "$mlog" | tr '\n' ' ')($(grep -c '"type":"abs"' <<< "$mlog") moves sent)"
  fi

  # The host key: pinned, never trusted on sight.
  ssh_opts
  if [[ " ${SSH_OPTS[*]} " == *" StrictHostKeyChecking=yes "* && " ${SSH_OPTS[*]} " == *" HostKeyAlias=winvm "* \
      && " ${SSH_OPTS[*]} " == *" UserKnownHostsFile=$BASE/known_hosts "* \
      && " ${SSH_OPTS[*]} " != *"UserKnownHostsFile=/dev/null"* && " ${SSH_OPTS[*]} " != *"StrictHostKeyChecking=no"* ]]; then
    ok "ssh: the host key is pinned in \$BASE/known_hosts"
  else bad "ssh: the host key is not pinned"; fi

  # Cleanup: down, --force and a failed build leave nothing behind. Dummy
  # files in a throwaway WINVM_HOME; nothing is started.
  local t out
  t=$(mktemp -d)
  out=$(
    WINVM_HOME=$t/home BASE=$t/home/base RUN=$t/home/run
    mkdir -p "$RUN/tpm" "$BASE/tpm" "$WINVM_HOME/build/verify" "$t/outside"
    : > "$RUN/overlay.qcow2"; chmod 444 "$RUN/overlay.qcow2"; chmod a-w "$RUN/tpm"
    cmd_down >/dev/null 2>&1
    [[ ! -e $RUN ]] && echo down
    : > "$BASE/base.qcow2"; : > "$WINVM_HOME/build/unattend.iso"
    : > "$WINVM_HOME/build/verify/overlay.qcow2"; : > "$WINVM_HOME/build/verify-stuck.ppm"
    # In a subshell: its trap '' TERM INT HUP must not reach the signal
    # tests below.
    ( build_cleanup 1 ) >/dev/null 2>&1
    [[ ! -e $BASE && ! -e $WINVM_HOME/build && -f $WINVM_HOME/failed-build.ppm ]] && echo failed
    mkdir -p "$BASE/tpm"; : > "$BASE/base.qcow2"; chmod 444 "$BASE/base.qcow2"; chmod a-w "$BASE/tpm"
    remove_tree "$BASE" >/dev/null 2>&1
    [[ ! -e $BASE ]] && echo force
    ( remove_tree "$t/outside" ) >/dev/null 2>&1 || echo refuse
    mkdir -p "$WINVM_HOME"; ln -s "$t/outside" "$WINVM_HOME/link"
    ( remove_tree "$WINVM_HOME/link" ) >/dev/null 2>&1 || { [[ -d $t/outside ]] && echo symlink; }
    rm -f "$WINVM_HOME/link" "$WINVM_HOME/failed-build.ppm"
    mkdir -p "$BASE" "$WINVM_HOME/build"; : > "$BASE/base.qcow2"; : > "$WINVM_HOME/build/progress.ppm"
    ( build_traps; kill -TERM "$BASHPID"; sleep 5 ) >/dev/null 2>&1
    [[ ! -e $BASE && ! -e $WINVM_HOME/build && -f $WINVM_HOME/failed-build.ppm ]] && echo signal
    # `up` killed while it waits: a sleep stands in for QEMU, started
    # through the launcher as the run's group.
    mkdir -p "$RUN" "$t/lx"
    ( up_traps; launcher "$t/lx"; "${LAUNCH[@]}" sleep 60 & echo $! > "$RUN/group.pid"; echo $! > "$t/upg"
      sleep 0.3; kill -TERM "$BASHPID"; sleep 5 ) >/dev/null 2>&1
    [[ ! -e $RUN && -s $t/upg ]] && ! pgrep -g "$(cat "$t/upg")" >/dev/null && echo upsignal
    [[ -s $t/upg ]] && { kill -KILL -- "-$(cat "$t/upg")" || kill -KILL "$(cat "$t/upg")"; } 2>/dev/null
    # A scenario stopped by TERM: the same, through scenario_traps.
    mkdir -p "$RUN"; rm -f "$t/upg"
    ( scenario_traps; launcher "$t/lx"; "${LAUNCH[@]}" sleep 60 & echo $! > "$RUN/group.pid"; echo $! > "$t/upg"
      sleep 0.3; kill -TERM "$BASHPID"; sleep 5 ) >/dev/null 2>&1
    [[ ! -e $RUN && -s $t/upg ]] && ! pgrep -g "$(cat "$t/upg")" >/dev/null && echo scensignal
    # cmd_scenario itself, stopped by a TERM to its shell while the
    # scenario sleeps: up and down are stubs; down must run and the sleep
    # must go with the scenario (kill_tree).
    [[ -e $RUN ]] && remove_tree "$RUN" >/dev/null 2>&1
    printf 'scenario() { sleep 61.7; }\n' > "$t/sleeping-scenario.sh"
    ( cmd_up() { mkdir -p "$RUN"; }
      cmd_down() { echo down > "$t/down-ran"; remove_tree "$RUN"; }
      cmd_scenario "$t/sleeping-scenario.sh" "$t/scenario-out" ) >/dev/null 2>&1 &
    scen_shell=$!
    for _ in $(seq 50); do pgrep -f '^sleep 61\.7$' >/dev/null && break; sleep 0.1; done
    kill -TERM "$scen_shell" 2>/dev/null || true
    wait "$scen_shell" 2>/dev/null || true
    sleep 0.3
    [[ -s $t/down-ran ]] && ! pgrep -f '^sleep 61\.7$' >/dev/null && echo scenterm
    pkill -KILL -f '^sleep 61\.7$' 2>/dev/null || true
    [[ -s $t/upg ]] && { kill -KILL -- "-$(cat "$t/upg")" || kill -KILL "$(cat "$t/upg")"; } 2>/dev/null
    true
  )
  chmod -R u+w "$t"; find "$t" -mindepth 1 -delete; rmdir "$t"
  [[ $out == *down* ]] && ok "clean: down removes the run and its overlay" || bad "clean: down leaves the run"
  [[ $out == *failed* ]] && ok "clean: a failed build removes the build dir and the unready base, keeps the screen" || bad "clean: a failed build leaves files"
  # upgrade-base stopped in each window of its base swap (T0200): after
  # the sha256 was copied, the old base not moved yet; and after the move.
  # Either way the base is the old one, read-only, with no copy left over.
  local u ures
  u=$(mktemp -d)
  ures=$(
    WINVM_HOME=$u BASE=$u/base RUN=$u/run
    for when in copied moved; do
      remove_tree "$BASE" 2>/dev/null; mkdir -p "$BASE"
      echo old-disk > "$BASE/base.qcow2"; echo old-sum > "$BASE/base.sha256"
      chmod 444 "$BASE/base.qcow2" "$BASE/base.sha256"
      # What cmd_upgrade_base has done when it stops there.
      chmod u+w "$BASE/base.sha256"; cp "$BASE/base.sha256" "$BASE/base.qcow2.old.sha256"
      if [[ $when == moved ]]; then
        mv "$BASE/base.qcow2" "$BASE/base.qcow2.old"
        echo new-disk > "$BASE/base.qcow2"; echo new-sum > "$BASE/base.sha256"
      fi
      ( upgrade_cleanup 1 ) >/dev/null 2>&1
      [[ $(cat "$BASE/base.qcow2") == old-disk && $(cat "$BASE/base.sha256") == old-sum \
        && ! -w $BASE/base.qcow2 && ! -w $BASE/base.sha256 \
        && ! -e $BASE/base.qcow2.old && ! -e $BASE/base.qcow2.old.sha256 ]] || echo "$when"
    done
  )
  chmod -R u+w "$u"; find "$u" -mindepth 1 -delete; rmdir "$u"
  [[ -z $ures ]] && ok "clean: a stopped upgrade-base leaves the old base, read-only, and no stray copy" \
    || bad "clean: a stopped upgrade-base left the base wrong when ${ures//$'\n'/, }"
  [[ $out == *force* ]] && ok "clean: --force removes a read-only base" || bad "clean: --force leaves the base"
  [[ $out == *refuse* ]] && ok "clean: nothing outside WINVM_HOME is removed" || bad "clean: removes outside WINVM_HOME"
  [[ $out == *symlink* ]] && ok "clean: a symlink is refused" || bad "clean: follows a symlink"
  [[ $out == *$'\n'signal* || $out == signal* ]] && ok "clean: a build stopped by TERM cleans up too" || bad "clean: a TERM skips the build's cleanup"
  [[ $out == *upsignal* ]] && ok "clean: an up stopped by TERM stops its group and removes the run" || bad "clean: a TERM on up leaves the run"
  [[ $out == *scensignal* ]] && ok "clean: a scenario stopped by TERM ends with down" || bad "clean: a TERM on a scenario leaves the run"
  [[ $out == *scenterm* ]] && ok "clean: cmd_scenario stopped by TERM runs down and kills the scenario's processes" || bad "clean: a TERM on cmd_scenario leaves the scenario's processes"

  # PowerShell quoting: a typographic quote does not end the string.
  [[ $(ps_quote "John’s notes.txt") == "'John’’s notes.txt'" && $(ps_quote "it's") == "'it''s'" ]] \
    && ok "ps_quote: ' and U+2018–U+201B are doubled" || bad "ps_quote: a typographic quote ends the string"
  # Windows command-line quoting, as CommandLineToArgvW reads it back.
  if [[ $(win_arg 'C:\a b\') == '"C:\a b\\"' && $(win_arg 'say "hi"') == '"say \"hi\""' \
      && $(win_arg 'a\" b') == '"a\\\" b"' && $(win_arg 'C:\t\x.txt') == 'C:\t\x.txt' && $(win_arg '') == '""' ]]; then
    ok "win_arg: CommandLineToArgvW's backslash and quote rules"
  else bad "win_arg: backslashes before a quote or the end are not doubled"; fi

  # The closer's PowerShell: [WinvmClose]::First must get ONE argument.
  # A comma at the top level of its parentheses splits it into two (as an
  # unparenthesized "x -replace a, b" did once), and the closer fails.
  local first_args
  first_args=$(close_script 'C:\p.txt' 'C:\r.txt' | awk '
    /\[WinvmClose\]::First\(/ {
      line = substr($0, index($0, "[WinvmClose]::First(") + 20)
      depth = 1; q = 0; commas = 0
      for (i = 1; i <= length(line); i++) {
        c = substr(line, i, 1)
        if (c == "\047") { q = !q; continue }
        if (q) continue
        if (c == "(") depth++
        else if (c == ")") { depth--; if (depth == 0) break }
        else if (c == "," && depth == 1) commas++
      }
      print (depth == 0 ? commas + 1 : "unclosed")
    }')
  [[ $first_args == 1 ]] && ok "close: the closer calls First with one argument" \
    || bad "close: the closer calls First with ${first_args:-no} arguments"

  # focus never clicks a window that covers the target's title bar.
  # (The 2026-11-30 case: cmd's title bar at y=171 under FerrisPad's
  # window 92,69,748,588; x=652 is covered, x=800 is not.)
  if ! title_point_free 652 171 92,69,748,588 && title_point_free 800 171 92,69,748,588; then
    ok "focus: a title-bar point under another window is skipped"
  else bad "focus: a covered title-bar point counts as free"; fi

  # view (T0152): the only display path. build and up name no display;
  # view is up plus exactly one VNC server, on a Unix socket in the run's
  # own folder; a scenario boots plain up.
  local up_all view_all build_all view_ok=1
  qemu_args build "$BASE/base.qcow2" /selftest/vars.fd /selftest/run 22222 /selftest/win.iso /selftest/u.iso
  build_all=" ${QEMU_ARGS[*]} "
  qemu_args up "$RUN/overlay.qcow2" /selftest/vars.fd /selftest/run 22222
  up_all=" ${QEMU_ARGS[*]} "
  qemu_args view "$RUN/overlay.qcow2" /selftest/vars.fd /selftest/run 22222
  view_all=" ${QEMU_ARGS[*]} "
  [[ ${view_all/ -vnc unix:\/selftest\/run\/vnc.sock / } == "$up_all" ]] || view_ok=0
  [[ $(grep -o -- ' -vnc ' <<< "$view_all" | wc -l) -eq 1 ]] || view_ok=0
  pair -display none "${QEMU_ARGS[@]}" || view_ok=0
  grep -Eq -- ' -vnc |-spice|websocket' <<< "$up_all$build_all" && view_ok=0
  # A scenario, with up and down stubbed: up must get no --view, and the
  # scenario must see the agent marker.
  local vs scen_marked=0
  vs=$(mktemp -d)
  (
    RUN=$vs/scen-run
    cmd_up() { echo "up:$*" > "$vs/up-args"; mkdir -p "$RUN"; }
    cmd_down() { rmdir "$RUN" 2>/dev/null || true; }
    # shellcheck disable=SC2016  # expanded by the scenario, on purpose
    printf 'scenario() { echo "agent=${WINVM_AGENT:-}" > %q; }\n' "$vs/scen-env" > "$vs/s.sh"
    cmd_scenario "$vs/s.sh" "$vs/out"
  ) >/dev/null 2>&1 || true
  [[ $(cat "$vs/up-args" 2>/dev/null) == "up:" ]] || view_ok=0
  [[ $view_ok == 1 ]] && ok "view: the only display path (build and up name none; view adds one VNC on \$RUN/vnc.sock; a scenario boots plain up)" \
    || bad "view: a display outside view, a TCP VNC, or a scenario that boots with one"
  [[ $(cat "$vs/scen-env" 2>/dev/null) == "agent=1" ]] && scen_marked=1

  # view is for a person at a terminal: with no TTY on stdin, or with an
  # agent marker (WINVM_AGENT, which a scenario exports, or Claude Code's
  # CLAUDECODE), it refuses before anything starts. A stub stands in for
  # the viewer, so nothing ever opens; `script` gives the TTY.
  mkdir -p "$vs/run"
  socat -u "UNIX-LISTEN:$vs/run/vnc.sock,fork" OPEN:/dev/null >/dev/null 2>&1 &
  local vsp=$!
  for _ in $(seq 50); do [[ -S $vs/run/vnc.sock ]] && break; sleep 0.05; done
  cat > "$vs/try.sh" <<'EOF'
self=$1 run=$2 opened=$3
source "$self"
RUN=$run
open_viewer() { echo opened >> "$opened"; }
have_desktop() { true; }
cmd_up() { echo up >> "$opened"; }
cmd_view
EOF
  local self=$HERE/${BASH_SOURCE[0]##*/} tries=()
  vtry() { # NAME TTY(0|1) [VAR=VALUE…]: did cmd_view reach the viewer?
    local name=$1 tty=$2; shift 2
    local log=$vs/$name.log
    local vcmd=(env -u WINVM_AGENT -u CLAUDECODE "$@" bash "$vs/try.sh" "$self" "$vs/run" "$log")
    if [[ $tty == 1 ]]; then
      if [[ $PROFILE == darwin-arm64 ]]; then
        script -q /dev/null "${vcmd[@]}" < /dev/null >/dev/null 2>&1 || true   # BSD script
      else
        script -qec "$(printf '%q ' "${vcmd[@]}")" /dev/null < /dev/null >/dev/null 2>&1 || true
      fi
    else
      "${vcmd[@]}" < /dev/null >/dev/null 2>&1 || true
    fi
    if [[ -s $log ]]; then tries+=("$name:opened"); else tries+=("$name:refused"); fi
  }
  vtry person 1
  vtry notty 0
  vtry agent 1 WINVM_AGENT=1
  vtry claude 1 CLAUDECODE=1
  kill "$vsp" 2>/dev/null; wait "$vsp" 2>/dev/null || true
  find "$vs" -mindepth 1 -delete; rmdir "$vs"
  local tr=" ${tries[*]} "
  [[ $tr == *" person:opened "* && $tr == *" notty:refused "* ]] \
    && ok "view: refuses without a TTY (a person at a terminal gets the viewer)" \
    || bad "view: without a TTY it is not refused, or a person is refused too (${tries[*]})"
  [[ $tr == *" person:opened "* && $tr == *" agent:refused "* && $tr == *" claude:refused "* && $scen_marked == 1 ]] \
    && ok "view: refuses an agent marker (WINVM_AGENT, CLAUDECODE); a scenario exports WINVM_AGENT=1" \
    || bad "view: an agent marker is not refused, or a scenario does not carry it (${tries[*]}, scenario marker $scen_marked)"

  # The guest's pins come with the profile alone: build-base uses them in
  # this shell, not only in openssh_msi's $(…) subshell (T0195 review).
  local pins
  pins=$( unset OPENSSH_URL OPENSSH_SHA256; set_profile "$host"
    [[ -n ${OPENSSH_URL:-} && ${OPENSSH_SHA256:-} =~ ^[0-9a-f]{64}$ ]] && echo set ) || true
  [[ $pins == set ]] && ok "build: the OpenSSH pins are set by the profile itself" \
    || bad "build: the OpenSSH pins are unset after set_profile (build-base dies on OPENSSH_SHA256)"

  # build-base --force keeps the old base until everything that can fail
  # before the install has passed: the firmware, and each pinned download.
  local bb why kept=()
  bb=$(mktemp -d)
  for why in openssh firmware virtio; do
    # In the background, not in an `if`: set -e must hold as in a real run.
    (
      WINVM_HOME=$bb/home BASE=$bb/home/base RUN=$bb/home/run
      mkdir -p "$BASE"; : > "$BASE/base.qcow2"; : > "$bb/win.iso"
      set_profile darwin-arm64
      fetch_pinned() { [[ $why != virtio ]] || die "stub: the download failed"; echo "$bb/stub"; }
      openssh_msi() { [[ $why != openssh ]] || die "stub: the download failed"; echo "$bb/stub"; }
      firmware() { [[ $why != firmware ]] || die "stub: no firmware"; FW_CODE=$bb/code FW_VARS=$bb/vars; }
      cmd_build_base --iso "$bb/win.iso" --force
    ) >/dev/null 2>&1 &
    wait $! || true
    [[ -f $bb/home/base/base.qcow2 ]] && kept+=("$why")
    chmod -R u+w "$bb/home" 2>/dev/null; find "$bb/home" -mindepth 1 -delete 2>/dev/null || true
  done
  find "$bb" -mindepth 1 -delete; rmdir "$bb"
  [[ ${kept[*]} == "openssh firmware virtio" ]] && ok "build: a failed download or firmware lookup leaves the old base (--force)" \
    || bad "build: --force removed the old base before a failure (kept only after: ${kept[*]:-none})"

  # One group even under job control (set -m makes a background job lead
  # its own group, and setsid would then fork away from the recorded pid).
  local jl jpid jpg
  jl=$(mktemp -d)
  launcher "$jl"
  set -m
  "${LAUNCH[@]}" sleep 62.7 &
  jpid=$!
  set +m
  sleep 0.3
  # The sleep itself must lead the recorded group: killing that group
  # must end it.
  jpg=$(pgrep -f '^sleep 62\.7$' | head -1) || jpg=""
  [[ -n $jpg ]] && jpg=$(ps -o pgid= -p "$jpg" 2>/dev/null | tr -d ' ') || true
  kill -- "-$jpid" 2>/dev/null || true; sleep 0.2
  local jleft=0; pgrep -f '^sleep 62\.7$' >/dev/null && jleft=1
  pkill -f '^sleep 62\.7$' 2>/dev/null || true; wait "$jpid" 2>/dev/null || true; rmdir "$jl"
  [[ $jpg == "$jpid" && $jleft == 0 ]] && ok "start: own process group under job control (set -m) too" \
    || bad "start: under set -m the launched sleep is in group ${jpg:-none}, not the recorded $jpid (left after down: $jleft)"

  # stop_group also stops the recorded process before it has its own group
  # (a TERM between writing group.pid and the setsid).
  local sg sgp
  sg=$(mktemp -d)
  sleep 61.9 & sgp=$!
  echo "$sgp" > "$sg/group.pid"
  ( stop_group "$sg" ) >/dev/null 2>&1 || true
  sleep 0.2
  if kill -0 "$sgp" 2>/dev/null; then kill "$sgp"; bad "down: a recorded process not yet leading its group is left running"
  else ok "down: the recorded process goes even before it leads its group"; fi
  wait "$sgp" 2>/dev/null || true
  rm -f "$sg/group.pid"; rmdir "$sg"

  # The time limit passes a TERM on to its command, as GNU timeout does.
  local tp
  "${TIMEOUT[@]}" 30 sleep 62.3 & tp=$!
  sleep 0.5; kill -TERM "$tp" 2>/dev/null; wait "$tp" 2>/dev/null || true; sleep 0.3
  if pgrep -f '^sleep 62\.3$' >/dev/null; then pkill -f '^sleep 62\.3$'; bad "run: a TERM to the time limit leaves its command running"
  else ok "run: a TERM to the time limit reaches its command"; fi

  # What this host's messages ask for: montage's ImageMagick, and view's
  # desktop check.
  local mm
  mm=$( PATH=/usr/bin:/bin; md=$(mktemp -d); mkdir "$md/a" "$md/b"; : > "$md/a/x.png"; : > "$md/b/x.png"
    ( cmd_montage "$md/a" "$md/b" "$md/o" ) 2>&1; rm -rf "$md" )
  if [[ $host == darwin-arm64 ]]; then
    [[ $mm == *"brew install imagemagick"* ]] && ok "montage: without magick, says brew install imagemagick" \
      || bad "montage: without magick on macOS: ${mm//$'\n'/ }"
    [[ $(no_desktop_msg) == *SSH_CONNECTION* ]] && ok "view: the no-desktop message names what macOS checks (SSH_CONNECTION)" \
      || bad "view: the no-desktop message names $(no_desktop_msg 2>&1 | head -c 80)"
  fi

  [[ $fails -eq 0 ]] || { echo "selftest: $fails barrier(s) missing"; return 1; }
  echo "selftest: all barriers in place"
}

# ---------------------------------------------------------------------------

main() {
  local cmd=${1:-}
  [[ -n $cmd ]] || { sed -n '2,26p' "$0" | sed 's/^# \{0,1\}//'; exit 2; }
  shift
  case $cmd in
    --selftest) ensure_tools "$cmd" "$@"; cmd_selftest ;;
    build-base) ensure_tools "$cmd" "$@"; cmd_build_base "$@" ;;
    up) ensure_tools "$cmd" "$@"; cmd_up "$@" ;;
    down) cmd_down ;;
    view) require_person; ensure_tools "$cmd" "$@"; cmd_view ;;
    status) cmd_status ;;
    run) ensure_tools "$cmd" "$@"; cmd_run "$@" ;;
    put) ensure_tools "$cmd" "$@"; cmd_put "$@" ;;
    get) ensure_tools "$cmd" "$@"; cmd_get "$@" ;;
    verify-base) cmd_verify_base ;;
    upgrade-base) ensure_tools "$cmd" "$@"; cmd_upgrade_base "$@" ;;
    print-cmd) cmd_print "$@" ;;
    shot) ensure_tools "$cmd" "$@"; cmd_shot "$@" ;;
    key) ensure_tools "$cmd" "$@"; cmd_key "$@" ;;
    type) ensure_tools "$cmd" "$@"; cmd_type "$@" ;;
    click) ensure_tools "$cmd" "$@"; cmd_click "$@" ;;
    dclick) ensure_tools "$cmd" "$@"; cmd_dclick "$@" ;;
    rclick) ensure_tools "$cmd" "$@"; cmd_rclick "$@" ;;
    move) ensure_tools "$cmd" "$@"; cmd_move "$@" ;;
    launch) ensure_tools "$cmd" "$@"; cmd_launch "$@" ;;
    explorer-open) ensure_tools "$cmd" "$@"; cmd_explorer_open "$@" ;;
    windows) ensure_tools "$cmd" "$@"; cmd_windows ;;
    wait-window) ensure_tools "$cmd" "$@"; cmd_wait_window "$@" ;;
    focus) ensure_tools "$cmd" "$@"; cmd_focus "$@" ;;
    close) ensure_tools "$cmd" "$@"; cmd_close "$@" ;;
    foreground) ensure_tools "$cmd" "$@"; cmd_foreground ;;
    console-host) ensure_tools "$cmd" "$@"; cmd_console_host "$@" ;;
    scenario) ensure_tools "$cmd" "$@"; cmd_scenario "$@" ;;
    montage) cmd_montage "$@" ;;
    fetch-build) cmd_fetch_build "$@" ;;
    *) die "unknown command: $cmd" ;;
  esac
}

# Run only when executed; sourcing it (a test harness) defines the functions.
[[ ${BASH_SOURCE[0]} != "$0" ]] || main "$@"
