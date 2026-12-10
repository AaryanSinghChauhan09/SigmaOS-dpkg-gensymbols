//! SigmaOS port of `dpkg-gensymbols` (dpkg 1.22.6).
//!
//! Scans `debian/tmp` (or `-P<dir>`) for shared libraries, reads
//! `debian/<pkg>.symbols` as a reference template, merges the actual
//! dynamic symbols found in each library, compares at the requested
//! check level, and writes `DEBIAN/symbols` (or stdout / a named file).

#![forbid(unsafe_code)]

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use regex::Regex;

use sigmaos_dpkg_shlibs::{
    objdump::{canonpath, Objdump},
    paths::{add_library_dir, find_library, setup_library_paths},
    SymbolFile,
};

// ── public API types ───────────────────────────────────────────────────

/// Parsed command-line options mirroring `dpkg-gensymbols`' option set.
#[derive(Debug)]
pub struct GenSymbolsOptions {
    /// `-p<pkg>` — package name (required by the real tool).
    pub package: Option<String>,
    /// `-P<dir>` — package build directory (default `debian/tmp`).
    pub build_dir: PathBuf,
    /// `-e<lib>` — explicit library list; empty = scan build_dir.
    pub explicit_libs: Vec<String>,
    /// `-v<ver>` — package version (default from `debian/changelog`).
    pub version: Option<String>,
    /// `-c<level>` — check severity level 0-4 (default 1).
    pub check_level: u32,
    /// `-q` — quiet: no warnings, no diff.
    pub quiet: bool,
    /// `-I<file>` — reference symbols file override.
    pub input_file: Option<PathBuf>,
    /// `-O[<file>]` — output to stdout or file (None = `DEBIAN/symbols`).
    pub output_file: Option<OutputTarget>,
    /// `-t` — template mode.
    pub template_mode: bool,
    /// `-V` — verbose: include deprecated/pattern-match comments.
    pub verbose: bool,
    /// `-a<arch>` — target arch override.
    pub arch: Option<String>,
    /// `-d` — debug.
    pub debug: bool,
    /// Extra `-l<dir>` library paths.
    pub lib_dirs: Vec<String>,
}

/// Where to write the generated symbols file.
#[derive(Debug)]
pub enum OutputTarget {
    Stdout,
    File(PathBuf),
}

impl Default for GenSymbolsOptions {
    fn default() -> Self {
        GenSymbolsOptions {
            package: None,
            build_dir: PathBuf::from("debian/tmp"),
            explicit_libs: Vec::new(),
            version: None,
            check_level: 1,
            quiet: false,
            input_file: None,
            output_file: None,
            template_mode: false,
            verbose: false,
            arch: None,
            debug: false,
            lib_dirs: Vec::new(),
        }
    }
}

/// Result of a `run` invocation.
pub struct GenSymbolsResult {
    /// The rendered symbols file text.
    pub symbols_text: String,
    /// Diff lines between generated and reference (`Vec::new()` when none).
    pub diff_lines: Vec<String>,
    /// Warnings emitted during generation.
    pub warnings: Vec<String>,
    /// Exit code that `dpkg-gensymbols` would return.
    pub exit_code: i32,
}

// ── package-name validation ────────────────────────────────────────────

fn valid_package_name(name: &str) -> bool {
    if name.is_empty() {
        return false;
    }
    // Debian policy §5.6.1: [a-z0-9][a-z0-9.+-]*
    static RE: std::sync::OnceLock<Regex> = std::sync::OnceLock::new();
    RE.get_or_init(|| Regex::new(r"^[a-z0-9][a-z0-9.+\-]*$").unwrap())
        .is_match(name)
}

// ── discover libraries in a build tree ────────────────────────────────

/// Walk `dir` and return all ELF shared libraries (soname-bearing files).
pub fn find_libraries_in_tree(dir: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    visit_dir(dir, &mut out);
    out.sort();
    out
}

fn visit_dir(dir: &Path, out: &mut Vec<PathBuf>) {
    let rd = match std::fs::read_dir(dir) {
        Ok(r) => r,
        Err(_) => return,
    };
    for entry in rd.flatten() {
        let path = entry.path();
        let meta = match entry.metadata() {
            Ok(m) => m,
            Err(_) => continue,
        };
        if meta.is_symlink() || meta.file_type().is_symlink() {
            continue; // skip symlinks — only canonical copies
        }
        if meta.is_dir() {
            visit_dir(&path, out);
        } else if meta.is_file() && is_shared_library(&path) {
            out.push(path);
        }
    }
}

