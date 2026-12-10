# SigmaOS-dpkg-gensymbols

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

## See Also

- [SigmaOS-dpkg-shlibs](../SigmaOS-dpkg-shlibs) — ELF analysis and symbol file library
- [SigmaOS-dpkg-shlibdeps](../SigmaOS-dpkg-shlibdeps) — shared library dependency resolver
- [SigmaOS-dpkg-parsechangelog](../SigmaOS-dpkg-parsechangelog) — changelog version extraction
