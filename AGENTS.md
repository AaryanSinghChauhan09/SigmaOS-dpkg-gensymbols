# AGENTS.md — SigmaOS-dpkg-gensymbols

## Build & Test

```sh
cargo build
cargo test
cargo clippy -- -D warnings
cargo fmt --check
```

## Rules

- No unsafe code (`#![forbid(unsafe_code)]`).
- No hardcoded secrets — env vars or secret manager only.
- GPL-3.0-or-later. SigmaOS identity only; no upstream project references.
- Single `main` branch; tests follow AAA pattern.
- Component manifest: `COMPONENT.toml`. Interconnect: `tools-sigmaos.sh`.
- NO DEMO & NO STUB — real working code only.

## Component notes

- Inspired by `dpkg-gensymbols` (dpkg-dev); adopts Debian packaging conventions.
- Library discovery: walks the build tree finding ELF files with a SONAME.
- Reference template: `debian/<pkg>.symbols[.<arch>]` or `-I<file>` override.
- Check levels 0-4 mirror the real tool's severity ladder.
- Unified diff output via built-in LCS-based differ (no external diff dep).
- Depends on `sigmaos-dpkg-shlibs` for ELF analysis and symbol file parsing.
- Diagnostics use `basename($0)`; raw perl warnings embed the full `$0`
  path. `DPKG_GENSYMBOLS_CHECK_LEVEL` overrides `-c` even when empty —
  `$compare` keeps perl string semantics (truthiness + numeric `ge`
  warnings at script line 273).
- Differential-verified vs `dpkg-gensymbols` 1.22.6: 82 scenarios
  byte-identical. Known nondeterminism: the reference emits new/lost
  library lists in perl hash order; we emit sorted order (the modal
  reference order).

## Repository Skill

- Read `.agents/skills/sigmaos-dpkg-gensymbols-maintenance/SKILL.md` before changing code, tests, manifests, or documentation.
- Also load `~/.agents/skills/sigmaos-universal-component-maintenance/SKILL.md` (universal rules for all SigmaOS repos).
- Also load `~/.agents/skills/sigmaos-cli-coreutils-maintenance/SKILL.md` (domain-specific rules).
- Also load `.agents/skills/sigmaos-debian-mint-parity/SKILL.md`, `.agents/skills/sigmaos-testing-and-verification/SKILL.md`, and `.agents/skills/sigmaos-docs-wiki-and-security/SKILL.md`.