/// True when `path` is a shared library (ELF with a SONAME).
fn is_shared_library(path: &Path) -> bool {
    // Quick SONAME heuristic: filename contains ".so" and objdump finds it.
    let name = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or_default();
    if !name.contains(".so") {
        return false;
    }
    let mut od = Objdump::new();
    let id = od.analyze(path.to_str().unwrap_or_default());
    if id.is_empty() {
        return false;
    }
    od.get_object(&id)
        .map(|o| o.is_public_library())
        .unwrap_or(false)
}

// ── reference template discovery ──────────────────────────────────────

/// Return the path of the reference symbols template for `package`.
/// Order: `-I<file>` override → `debian/<pkg>.symbols.<arch>` →
/// `debian/<pkg>.symbols` → `None`.
pub fn find_ref_template(package: &str, input_file: Option<&Path>, arch: &str) -> Option<PathBuf> {
    if let Some(f) = input_file {
        if f.exists() {
            return Some(f.to_path_buf());
        }
    }
    // per-arch variant
    let arch_path = PathBuf::from(format!("debian/{package}.symbols.{arch}"));
    if arch_path.exists() {
        return Some(arch_path);
    }
    let generic = PathBuf::from(format!("debian/{package}.symbols"));
    if generic.exists() {
        return Some(generic);
    }
    None
}

// ── version resolution ─────────────────────────────────────────────────

/// Read version from `debian/changelog` using the parsechangelog crate.
pub fn version_from_changelog() -> Option<String> {
    let text = std::fs::read_to_string("debian/changelog").ok()?;
    let parsed = sigmaos_dpkg_parsechangelog::parse_changelog(&text);
    parsed.entries.into_iter().next().map(|e| e.version)
}

// ── diff generation ────────────────────────────────────────────────────

/// Compute a simple unified diff between `old` and `new` text.
pub fn unified_diff(old: &str, new: &str, label_a: &str, label_b: &str) -> Vec<String> {
    let old_lines: Vec<&str> = old.lines().collect();
    let new_lines: Vec<&str> = new.lines().collect();
    if old_lines == new_lines {
        return Vec::new();
    }
    let mut out = Vec::new();
    out.push(format!("--- {label_a}"));
    out.push(format!("+++ {label_b}"));
    // Simple LCS-based diff — emit context blocks.
    let lcs = lcs_indices(&old_lines, &new_lines);
    emit_hunks(&old_lines, &new_lines, &lcs, &mut out);
    out
}

/// LCS (longest common subsequence) indices: returns `(old_i, new_j)` pairs.
fn lcs_indices(a: &[&str], b: &[&str]) -> Vec<(usize, usize)> {
    let m = a.len();
    let n = b.len();
    // dp[i][j] = LCS length for a[..i], b[..j]
    let mut dp = vec![vec![0usize; n + 1]; m + 1];
    for i in 1..=m {
        for j in 1..=n {
            if a[i - 1] == b[j - 1] {
                dp[i][j] = dp[i - 1][j - 1] + 1;
            } else {
                dp[i][j] = dp[i - 1][j].max(dp[i][j - 1]);
            }
        }
    }
    // Backtrack
    let mut pairs = Vec::new();
    let (mut i, mut j) = (m, n);
    while i > 0 && j > 0 {
        if a[i - 1] == b[j - 1] {
            pairs.push((i - 1, j - 1));
            i -= 1;
            j -= 1;
        } else if dp[i - 1][j] >= dp[i][j - 1] {
            i -= 1;
        } else {
            j -= 1;
        }
    }
    pairs.reverse();
    pairs
}

