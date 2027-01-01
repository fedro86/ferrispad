# Release Process

This document explains how to create a new release of FerrisPad with automated builds for all platforms.

## Overview

FerrisPad uses GitHub Actions to automatically build binaries for:
- **Linux** (amd64 and arm64) - `.deb` package (Debian/Ubuntu) and a raw binary
- **Windows** (x64 and ARM64) - `.zip` archive and a raw `.exe`, plus the Microsoft Store package for a stable release
- **macOS** (Intel + Apple Silicon universal binary) - `.dmg` installer

## Prerequisites

- Commit and push all changes to the `master` branch

## Creating a Release

### 1. Write the Changelog, Then Bump the Version

First rename `CHANGELOG.md`'s `## [Unreleased]` to `## [X.Y.Z] - YYYY-MM-DD`.
The release notes come from the section whose title is exactly the tag's
version, so a release candidate needs a section of its own
(`## [X.Y.Z-rc.N] - YYYY-MM-DD`). Without one, the release gets a generic
text.

Use the automated version bump script to update all files:

```bash
# For a stable release
./scripts/bump-version.sh 0.1.4

# For a pre-release
./scripts/bump-version.sh 0.2.0-beta.1
```

This script automatically updates:
- `Cargo.toml` - version field
- `README.md` - installation instructions and download URLs
- `scripts/build-releases.sh` - VERSION variable

The website (www.ferrispad.com) is not in this repo: it is the separate
`fedro86/fedro-websites` app, which reads the latest version from the GitHub
tags API. It picks up a new tag by itself, so a release needs no website edit.

The script automatically commits the changes after updating all files. Use `-y` to skip the confirmation prompt.

```bash
# With confirmation prompt
./scripts/bump-version.sh 0.1.4

# Skip confirmation (CI/automation)
./scripts/bump-version.sh -y 0.1.4
```

### 2. Create and Push the Release Tag

#### For Stable Releases

```bash
# Example for version 0.1.2
VERSION="0.1.2"

# Create annotated tag (without 'v' prefix to match existing tags)
git tag -a "${VERSION}" -m "Release ${VERSION}"

# Push the tag to GitHub
git push origin "${VERSION}"

VERSION="0.1.5-rc.1" && git tag -a "${VERSION}" -m "Release ${VERSION}" && git push origin "${VERSION}" 
```

**Note:** This project uses tags **without** the "v" prefix (e.g., `0.1.2` instead of `v0.1.2`) to match the existing tagging convention.

**Version tags are enforced (T0111).** A release tag is `X.Y.Z` or
`X.Y.Z-(alpha|beta|rc).N`, with no `v` prefix and no leading zeros (`0.9.11`,
`1.0.0-rc.1`). Three places check it:
- `scripts/bump-version.sh` refuses any other version;
- the workflow's `on.push.tags` filters start a release only for these forms;
- the `release-gate` job signs and publishes only a tag that matches the
  exact rule, the same regex as `bump-version.sh`.

Any other tag (`v1.0.0`, `1.2.3-`, `01.2.3`) builds at most and publishes
nothing. `tests/release_tags.rs` checks that all three agree.

#### For Pre-releases (Beta, RC, Alpha)

Pre-releases are perfect for testing before a stable release. They're marked as "pre-release" on GitHub and can be hidden from the main releases list.

```bash
# Beta release
VERSION="0.2.0-beta.1"
git tag -a "${VERSION}" -m "Beta release ${VERSION}"
git push origin "${VERSION}"

# Release Candidate
VERSION="0.2.0-rc.1"
git tag -a "${VERSION}" -m "Release candidate ${VERSION}"
git push origin "${VERSION}"

# Alpha release
VERSION="0.2.0-alpha.1"
git tag -a "${VERSION}" -m "Alpha release ${VERSION}"
git push origin "${VERSION}"
```

**Pre-release detection:** Tags containing `-alpha`, `-beta`, or `-rc` will automatically be marked as pre-releases in the workflow.

### 3. Automatic Build Process

Once the tag is pushed, GitHub Actions will automatically:

1. **Create a GitHub Release** for the tag
2. **Build on native runners:**
   - Linux binaries on `ubuntu-latest` (amd64) and `ubuntu-24.04-arm` (arm64)
   - Windows binaries on `windows-latest` (x64) and `windows-11-arm` (ARM64, T0187)
   - macOS universal binary on `macos-latest`
