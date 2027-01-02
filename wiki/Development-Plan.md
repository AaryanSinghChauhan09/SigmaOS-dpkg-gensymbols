# SigmaOS-dpkg-gensymbols — Development Plan

> **Last Updated:** 2027-01-02 · **Domain:** Package Management & Distro Parity · **Maturity:** `Stable`

## 1. Current State & Contract

- **Description:** dpkg-gensymbols-compatible shared library symbols file generator: scans build tree for ELF libraries, merges dynamic symbols against reference template, computes diffs at configurable check levels
- **Language / Scope:** `Rust` (2 source files, 795 non-empty LOC, 2 test files)
- **Provides:** `dpkg-gensymbols`, `sigmaos-dpkg-gensymbols`
- **Depends On:** `SigmaOS-dpkg-architecture`, `SigmaOS-dpkg-parsechangelog`, `SigmaOS-dpkg-shlibs`
- **Test Evidence:** cargo test: 12 CLI integration tests green; clippy -D warnings clean; fmt clean; 82/82 differential scenarios vs dpkg-gensymbols 1.22.6 (stdout/stderr/rc + generated symbols + diff output; -p/-P/-e/-v/-c/-q/-I/-O/-t/-V/-a/-d/-l, env CHECK_LEVEL, malformed templates, versioned symbols); tests/build-deb.sh PASS

## 2. Open-Source OS Parity Benchmarks

External distributions are referenced strictly as engineering benchmarks; shipped `SigmaOS-dpkg-gensymbols` code and docs remain 100% SigmaOS-branded (`GPL-3.0-or-later`).

- **Fleet Domain Benchmarks:** Arch pacman/libalpm + AUR, Debian trixie dpkg/apt/deb822/sbuild/lintian/piuparts/autopkgtest, LMDE/Mint apt-mint, NixOS declarative manifests, Fedora dnf, openSUSE zypper, FreeBSD pkg.
- **Debian / Stable Baseline:** Debian `trixie` `dpkg`, `apt` 3.0 EDSP, `deb822` `.sources` with `signed-by=`, `sbuild`, `piuparts`, `autopkgtest`, and `SOURCE_DATE_EPOCH`
- **Cross-Distro Inspiration:** Arch `pacman`/`libalpm`, Mint `mintupdate`/`apt-mint`, Fedora `dnf5`/`rpm-ostree`, Gentoo `portage`/`USE` flags, and CachyOS `x86-64-v3` repo tuning
- **Domain Engineering Rule:** Never use `apt-key` or floating `stable`; reject path traversal (`..`), enforce checksum/signature verification, and use atomic state updates.

## 3. Phased Development Roadmap

### Phase 1 — Active Milestone
- extend differential coverage to deprecated-symbol comments, pattern-match edge cases, and multi-arch symbol files

### Phase 2 — Open-Source OS Parity & Hardening
- Verify lockfile/manifest/`deb822` parsing, checksum validation, and failure-path tests.
- Maintain CLI flag parity (`--dry-run`, `--arch`, `--json`, `-h/--help`).
- Keep `COMPONENT.toml` `[contract]` `provides`/`depends_on` synced with `SigmaOS/COMPONENTS.toml`.

### Phase 3 — Fleet Integration & Release Readiness
- Keep `COMPONENT.toml` (`provides`/`depends_on`) and `tools-sigmaos.sh` synced with `SigmaOS/COMPONENTS.toml`.
- Maintain AAA + FIRST unit and `tests/` CLI integration tests (including deterministic failure-path tests).
- Sync `STATUS.md`, `CHANGELOG.md`, and `wiki/` to `origin/main` and `<repo>.wiki.git`.

## 4. Verification Gate

```sh
cargo fmt --all -- --check
cargo clippy --all-targets --all-features -- -D warnings
cargo build
cargo test
```

## 5. See Also

- [Home](Home.md)
- [README](../README.md) · [STATUS](../STATUS.md) · [COMPONENT.toml](../COMPONENT.toml)
- [Future Plan: Linux & BSD Parity](https://github.com/AaryanSinghChauhan09/SigmaOS/wiki/Future-Plan-Linux-and-BSD-Parity)
- [Competitor Parity & Gap Matrix](https://github.com/AaryanSinghChauhan09/SigmaOS/wiki/Competitor-Parity-And-Gap-Matrix)