fn emit_hunks(a: &[&str], b: &[&str], lcs: &[(usize, usize)], out: &mut Vec<String>) {
    const CTX: usize = 3;
    // Build edit script: (old_start, old_len, new_start, new_len, lines)
    let mut ai = 0usize;
    let mut bi = 0usize;
    let mut lcs_i = 0usize;

    // Collect all edits
    let mut ops: Vec<(char, String)> = Vec::new(); // (' ', '-', '+')
    while ai < a.len() || bi < b.len() {
        let next_lcs = lcs.get(lcs_i).copied();
        if let Some((la, lb)) = next_lcs {
            if ai == la && bi == lb {
                ops.push((' ', a[ai].to_string()));
                ai += 1;
                bi += 1;
                lcs_i += 1;
                continue;
            }
            if ai < la {
                ops.push(('-', a[ai].to_string()));
                ai += 1;
                continue;
            }
            if bi < lb {
                ops.push(('+', b[bi].to_string()));
                bi += 1;
                continue;
            }
        } else {
            if ai < a.len() {
                ops.push(('-', a[ai].to_string()));
                ai += 1;
                continue;
            }
            if bi < b.len() {
                ops.push(('+', b[bi].to_string()));
                bi += 1;
                continue;
            }
        }
    }

    // Build hunks with context
    let n = ops.len();
    let mut i = 0;
    while i < n {
        // Find next change
        if ops[i].0 == ' ' {
            i += 1;
            continue;
        }
        // Start of a hunk: include CTX lines of context before
        let hunk_start = i.saturating_sub(CTX);
        let mut hunk_end = i;
        // Extend to cover all changes within CTX of each other
        loop {
            // find next change after hunk_end
            let mut next_change = None;
            for (k, op) in ops.iter().enumerate().skip(hunk_end + 1) {
                if op.0 != ' ' {
                    next_change = Some(k);
                    break;
                }
            }
            match next_change {
                Some(nc) if nc - hunk_end <= CTX * 2 => hunk_end = nc,
                _ => break,
            }
        }
        hunk_end = (hunk_end + CTX).min(n - 1);

        // Compute line numbers
        let mut old_start = 1usize;
        let mut new_start = 1usize;
        let mut old_len = 0usize;
        let mut new_len = 0usize;
        for op in &ops[..hunk_start] {
            match op.0 {
                ' ' => {
                    old_start += 1;
                    new_start += 1;
                }
                '-' => {
                    old_start += 1;
                }
                '+' => {
                    new_start += 1;
                }
                _ => {}
            }
        }
        let mut lines_buf = Vec::new();
        for op in &ops[hunk_start..=hunk_end] {
            match op.0 {
                ' ' => {
                    old_len += 1;
                    new_len += 1;
                    lines_buf.push(format!(" {}", op.1));
                }
                '-' => {
                    old_len += 1;
                    lines_buf.push(format!("-{}", op.1));
                }
                '+' => {
                    new_len += 1;
                    lines_buf.push(format!("+{}", op.1));
                }
                _ => {}
            }
        }
        out.push(format!(
            "@@ -{old_start},{old_len} +{new_start},{new_len} @@"
        ));
        out.extend(lines_buf);
        i = hunk_end + 1;
    }
}

// ── check-level analysis ───────────────────────────────────────────────

/// Counts of symbols changes between reference and generated files.
#[derive(Debug, Default)]
pub struct SymbolsDiff {
    /// Symbols present in reference but absent in generated (regressions).
    pub lost: usize,
    /// New symbols in generated not in reference.
    pub added: usize,
    /// Symbols whose minimum version changed.
    pub ver_changed: usize,
}

/// Compare a reference template text against generated text.
/// Returns a `SymbolsDiff`.
pub fn diff_symbols(reference: &str, generated: &str) -> SymbolsDiff {
    let ref_syms = extract_symbol_lines(reference);
    let gen_syms = extract_symbol_lines(generated);
    let mut d = SymbolsDiff::default();
    for (name, ver) in &ref_syms {
        match gen_syms.get(name) {
            None => d.lost += 1,
            Some(gver) if gver != ver => d.ver_changed += 1,
            _ => {}
        }
    }
    for name in gen_syms.keys() {
        if !ref_syms.contains_key(name) {
            d.added += 1;
        }
    }
    d
}

/// Extract symbol-name → minver map from a symbols text.
fn extract_symbol_lines(text: &str) -> HashMap<String, String> {
    let mut out = HashMap::new();
    for line in text.lines() {
        // Symbol lines start with one space.
        if !line.starts_with(' ') || line.starts_with("| ") || line.starts_with("* ") {
            continue;
        }
        let trimmed = line.trim_start();
        // skip comments / deprecated markers
        if trimmed.starts_with('#') {
            continue;
        }
        let parts: Vec<&str> = trimmed.splitn(3, ' ').collect();
        if parts.len() >= 2 {
            out.insert(parts[0].to_string(), parts[1].to_string());
        }
    }
    out
}

// ── main generation logic ──────────────────────────────────────────────

