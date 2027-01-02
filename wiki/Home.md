# SigmaOS-dpkg-gensymbols

dpkg-gensymbols-compatible shared library symbols file generator: scans build tree for ELF libraries, merges dynamic symbols against reference template, computes diffs at configurable check levels

**Status:** Stable · rust · GPL-3.0-or-later

## Component Contract

- **Provides:** `dpkg-gensymbols`, `sigmaos-dpkg-gensymbols`
- **Depends on:** `SigmaOS-dpkg-architecture`, `SigmaOS-dpkg-parsechangelog`, `SigmaOS-dpkg-shlibs`
- **Test evidence:** `cargo test: 12 CLI integration tests green; clippy -D warnings clean; fmt clean; 82/82 differential scenarios vs dpkg-gensymbols 1.22.6 (stdout/stderr/rc + generated symbols + diff output; -p/-P/-e/-v/-c/-q/-I/-O/-t/-V/-a/-d/-l, env CHECK_LEVEL, malformed templates, versioned symbols); tests/build-deb.sh PASS`
- **Next milestone:** extend differential coverage to deprecated-symbol comments, pattern-match edge cases, and multi-arch symbol files

## Overview

SigmaOS port of `dpkg-gensymbols` — shared library symbols file generator for Debian packages.

Scans a package build tree for shared libraries, merges their actual dynamic
symbols against a reference template (`debian/<pkg>.symbols`), computes a diff,
and writes `DEBIAN/symbols` (or stdout / a named file).

## Usage

```sh
sigmaos-dpkg-gensymbols [<option>…]
```

Key options:

| Flag | Meaning |
|------|---------|
| `-p<pkg>` | Package name (required) |
| `-P<dir>` | Package build directory (default: `debian/tmp`) |
| `-e<lib>` | Explicit library to scan (repeatable) |
| `-v<ver>` | Package version (default: from `debian/changelog`) |
| `-c<level>` | Check level 0–4 (default: 1) |
| `-I<file>` | Reference symbols file override |
| `-O[<file>]` | Write to stdout or named file |
| `-t` | Template mode (tags preserved in output) |
| `-q` | Quiet — no warnings, no diff |
| `-a<arch>` | Assume architecture |

## Check levels

| Level | Fails on |
|-------|----------|
| 0 | Never |
| 1 | Lost symbols (regressions) |
| 2 | + version changes |
| 3 | + any change |
| 4 | + new symbols |

## Packaging

`scripts/build-deb.sh` builds the binary with cargo and packs it as
`sigmaos-dpkg-gensymbols_<ver>_<arch>.deb` via `dpkg-deb` for the SigmaOS Debian overlay
(`SigmaOS-pkgs-deb`, suite `trixie-sigmaos`). The binary
installs as `/usr/bin/sigmaos-dpkg-gensymbols` — never the upstream archive name — so
it cannot collide with the corresponding Debian package.
`tests/build-deb.sh` verifies the package. Flags: `--debug`,
`--output=DIR`, `--version=VER` (default `0.1.0-1` from `Cargo.toml`).

## What's next

- Declared next milestone: extend differential coverage to deprecated-symbol comments, pattern-match edge cases, and multi-arch symbol files
- Regression-watch: keep parity audits green, respond to fleet issues, and document behavior changes in `wiki/`.
- Agent entry points: `AGENTS.md` (rules), `STATUS.md` (current state + fleet connections), `COMPONENT.toml` (contract), `wiki/` (full docs).

## See Also

- [SigmaOS-dpkg-shlibs](https://github.com/AaryanSinghChauhan09/SigmaOS-dpkg-shlibs) — ELF analysis and symbol file library
- [SigmaOS-dpkg-shlibdeps](https://github.com/AaryanSinghChauhan09/SigmaOS-dpkg-shlibdeps) — shared library dependency resolver
- [SigmaOS-dpkg-parsechangelog](https://github.com/AaryanSinghChauhan09/SigmaOS-dpkg-parsechangelog) — changelog version extraction

## Depends on

- [SigmaOS-dpkg-architecture](https://github.com/AaryanSinghChauhan09/SigmaOS-dpkg-architecture) — Resolves build, host, and target architecture names, GNU tuples, and multiarch paths

## Links

- [Repository](https://github.com/AaryanSinghChauhan09/SigmaOS-dpkg-gensymbols)
- [README](../README.md) · [AGENTS](../AGENTS.md) · [COMPONENT.toml](../COMPONENT.toml)
- [SigmaOS Fleet Registry](https://github.com/AaryanSinghChauhan09/SigmaOS)
- [SigmaOS Documentation](https://github.com/AaryanSinghChauhan09/SigmaOS/wiki)