3. **Upload artifacts** to the GitHub Release:
   - `FerrisPad-v0.1.1-ubuntu-amd64.deb` and `-ubuntu-arm64.deb`
   - `FerrisPad-v0.1.1-linux-amd64` and `-linux-arm64`
   - `FerrisPad-v0.1.1-windows-x64.zip` and `-windows-arm64.zip`, and the same two as `.exe`
   - `FerrisPad-v0.1.1-macos.dmg` and `-macos-universal`
   - a `.sig` file for each raw binary
   - for a stable release, the Microsoft Store package (section 8)

### 4. Monitor the Build

1. Go to the **Actions** tab in GitHub
2. Click on the "Build and Release" workflow
3. Monitor each job (Linux, Windows, macOS)
4. Test runs of every platform took 8 to 14 minutes in December 2026; a tag also signs and publishes

### 5. Release Notes (Fully Automated! ✨)

**GitHub Actions automatically extracts release notes from CHANGELOG.md!**

The workflow:
1. Reads the version section from CHANGELOG.md
2. Populates the GitHub release body automatically
3. No manual editing needed!

**How it works:**
- Workflow extracts the `[X.Y.Z]` section from CHANGELOG.md
- Preserves all markdown formatting
- Falls back to generic message if version not found in CHANGELOG

**Result:** Your release notes are ready immediately after the build completes!

#### Manual Override (Optional)

If you want to add additional notes or customize:

1. Go to the **Releases** page
2. Find your release and click **Edit**
3. The notes from CHANGELOG.md are already there
4. Add any additional information (testing notes, screenshots, etc.)

#### Release Notes Template

```markdown
## 🦀 FerrisPad v0.1.1

### 🎉 What's New

- Feature: Added syntax highlighting for popular languages
- Feature: New keyboard shortcut Ctrl+F for find functionality
- Improvement: Faster startup time (50% reduction)

### 🐛 Bug Fixes

- Fixed: Window not restoring to previous size on launch
- Fixed: Line numbers misalignment with large fonts
- Fixed: Dark mode not persisting between sessions

### 🔧 Changes

- Updated FLTK to version 1.4.1
- Improved memory usage for large files
- Changed default font to JetBrains Mono

### 📦 Downloads

Choose your platform:

- **Linux**: `FerrisPad-v0.1.1-ubuntu-amd64.deb` (Debian/Ubuntu)
- **Windows**: `FerrisPad-v0.1.1-windows-x64.zip` (Windows 10/11), or `-windows-arm64.zip` for Windows 11 on ARM
- **macOS**: `FerrisPad-v0.1.1-macos.dmg` (Intel + Apple Silicon)

### 📝 Installation

**Linux:**
```bash
sudo dpkg -i FerrisPad-v0.1.1-ubuntu-amd64.deb
```

**Windows:**
Extract the zip and run `FerrisPad.exe`

**macOS:**
Open the DMG and drag to Applications folder

### 🔗 Links

- [Installation Guide](https://github.com/fedro86/ferrispad#install)
- [Report Issues](https://github.com/fedro86/ferrispad/issues)
- [Website](https://www.ferrispad.com)

---

**Full Changelog**: https://github.com/fedro86/ferrispad/compare/v0.1.0...v0.1.1
```

#### Pre-release Notes Template

For beta/RC/alpha releases, use this template:

```markdown
## 🧪 FerrisPad v0.2.0-beta.1

**⚠️ This is a pre-release version for testing purposes. Not recommended for production use.**

### 🔬 What's Being Tested

- Experimental: New plugin system
- Experimental: Multi-tab support
- Testing: Performance improvements for files > 10MB

### 🐛 Known Issues

- Tab switching may cause occasional flicker
- Plugin API is not finalized and may change
- Some keyboard shortcuts conflict with system shortcuts on Linux

### 💬 Feedback Requested

Please test and report issues:
- Does multi-tab work reliably?
- Any performance regressions?
- Are the keyboard shortcuts intuitive?

### 📦 Downloads

**Note:** These builds are for testing only.

---

**Feedback**: Please report issues at https://github.com/fedro86/ferrispad/issues
```

### 6. Sign the Release Binaries (Automated)

**Important:** FerrisPad's auto-updater verifies signatures before installing updates. Without signatures, users cannot auto-update.

Signing is **fully automated** by the `sign-binaries` job in the GitHub Actions workflow. After the build jobs complete, the workflow:

1. Checks out the `ferrispad-plugins` repo and builds the signer tool
2. Decodes the `SIGNING_KEY` secret to a temporary file
3. Signs all platform binaries using `plugin-signer sign-release`
4. Uploads `.sig` files as release artifacts alongside the binaries
5. Cleans up the key material

**No manual action is needed** — `.sig` files appear automatically in the GitHub release.

#### GitHub Secret Setup (One-Time)

The `SIGNING_KEY` secret must be configured in the repository:

```bash
# Encode the existing signing key as base64
base64 < ~/.config/ferrispad/signing/plugin_signing_key.bin

# Add to GitHub: Settings → Secrets and variables → Actions → New repository secret
# Name: SIGNING_KEY
# Value: (paste the base64 output)
```

#### Manual Signing Fallback

If CI signing fails or you need to sign manually:

```bash
cd ~/code-folder/continuous_learning/ferrispad-plugins/tools/signer

# Sign Linux binary
./target/release/plugin-signer sign-release ~/Downloads/FerrisPad-v0.9.1-linux-amd64 0.9.1 linux-amd64

# Sign macOS binary
./target/release/plugin-signer sign-release ~/Downloads/FerrisPad-v0.9.1-macos-universal 0.9.1 macos-universal

# Sign Windows binaries
./target/release/plugin-signer sign-release ~/Downloads/FerrisPad-v0.9.1-windows-x64.exe 0.9.1 windows-x64.exe
./target/release/plugin-signer sign-release ~/Downloads/FerrisPad-v0.9.1-windows-arm64.exe 0.9.1 windows-arm64.exe
```

Then upload the `.sig` files to the GitHub release manually.

**Platform identifiers** (must match exactly):
| Platform | Identifier |
|----------|------------|
| Linux x86_64 | `linux-amd64` |
| Linux ARM64 | `linux-arm64` |
| macOS | `macos-universal` |
| Windows x64 | `windows-x64.exe` |
| Windows ARM64 | `windows-arm64.exe` |

**Note:** The signing key is stored at `~/.config/ferrispad/signing/plugin_signing_key.bin`. Keep this key secure and backed up. The CI uses a base64-encoded copy stored as a GitHub Secret.

### 7. Verify the Release

After signing and uploading:

1. Verify all five binaries (`linux-amd64`, `linux-arm64`, `macos-universal`, `windows-x64.exe`, `windows-arm64.exe`) AND their `.sig` files are attached
2. Download and test each binary on its platform
3. Test the auto-updater from an older version to verify signature verification works
4. Check that the release notes render correctly
5. For pre-releases, ensure the "Pre-release" badge is visible
6. If everything looks good, the release is ready!

### 8. Submit the Microsoft Store Package (Stable Releases)

A stable tag (no `-`) also attaches `FerrisPad-vX.Y.Z-windows.msixbundle`,
the file for Partner Center: it holds one package per architecture, x64
and ARM64 (T0187). The x64 package is attached on its own too, as
`FerrisPad-vX.Y.Z-windows-x64.msix` (T0159), for side-loading. Both are
**unsigned**: the Microsoft Store signs them after its review, so a Store
install shows no SmartScreen warning. A pre-release tag attaches no
package, because the Store needs a version `X.Y.Z.0`. The `package-msix`
job packs them on x64 from the two `build-windows` executables. The x64
package needs only the x64 build. The bundle needs both: if the ARM64
build failed, `package-msix` shows red and the release has no bundle, but
it still has the x64 package.

Before the bundle is uploaded, `package-msix` runs the Windows App
Certification Kit (WACK, `packaging/msix/run-wack.ps1`, T0191) on the
bundle and on each package: the technical checks the Store runs on a
submission. A failed **required** test fails the job, and the bundle is
not uploaded; a failed optional test is only a warning. The x64 `.msix`
for side-loading is uploaded before the kit runs, so a WACK failure still
leaves it on the release. The reports are
the `windows-msix-wack` workflow artifact, kept 30 days; read its warnings
before submitting. Test runs (`msix_test_version`) run it too.

The package's identity comes from Partner Center's reservation of the name
"FerrisPad", in `packaging/msix/AppxManifest.xml.in`:
`Name="FedericoConticello.FerrisPad"`,
`Publisher="CN=406FBC67-0F1F-47C3-8A41-B5C10F8BBA84"`, publisher display
name "Federico Conticello". The Store refuses a package whose identity
differs by one character; `tests/msix_manifest.rs` checks it.