/// Run `dpkg-gensymbols` logic with the given options.
/// Returns a `GenSymbolsResult`; callers write output and exit.
pub fn run(opts: &GenSymbolsOptions) -> Result<GenSymbolsResult, String> {
    let package = opts
        .package
        .as_deref()
        .ok_or("package name is required (-p)")?;
    if !valid_package_name(package) {
        return Err(format!(
            "illegal package name '{package}': may not be empty string"
        ));
    }

    // Resolve arch
    let arch = opts.arch.clone().unwrap_or_else(|| {
        sigmaos_dpkg_shlibs::paths::get_library_paths(); // init
        sigmaos_dpkg_architecture::get_host_arch()
    });

    // Resolve version
    let version = opts
        .version
        .clone()
        .or_else(version_from_changelog)
        .unwrap_or_else(|| "0".to_string());

    // Set up library paths
    setup_library_paths();
    for dir in &opts.lib_dirs {
        add_library_dir(dir);
    }

    // Load reference template
    let ref_template_path = find_ref_template(package, opts.input_file.as_deref(), &arch);
    let mut ref_symfile = SymbolFile::new(Some(arch.clone()), None);
    if let Some(ref path) = ref_template_path {
        ref_symfile.load(path.to_str().unwrap_or_default());
    }

    // Discover or use explicit libraries
    let libs: Vec<PathBuf> = if opts.explicit_libs.is_empty() {
        find_libraries_in_tree(&opts.build_dir)
    } else {
        opts.explicit_libs.iter().map(PathBuf::from).collect()
    };

    let mut warnings: Vec<String> = Vec::new();

    if libs.is_empty() && !opts.quiet {
        warnings.push(format!(
            "no shared libraries found in {}",
            opts.build_dir.display()
        ));
    }

    // Build generated symfile by scanning each library
    let mut gen_symfile = SymbolFile::new(Some(arch.clone()), None);

    // Clone reference objects into gen_symfile so templates survive
    for soname in ref_symfile.sonames() {
        gen_symfile.merge_object_from_symfile(&ref_symfile, &soname);
    }

    // Compile once outside the loop
    static DEP_VER_RE: std::sync::OnceLock<Regex> = std::sync::OnceLock::new();
    let dep_ver_re = DEP_VER_RE.get_or_init(|| Regex::new(r"\(>=\s*([^\)]+)\)").unwrap());

    for lib_path in &libs {
        let lib_str = lib_path.to_str().unwrap_or_default();
        let lib_path_canon = canonpath(lib_str);

        // Find the library in the build tree (may be a private lib)
        let rpath: Vec<String> = Vec::new();
        let format = sigmaos_dpkg_shlibs::elf::get_format(&lib_path_canon)
            .unwrap_or_else(|| "ELF:64:l:amd64:0".to_string());

        let mut od = Objdump::new();
        let id = od.analyze(&lib_path_canon);
        if id.is_empty() {
            if !opts.quiet {
                warnings.push(format!("cannot analyze {lib_str}"));
            }
            continue;
        }
        let obj = match od.get_object(&id) {
            Some(o) => o,
            None => continue,
        };
        if !obj.is_public_library() {
            continue;
        }

        let soname = obj.soname.clone();
        if soname.is_empty() {
            if !opts.quiet {
                warnings.push(format!("library {lib_str} has no SONAME"));
            }
            continue;
        }

        // Find min version from reference or use package version
        let min_version = ref_symfile
            .dependencies(&soname)
            .into_iter()
            .next()
            .and_then(|dep| {
                dep_ver_re
                    .captures(&dep)
                    .and_then(|c| c.get(1))
                    .map(|m| m.as_str().trim().to_string())
            })
            .unwrap_or_else(|| version.clone());

        gen_symfile.merge_symbols(obj, &min_version);

        // Check library paths for NEEDED dependencies
        for needed in obj.needed_libraries() {
            let found = find_library(needed, &rpath, &format, "");
            if found.is_empty() && opts.debug {
                warnings.push(format!("library {needed} (needed by {lib_str}) not found"));
            }
        }
    }

    // Render generated symbols file
    let generated_text = gen_symfile.output(
        opts.template_mode,
        opts.verbose,
        opts.verbose,
        Some(package),
    );

    // Load reference text for diff
    let ref_text = ref_template_path
        .as_ref()
        .and_then(|p| std::fs::read_to_string(p).ok())
        .unwrap_or_default();

    // Compute diff
    let diff_lines = if opts.quiet || ref_text.is_empty() {
        Vec::new()
    } else {
        unified_diff(&ref_text, &generated_text, "reference", "generated")
    };

    // Check level exit code
    let sym_diff = diff_symbols(&ref_text, &generated_text);
    let exit_code = compute_exit_code(&sym_diff, opts.check_level);

    if !opts.quiet && !diff_lines.is_empty() {
        // Print the diff to stderr
        for line in &diff_lines {
            eprintln!("{line}");
        }
    }

    // Check level warnings
    if !opts.quiet {
        if sym_diff.lost > 0 && opts.check_level >= 1 {
            warnings.push(
                "some symbols or patterns disappeared in the symbols file: check if this is intentional"
                    .to_string(),
            );
        }
        if sym_diff.ver_changed > 0 && opts.check_level >= 2 {
            warnings.push(
                "some symbol minimum versions changed: check if this is intentional".to_string(),
            );
        }
        if sym_diff.added > 0 && opts.check_level >= 4 {
            warnings.push(
                "some new symbols appeared in the symbols file: check if this is intentional"
                    .to_string(),
            );
        }
    }

    Ok(GenSymbolsResult {
        symbols_text: generated_text,
        diff_lines,
        warnings,
        exit_code,
    })
}

