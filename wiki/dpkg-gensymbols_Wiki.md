# SigmaOS-dpkg-gensymbols Component Wiki

dpkg-gensymbols-compatible shared library symbols file generator: scans build tree for ELF libraries, merges dynamic symbols against reference template, computes diffs at configurable check levels

## Overview

SigmaOS-dpkg-gensymbols is a SigmaOS component. **Kind:** tool · **Category:** packaging

**Provides:** `dpkg-gensymbols` `sigmaos-dpkg-gensymbols`

**Depends on:** `sigmaos-dpkg-shlibs` `sigmaos-dpkg-architecture` `sigmaos-dpkg-parsechangelog`

**License:** GPL-3.0-or-later · **Maturity:** stable

**Test evidence:** cargo test: 12 CLI integration tests green; clippy -D warnings clean; fmt clean; 82/82 differential scenarios vs dpkg-gensymbols 1.22.6 (stdout/stderr/rc + generated symbols + diff output); tests/build-deb.sh PASS

## Engineering principles

SigmaOS components follow fleet-wide rules: single responsibility,
fail-fast errors, secure defaults, SOLID/GRASP, DRY/KISS/YAGNI,
AAA + FIRST testing, SigmaOS identity only, GPL-3.0-or-later, and
`#![forbid(unsafe_code)]` outside kernel/driver modules.

## Development & verification

Run the build/test/lint gates before committing:

```sh
cargo build
cargo test
cargo clippy -- -D warnings
cargo fmt --check
```

See `AGENTS.md` and `COMPONENT.toml` for the full contract and agent rules.

## Roadmap

**Next milestone:** extend differential coverage to deprecated-symbol comments, pattern-match edge cases, and multi-arch symbol files

## See Also

- [Home](Home.md)
- [SigmaOS connector](https://github.com/AaryanSinghChauhan09/SigmaOS) — fleet registry and hub

---

*This page summarizes registry metadata; implementation details are established from the component repository's source, CI, and release evidence.*