In Partner Center (<https://partner.microsoft.com/dashboard>), by hand:

1. **Once:** the free individual developer account and the reserved name
   (both done 2026-12-10).
2. **Once, before the first submission:** the Store listing (description,
   screenshots, category, age rating) and a privacy policy URL:
   `https://github.com/fedro86/ferrispad/blob/master/PRIVACY.md` (T0183).
   The Store asks for one because FerrisPad connects to the internet. A
   Store install has no update check (T0158), but at startup, at most once
   a day while plugins are on and at least one plugin is installed
   (T0186), it downloads the plugin lists from GitHub to check for plugin
   updates. The Plugin Manager and plugin installs connect
   too. The screenshots to upload are
   `assets/screenshots/store/solarized-dark/*.png`; the `README.md` in
   `assets/screenshots/store/` says how they are made. Then check
   Partner Center → Product identity: its Package Family Name must be
   `FedericoConticello.FerrisPad_wbmbt0catp90t`, the family of the
   installed test package. That proves the manifest's Publisher is
   Partner Center's own.
3. **Each stable release:** first check that the GitHub release lists
   `FerrisPad-vX.Y.Z-windows.msixbundle`: `create-release` runs even when
   `package-msix` failed (a failed build, or a failed WACK test), so a
   release can go out without it. Then Apps
   and games → FerrisPad → Start an update (or "Start your submission" the
   first time) → Packages → upload the release's `.msixbundle` from GitHub.
   The first submission with a bundle replaces 0.9.11's x64-only `.msix`.
   Check Partner Center's rules for that move before it: later submissions
   may have to stay bundles with the same architectures.
   On the first submission, Submission options → Restricted capabilities
   asks why the app needs `runFullTrust`. An answer: "FerrisPad is a
   desktop text editor; it reads and writes the files the user opens,
   anywhere on disk, and runs as a classic Win32 app." Partner Center checks the identity and the
   version (it must be higher than the last one submitted). Submit for
   certification.
4. **To try a release before the public sees it:** publish the submission
   to a private audience (a hidden listing, or a package flight), install it
   from the Store on a real Windows, and check that there is no SmartScreen
   warning, that the publisher shows "Federico Conticello", and that a file
   opens from Explorer.

A Store install gets its updates from the Store; the app does not offer
GitHub's (T0158). Windows redirects the package's settings to
`%LOCALAPPDATA%\Packages\FedericoConticello.FerrisPad_wbmbt0catp90t\LocalCache\Roaming\ferrispad\`,
so a Store install and a plain `.exe` on the same account keep separate
settings. Uninstalling the package removes its settings.

#### A test package for winvm

A manual run on a branch with the `msix_test_version` input (an `X.Y.Z`)
also packs the packages and the bundle, and signs the bundle with a
**throwaway** self-signed certificate made in the job (its subject is the
manifest's Publisher; the private key never leaves the job). The workflow
artifact `windows-msix-test` holds the `.msixbundle` and the certificate's
public `.cer`. On an x64 Windows, installing the bundle installs its x64
package:

```bash
gh workflow run release.yml --ref <branch> -f msix_test_version=0.9.11
```

Install it in winvm by trusting the `.cer` (`Cert:\LocalMachine\TrustedPeople`)
then `Add-AppxPackage` from the desktop session (`winvm launch`; over SSH
it fails with "Failed to initialize PLM"). The ticket T0159 has the full
recipe. A test package
is never attached to a release.

## Manual Trigger

You can also start the workflow by hand, for a test build of every
platform without a tag:

1. Go to **Actions** tab
2. Select "Build and Release" workflow
3. Click "Run workflow" and pick a branch (or run
   `gh workflow run release.yml --ref <branch>`)

On a branch the run builds Linux (amd64, arm64), Windows and macOS and
uploads the binaries, `.deb`, `.zip` and `.dmg` as **workflow artifacts** on
the run page. It does **not** sign them, create a GitHub Release or notify
FlatPark: the `release-gate` job allows those only for a version tag (see
*Version tags are enforced* above), so `sign-binaries`, `create-release` and
`flatpark` show as skipped and the run ends green. The artifacts are
unsigned, so the auto-updater would refuse them; they are for testing only.

A manual run started on a version **tag** behaves exactly like the tag push:
it signs, creates (or updates) that tag's release and, for a stable tag,
notifies FlatPark.

## Troubleshooting

### Build Fails on Linux
- Check FLTK dependencies are correctly installed
- Review the build logs in Actions tab

### Build Fails on Windows
- FLTK should work out-of-box on Windows
- Check for Rust compilation errors

### Build Fails on macOS
- Ensure `create-dmg` installation succeeds
- Check icon generation steps
- DMG creation may show warnings but should succeed

### Release Already Exists
If you need to recreate a release:
```bash
# Delete the tag locally
git tag -d 0.1.1

# Delete the tag remotely
git push --delete origin 0.1.1

# Delete the release on GitHub (via web interface)
# Then recreate the tag
```

## Version Bump Checklist

Before creating a new release, update:

- [ ] `CHANGELOG.md` - Add new version section with changes (do this FIRST!)
- [ ] Run `./scripts/bump-version.sh X.Y.Z` (updates Cargo.toml, README, build script — auto-commits)
- [ ] Run `./scripts/release.sh` (pushes, creates and pushes the tag)
- [ ] Wait for GitHub Actions to build binaries
- [ ] **Verify `.sig` files** are attached to the release (automated by CI)
- [ ] Auto-populate release notes from CHANGELOG.md (use `gh` one-liner)

## Benefits of GitHub Actions

✅ **Native builds** - Each platform builds on its native runner (no cross-compilation issues)

✅ **Correct architectures** - Linux amd64 and arm64, Windows x64 and ARM64, macOS universal (Intel + ARM)

✅ **Automated** - Push a tag and get all binaries automatically

✅ **Consistent** - Same build environment every time

✅ **Free** - GitHub Actions is free for public repositories

✅ **Fast** - The platforms build in parallel

## Testing Locally

While GitHub Actions handles official releases, you can still build locally for testing:

```bash
# Build for your current platform
cargo build --release

# Run locally
./target/release/FerrisPad

# Create .deb package (Linux only)
cargo install cargo-deb
cargo deb
```

For cross-platform testing, use the GitHub Actions workflow instead of local cross-compilation.

## Quick Reference

### Release Types

| Type | Version Format | Example | Marked as Pre-release? |
|------|---------------|---------|------------------------|
| Stable | `X.Y.Z` | `0.1.2` | No |
| Beta | `X.Y.Z-beta.N` | `0.2.0-beta.1` | Yes |
| RC | `X.Y.Z-rc.N` | `0.2.0-rc.1` | Yes |
| Alpha | `X.Y.Z-alpha.N` | `0.2.0-alpha.1` | Yes |

**Note:** Tags do NOT include the "v" prefix (e.g., `0.1.2` not `v0.1.2`)

### Quick Release Workflow (Fully Automated)

```bash
# 1. Update CHANGELOG.md manually
# Rename [Unreleased] in CHANGELOG.md to [X.Y.Z] - YYYY-MM-DD

# 2. Bump version, update all files, and commit
./scripts/bump-version.sh X.Y.Z

# 3. Tag and push (automated script)
./scripts/release.sh
```

That's it! `bump-version.sh` updates all files and commits. `release.sh` handles:
- Pushing the commits
- Creating and pushing the annotated tag

Then GitHub Actions will automatically:
- Build binaries for all platforms
- Create GitHub release (marked as pre-release for `-rc`, `-beta`, `-alpha` tags)
- Auto-populate release notes from CHANGELOG.md

The website (www.ferrispad.com, the separate `fedro86/fedro-websites` app)
reads the latest tag from the GitHub API, so it shows the new version without
any step here, whichever branch the tag was cut from.

**Manual alternative (after bump-version.sh has committed):**
```bash
# Push and create tag
git push && VERSION="X.Y.Z" && git tag -a "${VERSION}" -m "Release ${VERSION}" && git push origin "${VERSION}"
```

### One-Line Commands (After version bump)

```bash
# Stable release tag
VERSION="0.1.4" && git tag -a "${VERSION}" -m "Release ${VERSION}" && git push origin "${VERSION}"

# Beta release tag
VERSION="0.2.0-beta.1" && git tag -a "${VERSION}" -m "Beta ${VERSION}" && git push origin "${VERSION}"

# Release candidate tag
VERSION="0.2.0-rc.1" && git tag -a "${VERSION}" -m "RC ${VERSION}" && git push origin "${VERSION}"
```

### Workflow Status

Check build progress: `https://github.com/fedro86/ferrispad/actions`

View releases: `https://github.com/fedro86/ferrispad/releases`
