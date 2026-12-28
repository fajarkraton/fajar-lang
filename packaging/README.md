# Package definitions: templates, not published packages

Status on 2026-12-28 (HONEST_AUDIT_V37, finding examples-docs-12):

- Nothing in this directory, nor `snap/snapcraft.yaml`, is published. There
  is no Homebrew tap, Chocolatey package, snap, asdf plugin or nixpkgs entry
  for Fajar Lang, and no package on crates.io. The ways to get `fj` are the
  binaries on GitHub Releases and a build from source (see the README).
- Each file names the version it was written for (3.0.0 to 6.1.0); the
  current release is the `version` in `Cargo.toml`. The checksums are
  placeholders. Before one of these is used, set its version, URLs and
  checksums from a real release.
- The licence of `fj` is Apache-2.0 (`LICENSE`). The formulas said MIT;
  that is corrected, and `scripts/check_version_sync.sh` now fails when a
  package definition or the website names another licence.
