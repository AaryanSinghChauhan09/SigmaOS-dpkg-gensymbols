# SigmaOS-dpkg-gensymbols Wiki

Welcome to the SigmaOS-dpkg-gensymbols documentation.

dpkg-gensymbols-compatible shared library symbols file generator: scans build tree for ELF libraries, merges dynamic symbols against reference template, computes diffs at configurable check levels.

## Pages

- [dpkg-gensymbols_Wiki](dpkg-gensymbols_Wiki.md)

## Quick links

- [README](../README.md) — quick-start and usage
- [COMPONENT.toml](../COMPONENT.toml) — SigmaOS component metadata
- [STATUS.md](../STATUS.md) — component status and agent notes

## Debian-track readiness

Ships as a `sigmaos-*` `.deb` in the `trixie-sigmaos` apt overlay
(`scripts/build-deb.sh`, `deb-lintian` CI gate). Open release gates —
signed publish via `SigmaOS-pkgs-deb`, HTTPS hosting via
`SIGMAOS_DEB_REPO_URL`, installed-system `apt install` +
piuparts/autopkgtest verification — are tracked in `STATUS.md`
"Debian-track readiness". Fleet release checklist: SigmaOS-meta
`STATUS.md` "Debian-edition readiness".
