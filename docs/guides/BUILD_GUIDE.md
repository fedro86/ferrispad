# FerrisPad Build Guide

Complete guide for building FerrisPad binaries for distribution.

## Quick Start

Use the automated build script:

```bash
./scripts/build-releases.sh
```

This interactive script will guide you through building for different platforms.

## Manual Build Instructions

### Prerequisites

**All Platforms:**
- Rust toolchain, latest stable (install from https://rustup.rs/)
- A C and C++ compiler and CMake (FLTK and Lua are built from source), and git

**Linux:**
```bash
# Ubuntu/Debian
sudo apt-get install build-essential cmake git \
  libfltk1.3-dev libfontconfig1-dev libxext-dev \
  libxft-dev libxinerama-dev libxcursor-dev libxrender-dev \
  libxfixes-dev libpango1.0-dev libgl1-mesa-dev libglu1-mesa-dev \
  libwayland-dev wayland-protocols libdbus-1-dev libxkbcommon-dev

# For .deb packaging
cargo install cargo-deb

# For .zip creation
sudo apt-get install zip
```

**macOS:**
```bash
# Install Xcode Command Line Tools and CMake
xcode-select --install
brew install cmake
```

**Windows:**
- Visual Studio Build Tools with the C++ workload, which has CMake (or MinGW on Linux, for cross-compilation)

---

## Building for Linux

### Option 1: Build .deb Package (Recommended)

```bash
# Install cargo-deb if not already installed
cargo install cargo-deb

# Build the package
cargo deb

# Output will be in: target/debian/
```

The .deb package includes:
- Binary installed to `/usr/bin/FerrisPad`
- Desktop entry for application menu
- Icons in all standard sizes
- Automatic dependency resolution

### Option 2: Build Standalone Binary

```bash
# Build release binary
cargo build --release

# Binary will be at: target/release/FerrisPad

# Create tar.gz for distribution
cd target/release
tar -czf FerrisPad-v<version>-linux-x64.tar.gz FerrisPad
```

### Option 3: Flatpak (FlatPark)

Linux users install FerrisPad from [FlatPark](https://flatpark.org):

```bash
flatpak remote-add --user --if-not-exists flatpark https://dl.flatpark.org/flatpark.flatpakrepo
flatpak install --user flatpark com.ferrispad.FerrisPad
```

The package source is kept in `packaging/flatpark/com.ferrispad.FerrisPad/` and
mirrors `registry/com.ferrispad.FerrisPad/` in
[flatpark/flatpark](https://github.com/flatpark/flatpark). It does not build
FerrisPad: it pins the official `FerrisPad-v<ver>-linux-amd64` release asset as
`extra-data` (URL, sha256, size), and Flatpak downloads that file from GitHub
releases on the user's machine at install time. It runs on the
`org.freedesktop.Platform` runtime, whose GTK 3 gives FLTK its native file
chooser.

- **No manual step per release.** FlatPark's `update-check` runs
  `resolve-update.sh` twice a day. When the latest GitHub release changes, it
  re-pins the asset and adds a `<release>` to the metainfo, both in FlatPark's
  repo. The copy here only needs updating when the packaging itself changes
  (permissions, wrapper, metainfo text).
- **Check a packaging change** in a clone of flatpark/flatpark, after copying
  this directory into `registry/` (see FlatPark's
  `docs/packagers/submitting.md`):
  ```bash
  ./scripts/check-apply-extra.sh com.ferrispad.FerrisPad
  ./scripts/publish.sh --verify com.ferrispad.FerrisPad
  ```
  If FerrisPad is already installed from FlatPark, `--verify` moves it aside and
  restores it afterwards. Both installs share `~/.var/app/com.ferrispad.FerrisPad`,
  so back that up first.
- **Release builds only.** There is no Flatpak build from source: the package
  installs released binaries, so Flatpak-specific behaviour is tested on a
  release.

### Collect the Binaries

```bash
# For .deb
cp target/debian/ferrispad_<version>_amd64.deb \
   docs/assets/binaries/ubuntu/FerrisPad-v<version>-ubuntu-amd64.deb

# For tar.gz
cp target/release/FerrisPad-v<version>-linux-x64.tar.gz \
   docs/assets/binaries/ubuntu/
```

---

## Building for macOS

### Native Build (on macOS)

```bash
# Build for current architecture
cargo build --release

# Binary will be at: target/release/FerrisPad
```

### Universal Binary (Intel + Apple Silicon)

```bash
# Add targets
rustup target add x86_64-apple-darwin
rustup target add aarch64-apple-darwin

# Build for both architectures
cargo build --release --target x86_64-apple-darwin
cargo build --release --target aarch64-apple-darwin

# Combine into universal binary
lipo -create \
  target/x86_64-apple-darwin/release/FerrisPad \
  target/aarch64-apple-darwin/release/FerrisPad \
  -output FerrisPad-universal

# Create tar.gz
tar -czf FerrisPad-v<version>-macos-universal.tar.gz FerrisPad-universal
```

### Create .app Bundle (Optional)

```bash
# Create bundle structure
mkdir -p FerrisPad.app/Contents/{MacOS,Resources}

# Copy binary
cp target/release/FerrisPad FerrisPad.app/Contents/MacOS/

# Create Info.plist
cat > FerrisPad.app/Contents/Info.plist << 'EOF'
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
    <key>CFBundleExecutable</key>
    <string>FerrisPad</string>
    <key>CFBundleIdentifier</key>
    <string>com.ferrispad.app</string>
    <key>CFBundleName</key>
    <string>FerrisPad</string>
    <key>CFBundleVersion</key>
    <string>VERSION</string>
    <key>CFBundleShortVersionString</key>
    <string>VERSION</string>
    <key>CFBundleIconFile</key>
    <string>ferrispad.icns</string>
</dict>
</plist>
EOF

# Copy icon (requires converting PNG to ICNS)
# Use tools like: png2icns or iconutil
```

### Create .dmg (Optional)

Using `create-dmg`:

```bash
# Install create-dmg
brew install create-dmg

# Create DMG
create-dmg \
  --volname "FerrisPad" \
  --window-pos 200 120 \
  --window-size 600 400 \
  --icon-size 100 \
  --app-drop-link 450 185 \
  FerrisPad-v<version>.dmg \
  FerrisPad.app/
```

### Collect the Binaries

```bash
cp FerrisPad-v<version>-macos-universal.tar.gz \
   docs/assets/binaries/macos/
# or
cp FerrisPad-v<version>.dmg \
   docs/assets/binaries/macos/
```

---

## Building for Windows

### Option 1: Native Build (on Windows)

```bash
# Build with the MSVC toolchain, for the PC's own architecture (x64 or ARM64)
cargo build --release

# Binary will be at: target\release\FerrisPad.exe

# Create zip (using PowerShell)
Compress-Archive -Path target\release\FerrisPad.exe `
  -DestinationPath FerrisPad-v<version>-windows-x64.zip
```

### Option 2: Cross-Compile from Linux

```bash
# Install MinGW
sudo apt-get install mingw-w64

# Add Windows target
rustup target add x86_64-pc-windows-gnu

# Build
cargo build --release --target x86_64-pc-windows-gnu

# Binary will be at: target/x86_64-pc-windows-gnu/release/FerrisPad.exe

# Create zip
cd target/x86_64-pc-windows-gnu/release
zip FerrisPad-v<version>-windows-x64.zip FerrisPad.exe
```

**Note:** A cross-built binary is for testing. It has no icon and no application manifest, which `build.rs` adds only when it runs on Windows, and there is no ARM64 cross-build. Releases are built natively on Windows.

### Collect the Binaries

```bash
cp FerrisPad-v<version>-windows-x64.zip \
   docs/assets/binaries/windows/
```

---

## Testing Binaries

### Linux

```bash
# Test standalone binary
./target/release/FerrisPad

# Test .deb installation
sudo dpkg -i target/debian/ferrispad_<version>_amd64.deb
ferrispad

# Uninstall
sudo dpkg -r ferrispad
```

### macOS

```bash
# Test binary
./target/release/FerrisPad

# Test .app bundle
open FerrisPad.app
```

### Windows

```powershell
# Test binary
.\target\release\FerrisPad.exe
```

---

## Automated CI/CD Builds

The workflows are in `.github/workflows/`:

| Workflow | When | What |
|---|---|---|
| `ci.yml` | pull requests, pushes to `master` | fmt, clippy and the tests on Linux x86_64, the tests on Linux ARM64, clippy, a build and some tests on Windows x64 |
| `macos-gates.yml` | pull requests | build, clippy and the tests on macOS |
| `build-deps-check.yml` | changes to this guide, the README or the dependencies | a build on a clean Debian with only the packages listed here |
| `release.yml` | version tags, or by hand | every platform's binaries; see [RELEASE_PROCESS.md](RELEASE_PROCESS.md) |

To get binaries of a branch for every platform, run `release.yml` by hand:
`gh workflow run release.yml --ref <branch>`. It signs and publishes nothing.

---

## The FLTK fork

FerrisPad does not build the `fltk-sys` crate of crates.io. It builds its
own public fork,
[fedro86/fltk-sys-ferrispad](https://github.com/fedro86/fltk-sys-ferrispad):
the same crate, with its bundled FLTK, plus the changes to FLTK's text
display that right-to-left text needs, and a few fixes in FLTK's text
code (Undo and Redo, clicks in very long lines). `Cargo.toml` pins it by a full
commit under `[patch.crates-io]`, and cargo fetches it like any other
dependency: a normal build needs no extra step.

The rules:

- **Pin a full commit, never a branch**, and give every pinned commit a tag
  in the fork, `<fltk-sys version>-ferrispad.<n>`. A commit that no branch
  or tag reaches can disappear, and old FerrisPad versions must still build.
- **Never move or delete a tag, never force-push.** A fix is a new commit
  with the next tag.
- **A changed FLTK file says so at its top**, with the date of each change:
  section 2(b) of FLTK's license (LGPL 2, `fltk-sys/cfltk/fltk/COPYING`)
  asks for "prominent notices stating that you changed the files and the
  date of any change".
- **`cfltk/fltk/src/Fl_win32.cxx` stays patched in the fork.** fltk-sys's
  build script runs `git apply ../fltk.patch` on Windows. In a crates.io
  copy that works. In cargo's git checkout of the fork it does nothing and
  still exits 0 ("Skipped patch 'src/Fl_win32.cxx'" with `-v`), because
  inside a repository `git apply` reads the patch's paths from the
  repository's root. With the crate's own file, the Windows build would
  lose the patch with no error.

### Change the fork

1. Clone it outside this repository, and branch from the tag of the commit
   that `Cargo.toml` pins. Commit with the GitHub noreply address that all
   the fork's commits have, and no other: the fork is public.
   ```bash
   git clone https://github.com/fedro86/fltk-sys-ferrispad && cd fltk-sys-ferrispad
   git config user.email 7689227+fedro86@users.noreply.github.com
   git switch -c T<NNNN>-<slug> <the pinned tag>
   ```
2. Make the change. To try it before it is pushed, point the patch in
   FerrisPad's `Cargo.toml` at the clone, and never commit that line:
   `fltk-sys = { path = "<clone>/fltk-sys" }`.

   **Commit in the clone before any build for Windows**, on Windows or
   cross-built (the `winvm` skill's `--target x86_64-pc-windows-gnu`).
   After such a build, fltk-sys's build script (the end of
   `fltk-sys/build/source.rs`) runs `git reset --hard` to undo its patch.
   With a path patch that resets your whole clone, and every change you
   have not committed is lost, with no message.
3. In each FLTK file you change, add the change and its date to the notice
   at the top. A file changed for the first time gets the whole notice (copy
   it from `src/Fl_Text_Display.cxx`), a `cargo:rerun-if-changed` line in
   `fltk-sys/build/source.rs`, and a mention in
   `scripts/notices/components.md` here.
4. Update the fork's `README.md` (what the patch changes, its size), commit,
   then tag and push:
   ```bash
   git tag -a <fltk-sys version>-ferrispad.<n> -m "<what FerrisPad pins it for>"
   git push origin T<NNNN>-<slug> <fltk-sys version>-ferrispad.<n>
   ```
5. In FerrisPad, put the new commit (`git rev-parse HEAD`, 40 characters)
   in `Cargo.toml`'s `rev`, and the new tag and commit in
   `scripts/notices/components.md`. Then update the lock, and generate the
   notices again:
   ```bash
   nix develop -c cargo update -p fltk-sys
   scripts/gen-notices.sh
   FERRISPAD_GATES_CMD='nix develop -c cargo test --test third_party_notices' scripts/gates.sh
   ```
   `fltk_sys_comes_from_the_pinned_fork` checks that `Cargo.lock` takes
   `fltk-sys` from the fork and that the notices name its commit.

### Move the fork to a new fltk-sys

An `fltk` update (a Dependabot PR, for example) that needs another
`fltk-sys` version cannot use the pinned fork. Cargo then drops the patch
with only a warning and takes `fltk-sys` from crates.io, and
`fltk_sys_comes_from_the_pinned_fork` fails. The fork has to move first.

Start from the pristine `.crate` file, unpacked. Never copy
`~/.cargo/registry/src/`: a Windows build patches the files there.

```bash
NEW=<new fltk-sys version>
OLD_BASE=dcb760a               # the fork's commit that holds the old crate
OLD_TAG=1.5.24-ferrispad.48     # the tag FerrisPad pins now
git clone https://github.com/fedro86/fltk-sys-ferrispad && cd fltk-sys-ferrispad
git config user.email 7689227+fedro86@users.noreply.github.com

# 1. The new crate, checked against the checksum crates.io publishes
curl -sSL -o ../fltk-sys-$NEW.crate https://static.crates.io/crates/fltk-sys/fltk-sys-$NEW.crate
sha256sum ../fltk-sys-$NEW.crate                                           # macOS: shasum -a 256
curl -sS https://index.crates.io/fl/tk/fltk-sys | grep "\"vers\":\"$NEW\"" # its "cksum"

# 2. A commit with the crate as published, plus its own Windows patch
git switch -c fltk-sys-$NEW $OLD_BASE
git rm -rq fltk-sys
tar xzf ../fltk-sys-$NEW.crate && mv fltk-sys-$NEW fltk-sys
git apply -v --directory=fltk-sys/cfltk/fltk fltk-sys/cfltk/fltk.patch     # must say "Applied patch"
git add -Af fltk-sys                                                       # -f: its .gitignore files hide some
git commit -m "fltk-sys $NEW as published on crates.io, with its cfltk/fltk.patch applied"

# 3. FerrisPad's changes on top
git cherry-pick $OLD_BASE..$OLD_TAG
```

Then:

1. Solve the conflicts by reading what FLTK changed, not by taking one side.
   If the new crate has no `fltk.patch`, or it changes other files, the
   notices in those files change too.
2. Bring the notices (FLTK's version, the dates) and the fork's `README.md`
   (the new base commit, the versions, the sizes) up to date. Commit.
3. Tag it `$NEW-ferrispad.1` and push, as in *Change the fork*, step 4.
4. In FerrisPad, move `fltk` and `fltk-sys` in `Cargo.toml` to the new
   versions together with `rev`. Check every "Compiled in by: fltk-sys"
   entry in `scripts/notices/components.md`, the bundled libraries' versions
   too. Go on from *Change the fork*, step 5, with
   `cargo update -p fltk -p fltk-sys`.
5. Compare the look with `master`: `compare.sh` on `ltr-unchanged.sh`,
   `rtl-today.sh` and `editor.sh` (the `new-pr` skill). Try the Windows
   build of the pull request too: the Windows patch shows only there.

---

## Version Management

Official releases are built, signed and published by CI when a version tag is
pushed; follow `docs/guides/RELEASE_PROCESS.md` (`./scripts/bump-version.sh X.Y.Z`,
then `./scripts/release.sh`). The website (www.ferrispad.com) is the separate
`fedro86/fedro-websites` app and reads the latest tag from the GitHub API, so it
needs no update here.

---

## Troubleshooting

### FLTK Build Errors

**Linux:**
```bash
# Make sure all dependencies are installed
sudo apt-get install build-essential cmake
```

**macOS:**
```bash
# Make sure Xcode tools and CMake are installed
xcode-select --install
brew install cmake
```

### cargo-deb Not Found

```bash
cargo install cargo-deb
```

### Cross-compilation Issues

Windows cross-compilation from Linux is tricky with GUI apps. Recommended approaches:
1. Build natively on Windows
2. Use a Windows VM
3. Use GitHub Actions with windows-latest runner

---

## Signing Binaries

FerrisPad uses ed25519 signatures to verify update integrity. The auto-updater will refuse to install unsigned binaries.

**Signing is fully automated in CI.** For official releases you do **not** sign manually — pushing a version tag triggers the `sign-binaries` job in `.github/workflows/release.yml`, which builds the signer tool from the `ferrispad-plugins` repo, signs every platform binary using the `SIGNING_KEY` GitHub Actions secret, and uploads the `.sig` files alongside the binaries. See [RELEASE_PROCESS.md](RELEASE_PROCESS.md) for the full release flow.

The instructions below are a **manual fallback** for when you build binaries locally or CI signing fails.

### Manual signing fallback

```bash
cd ~/code-folder/continuous_learning/ferrispad-plugins/tools/signer

# Build the signer if needed
cargo build --release

# Sign each platform binary (replace 0.9.1 with the release version)
./target/release/plugin-signer sign-release FerrisPad-v0.9.1-linux-amd64 0.9.1 linux-amd64
./target/release/plugin-signer sign-release FerrisPad-v0.9.1-linux-arm64 0.9.1 linux-arm64
./target/release/plugin-signer sign-release FerrisPad-v0.9.1-macos-universal 0.9.1 macos-universal
./target/release/plugin-signer sign-release FerrisPad-v0.9.1-windows-x64.exe 0.9.1 windows-x64.exe
./target/release/plugin-signer sign-release FerrisPad-v0.9.1-windows-arm64.exe 0.9.1 windows-arm64.exe
```

This creates `.sig` files alongside each binary. Upload both the binary and its `.sig` file to the release.

### Platform identifiers

| Platform | Identifier | Binary Name |
|----------|------------|-------------|
| Linux x86_64 | `linux-amd64` | `FerrisPad-v<version>-linux-amd64` |
| Linux ARM64 | `linux-arm64` | `FerrisPad-v<version>-linux-arm64` |
| macOS | `macos-universal` | `FerrisPad-v<version>-macos-universal` |
| Windows x64 | `windows-x64.exe` | `FerrisPad-v<version>-windows-x64.exe` |
| Windows ARM64 | `windows-arm64.exe` | `FerrisPad-v<version>-windows-arm64.exe` |

### Signing key location

Locally the signing key is stored at `~/.config/ferrispad/signing/plugin_signing_key.bin` (also used for signing plugins). For CI, the same key is stored base64-encoded as the `SIGNING_KEY` GitHub Actions secret. Keep this key secure and backed up.

---

## Distribution Checklist

Before releasing binaries:

- [ ] Test on target platform
- [ ] Verify binary size is reasonable
- [ ] Check that icons/assets are embedded
- [ ] Test installation process
- [ ] Verify uninstallation works (Linux)
- [ ] **Verify `.sig` files** are attached to the release (signing is automated by CI; sign manually only as a fallback)
- [ ] Create checksums (SHA256) - optional, signatures are sufficient
- [ ] Check the download links in `README.md` (updated by `bump-version.sh`)
- [ ] Update documentation
- [ ] Tag release in git
- [ ] Create release notes

---

## Questions?

See the main [README.md](../../README.md) or open an issue on GitHub.