/// Compute exit code from diff and check level.
/// Level 0 = never fail; 1 = fail on lost; 2 = fail on ver_changed;
/// 3 = fail on any change; 4 = fail on any change including additions.
fn compute_exit_code(diff: &SymbolsDiff, level: u32) -> i32 {
    if level == 0 {
        return 0;
    }
    if level >= 1 && diff.lost > 0 {
        return 1;
    }
    if level >= 2 && diff.ver_changed > 0 {
        return 1;
    }
    if level >= 3 && (diff.lost > 0 || diff.ver_changed > 0 || diff.added > 0) {
        return 1;
    }
    if level >= 4 && diff.added > 0 {
        return 1;
    }
    0
}

/// Write symbols output to its destination.
pub fn write_output(
    text: &str,
    target: Option<&OutputTarget>,
    build_dir: &Path,
    _package: &str,
) -> Result<(), String> {
    match target {
        Some(OutputTarget::Stdout) => {
            print!("{text}");
            Ok(())
        }
        Some(OutputTarget::File(path)) => {
            std::fs::write(path, text).map_err(|e| format!("cannot write {}: {e}", path.display()))
        }
        None => {
            // Default: build_dir/DEBIAN/symbols
            let debian_dir = build_dir.join("DEBIAN");
            std::fs::create_dir_all(&debian_dir)
                .map_err(|e| format!("cannot create {}: {e}", debian_dir.display()))?;
            let out_path = debian_dir.join("symbols");
            std::fs::write(&out_path, text)
                .map_err(|e| format!("cannot write {}: {e}", out_path.display()))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn valid_package_name_accepts_typical_names() {
        assert!(valid_package_name("libfoo1"));
        assert!(valid_package_name("lib-foo.1+bar"));
        assert!(!valid_package_name(""));
        assert!(!valid_package_name("LibFoo")); // uppercase
        assert!(!valid_package_name("-foo")); // leading hyphen
    }

    #[test]
    fn extract_symbol_lines_parses_symbols_file() {
        let text = "libfoo.so.1 libfoo1 (>= 1.0)\n foo_func@Base 1.0\n bar_func@Base 1.2 1\n";
        let syms = extract_symbol_lines(text);
        assert_eq!(syms.get("foo_func@Base").map(|s| s.as_str()), Some("1.0"));
        assert_eq!(syms.get("bar_func@Base").map(|s| s.as_str()), Some("1.2"));
    }

    #[test]
    fn diff_symbols_counts_lost_and_added() {
        let reference = "libfoo.so.1 libfoo1 (>= 1.0)\n foo@Base 1.0\n bar@Base 1.0\n";
        let generated = "libfoo.so.1 libfoo1 (>= 1.0)\n foo@Base 1.0\n baz@Base 1.1\n";
        let d = diff_symbols(reference, generated);
        assert_eq!(d.lost, 1); // bar gone
        assert_eq!(d.added, 1); // baz new
        assert_eq!(d.ver_changed, 0);
    }

    #[test]
    fn diff_symbols_detects_version_change() {
        let reference = "libfoo.so.1 libfoo1\n foo@Base 1.0\n";
        let generated = "libfoo.so.1 libfoo1\n foo@Base 1.2\n";
        let d = diff_symbols(reference, generated);
        assert_eq!(d.ver_changed, 1);
        assert_eq!(d.lost, 0);
    }

    #[test]
    fn compute_exit_code_level0_never_fails() {
        let d = SymbolsDiff {
            lost: 5,
            added: 5,
            ver_changed: 5,
        };
        assert_eq!(compute_exit_code(&d, 0), 0);
    }

    #[test]
    fn compute_exit_code_level1_fails_on_lost() {
        let d = SymbolsDiff {
            lost: 1,
            added: 0,
            ver_changed: 0,
        };
        assert_eq!(compute_exit_code(&d, 1), 1);
        let d2 = SymbolsDiff {
            lost: 0,
            added: 1,
            ver_changed: 0,
        };
        assert_eq!(compute_exit_code(&d2, 1), 0);
    }

    #[test]
    fn unified_diff_empty_when_equal() {
        let text = "a\nb\nc\n";
        assert!(unified_diff(text, text, "a", "b").is_empty());
    }
}
