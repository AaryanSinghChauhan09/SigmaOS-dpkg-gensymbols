//! SigmaOS port of `dpkg-gensymbols` (dpkg 1.22.x).
//!
//! Scans `debian/tmp` (or `-P<dir>`) for shared libraries, loads the
//! reference symbols template (`debian/<pkg>.symbols[.<arch>]`,
//! `debian/symbols[.<arch>]` or `-I<file>`), merges the actual dynamic
//! symbols found in each library, compares at the requested check
//! level, writes `DEBIAN/symbols` (or stdout / a named file) and emits
//! a unified diff against the reference template.

#![forbid(unsafe_code)]

use std::path::{Path, PathBuf};

use sigmaos_dpkg_shlibs::objdump::{find_command, Objdump};
use sigmaos_dpkg_shlibs::paths::{add_library_dir, get_library_paths, setup_library_paths};
use sigmaos_dpkg_shlibs::{debug, error, errormsg, syserr, warning, SymbolFile};

// ── public API types ───────────────────────────────────────────────────

/// Parsed command-line options mirroring `dpkg-gensymbols`' option set.
#[derive(Debug)]
pub struct GenSymbolsOptions {
    /// `-p<pkg>` — package name (defaults to sole control stanza).
    pub package: Option<String>,
    /// `-P<dir>` — package build directory (default `debian/tmp`).
    pub build_dir: String,
    /// `-e<lib>` — explicit library list; empty = scan build_dir.
    pub explicit_libs: Vec<String>,
    /// `-v<ver>` — package version (default from `debian/changelog`).
    pub version: Option<String>,
    /// `-c<level>` — compare level 0-9 (`-c` alone = 1, default 1).
    pub compare: i32,
    /// `-q` — quiet: no warnings, no diff.
    pub quiet: bool,
    /// `-I<file>` — reference symbols file override.
    pub input_file: Option<String>,
    /// `-O` — write to stdout.
    pub stdout: bool,
    /// `-O<file>` — write to named file ("-" = stdout).
    pub output_file: Option<String>,
    /// `-t` — template mode.
    pub template_mode: bool,
    /// `-V` — verbose: include deprecated/pattern-match comments.
    pub verbose: bool,
    /// `-a<arch>` — target arch override.
    pub arch: Option<String>,
    /// `-d` — debug.
    pub debug: bool,
    /// `-l<dir>` — private library search dirs (added at parse time).
    pub lib_dirs: Vec<String>,
}

impl Default for GenSymbolsOptions {
    fn default() -> Self {
        GenSymbolsOptions {
            package: None,
            build_dir: "debian/tmp".to_string(),
            explicit_libs: Vec::new(),
            version: None,
            compare: 1,
            quiet: false,
            input_file: None,
            stdout: false,
            output_file: None,
            template_mode: false,
            verbose: false,
            arch: None,
            debug: false,
            lib_dirs: Vec::new(),
        }
    }
}

// ── package-name validation (Dpkg::Package::pkg_name_is_illegal) ─────

/// Returns the illegal-name reason, or `None` when the name is valid.
pub fn pkg_name_is_illegal(name: &str) -> Option<String> {
    if name.is_empty() {
        return Some("may not be empty string".to_string());
    }
    for c in name.chars() {
        if !matches!(c, 'a'..='z' | '0'..='9' | '-' | '+' | '.') {
            return Some(format!("character '{c}' not allowed"));
        }
    }
    let first = name.chars().next().unwrap();
    if !(first.is_ascii_lowercase() || first.is_ascii_digit()) {
        return Some("must start with an alphanumeric character".to_string());
    }
    None
}

// ── library discovery ─────────────────────────────────────────────────

/// Perl `glob($pattern)` — csh-style expansion against the filesystem.
pub fn perl_glob(pattern: &str) -> Vec<String> {
    if !pattern.contains('*') && !pattern.contains('?') && !pattern.contains('[') {
        return if Path::new(pattern).exists() {
            vec![pattern.to_string()]
        } else {
            Vec::new()
        };
    }
    // Split into dir prefix + basename pattern.
    let (dir_part, base_pat) = match pattern.rfind('/') {
        Some(pos) => (&pattern[..=pos], &pattern[pos + 1..]),
        None => ("./", pattern),
    };
    let dir = if dir_part.is_empty() {
        PathBuf::from(".")
    } else {
        PathBuf::from(dir_part)
    };
    let mut out = Vec::new();
    if let Ok(rd) = std::fs::read_dir(&dir) {
        for e in rd.flatten() {
            let name = e.file_name().to_string_lossy().to_string();
            if glob_match(base_pat, &name) {
                out.push(format!("{dir_part}{name}"));
            }
        }
    }
    out.sort();
    out
}

/// Minimal fnmatch: `*`, `?`, `[...]` (with `!`/`^` negation and ranges).
fn glob_match(pat: &str, name: &str) -> bool {
    let p: Vec<char> = pat.chars().collect();
    let n: Vec<char> = name.chars().collect();
    glob_match_at(&p, 0, &n, 0)
}

fn glob_match_at(p: &[char], mut pi: usize, n: &[char], mut ni: usize) -> bool {
    while pi < p.len() {
        match p[pi] {
            '*' => {
                // Collapse consecutive stars; match zero or more chars.
                while pi < p.len() && p[pi] == '*' {
                    pi += 1;
                }
                if pi == p.len() {
                    return true;
                }
                for k in ni..=n.len() {
                    if glob_match_at(p, pi, n, k) {
                        return true;
                    }
                }
                return false;
            }
            '?' => {
                if ni >= n.len() {
                    return false;
                }
                pi += 1;
                ni += 1;
            }
            '[' => {
                if ni >= n.len() {
                    return false;
                }
                let mut j = pi + 1;
                let mut neg = false;
                if j < p.len() && (p[j] == '!' || p[j] == '^') {
                    neg = true;
                    j += 1;
                }
                let mut matched = false;
                let mut first = true;
                while j < p.len() && (p[j] != ']' || first) {
                    first = false;
                    if j + 2 < p.len() && p[j + 1] == '-' && p[j + 2] != ']' {
                        if p[j] <= n[ni] && n[ni] <= p[j + 2] {
                            matched = true;
                        }
                        j += 3;
                    } else {
                        if p[j] == n[ni] {
                            matched = true;
                        }
                        j += 1;
                    }
                }
                if j >= p.len() {
                    return false; // unterminated class — literal '['
                }
                if matched == neg {
                    return false;
                }
                pi = j + 1;
                ni += 1;
            }
            '\\' if pi + 1 < p.len() => {
                if ni >= n.len() || n[ni] != p[pi + 1] {
                    return false;
                }
                pi += 2;
                ni += 1;
            }
            c => {
                if ni >= n.len() || n[ni] != c {
                    return false;
                }
                pi += 1;
                ni += 1;
            }
        }
    }
    ni == n.len()
}

/// `-e` option handling: existing file → itself; else glob expansion.
pub fn expand_explicit_lib(pattern: &str) -> Vec<String> {
    if Path::new(pattern).exists() {
        return vec![pattern.to_string()];
    }
    let found = perl_glob(pattern);
    if found.is_empty() {
        warning(&format!("pattern '{pattern}' did not match any file"));
    }
    found
}

// ── version resolution ─────────────────────────────────────────────────

/// `changelog_parse()` first entry's `Version` field.
/// Dies like the real parser when `debian/changelog` is unreadable.
pub fn version_from_changelog() -> String {
    let text = match std::fs::read_to_string("debian/changelog") {
        Ok(t) => t,
        Err(e) => {
            sigmaos_dpkg_shlibs::set_errno(&e);
            error(&format!(
                "cannot open file debian/changelog: {}",
                sigmaos_dpkg_shlibs::errno_string()
            ));
        }
    };
    let parsed = sigmaos_dpkg_parsechangelog::parse_changelog(&text);
    parsed
        .entries
        .into_iter()
        .next()
        .map(|e| e.version)
        .unwrap_or_default()
}

// ── library-path scan (real get_library_paths loop) ────────────────────

/// `check_files_are_the_same($a, $b)` — same dev+ino via stat.
fn same_file(a: &str, b: &str) -> bool {
    if a == b {
        return true;
    }
    let (Ok(ma), Ok(mb)) = (std::fs::metadata(a), std::fs::metadata(b)) else {
        return false;
    };
    use std::os::unix::fs::MetadataExt;
    ma.dev() == mb.dev() && ma.ino() == mb.ino()
}

/// Scan `packagebuilddir` along the configured library paths for
/// soname-bearing ELF files — mirrors the real PATH: loop.
fn scan_libraries(packagebuilddir: &str) -> Vec<String> {
    let mut files = Vec::new();
    'paths: for path in get_library_paths() {
        let mut libdir = format!("{packagebuilddir}{path}");
        // s{/+}{/}g — collapse duplicate slashes
        while libdir.contains("//") {
            libdir = libdir.replace("//", "/");
        }
        // lstat $libdir; next unless -d; next if -l
        let Ok(md) = std::fs::symlink_metadata(&libdir) else {
            continue;
        };
        if !md.is_dir() || md.file_type().is_symlink() {
            continue;
        }
        // Skip any directory _below_ a symlink: walk up from libdir to
        // packagebuilddir, bail if an ancestor (below builddir) is a symlink.
        let mut updir = libdir.clone();
        loop {
            // $updir =~ s{/[^/]*$}{} — strip last component
            match updir.rfind('/') {
                Some(0) | None => break,
                Some(pos) => {
                    updir.truncate(pos);
                }
            }
            if same_file(packagebuilddir, &updir) {
                break;
            }
            if std::fs::symlink_metadata(&updir)
                .map(|m| m.file_type().is_symlink())
                .unwrap_or(false)
            {
                continue 'paths;
            }
        }
        let Ok(rd) = std::fs::read_dir(&libdir) else {
            // syserr("can't read directory %s: %s", $libdir, $!) — the
            // errno appears twice (once in the format, once appended).
            let e = errno_str();
            syserr(&format!("can't read directory {libdir}: {e}"));
        };
        let mut names: Vec<String> = rd
            .flatten()
            .map(|e| e.file_name().to_string_lossy().to_string())
            .filter(|n| {
                (n.contains(".so.") || n.ends_with(".so"))
                    && std::fs::metadata(format!("{libdir}/{n}"))
                        .map(|m| m.is_file())
                        .unwrap_or(false)
                    && sigmaos_dpkg_shlibs::elf::is_elf(&format!("{libdir}/{n}"))
            })
            .collect();
        names.sort();
        for n in names {
            files.push(format!("{libdir}/{n}"));
        }
    }
    files
}

fn errno_str() -> String {
    std::io::Error::last_os_error().to_string()
}

// ── main generation logic ──────────────────────────────────────────────

/// Run `dpkg-gensymbols`; returns the process exit code. All output
/// (warnings, errors, diff, symbols file) is emitted inside.
/// `prog0` is `$0` as invoked; diagnostics use `basename($0)` while
/// raw perl `warn` output embeds the full `$0` path.
pub fn run(opts: &GenSymbolsOptions, prog0: &str) -> i32 {
    // report_options(debug_level => $debug)
    let prog = prog0.rsplit('/').next().unwrap_or(prog0);
    sigmaos_dpkg_shlibs::set_progname(prog);
    sigmaos_dpkg_shlibs::set_quiet_warnings(opts.quiet);
    sigmaos_dpkg_shlibs::set_debug_level(if opts.debug { 1 } else { 0 });

    // $compare — CLI -c<int>, overridden by DPKG_GENSYMBOLS_CHECK_LEVEL
    // when the variable exists (even empty). Kept as the raw string:
    // perl truthiness and numeric ge semantics differ from an int.
    let compare_raw = match std::env::var("DPKG_GENSYMBOLS_CHECK_LEVEL") {
        Ok(v) => v,
        Err(_) => opts.compare.to_string(),
    };

    // -p<pkg> validated at option-parse time in the real script; here
    // the check runs before control fallback.
    if let Some(pkg) = &opts.package {
        if let Some(reason) = pkg_name_is_illegal(pkg) {
            error(&format!("illegal package name '{pkg}': {reason}"));
        }
    }

    // -l dirs are registered before any library-path use (real adds
    // them during option parsing).
    for dir in &opts.lib_dirs {
        add_library_dir(dir);
    }

    // sourceversion — changelog_parse() runs before Control::Info.
    let sourceversion = match &opts.version {
        Some(v) => v.clone(),
        None => version_from_changelog(),
    };

    // Dpkg::Control::Info->new() — always reads debian/control and dies
    // when it is unreadable, even when -p was given.
    let control_text = match std::fs::read_to_string("debian/control") {
        Ok(t) => t,
        Err(e) => {
            sigmaos_dpkg_shlibs::set_errno(&e);
            syserr("cannot read debian/control");
        }
    };
    let packages: Vec<String> = sigmaos_dpkg::control::Control::parse_all(&control_text)
        .iter()
        .filter_map(|c| c.get("Package").map(|s| s.to_string()))
        .collect();

    // opackage — -p wins; else sole package stanza in control info.
    let oppackage = match &opts.package {
        Some(p) => p.clone(),
        None => match packages.len() {
            0 => error("no package stanza found in control info"),
            1 => packages[0].clone(),
            _ => error(&format!(
                "must specify package since control info has many ({})",
                packages.join(" ")
            )),
        },
    };

    let host_arch = opts
        .arch
        .clone()
        .unwrap_or_else(sigmaos_dpkg_architecture::get_host_arch);

    let mut symfile = SymbolFile::new(Some(host_arch.clone()), None);
    let mut ref_symfile = SymbolFile::new(Some(host_arch.clone()), None);

    // Load source-provided symbol information into BOTH symfiles.
    let source_symbol_files = [
        opts.input_file.clone(),
        opts.output_file.clone(),
        Some(format!("debian/{oppackage}.symbols.{host_arch}")),
        Some(format!("debian/symbols.{host_arch}")),
        Some(format!("debian/{oppackage}.symbols")),
        Some("debian/symbols".to_string()),
    ];
    for file in source_symbol_files.iter().flatten() {
        if Path::new(file).exists() {
            debug(1, &format!("Using references symbols from {file}"));
            symfile.load(file);
            if perl_true(&compare_raw) || !opts.quiet {
                ref_symfile.load(file);
            }
            break;
        }
    }

    // Scan package build dir looking for libraries.
    let files: Vec<String> = if opts.explicit_libs.is_empty() {
        scan_libraries(&opts.build_dir)
    } else {
        // -e paths are used verbatim (perl pushes $file unchanged).
        opts.explicit_libs.clone()
    };

    // Merge symbol information.
    setup_library_paths();
    let mut od = Objdump::new();
    for file in &files {
        debug(1, &format!("Scanning {file} for symbol information"));
        let objid = od.analyze(file);
        if objid.is_empty() {
            warning(&format!("Dpkg::Shlibs::Objdump couldn't parse {file}\n"));
            continue;
        }
        let Some(obj) = od.get_object(&objid) else {
            continue;
        };
        if !obj.soname.is_empty() {
            debug(1, &format!("Merging symbols from {file} as {}", obj.soname));
            if !symfile.has_object(&obj.soname) {
                symfile.create_object(&obj.soname, &[format!("{oppackage} #MINVER#")]);
            }
            symfile.merge_symbols(obj, &sourceversion);
        } else {
            debug(1, &format!("File {file} doesn't have a soname. Ignoring."));
        }
    }
    let od_ids: Vec<String> = od.object_ids();
    symfile.clear_except(&od_ids);

    // Write out symbols file. `$output` stays undef for -O (stdout);
    // it is set by -O<file> or defaulted to DEBIAN/symbols below.
    let mut output: Option<String> = opts.output_file.clone();
    if opts.stdout {
        // perl: $output = g_('<standard output>') in the stdout branch.
        output = Some("<standard output>".to_string());
        let text = symfile.output(
            opts.template_mode,
            opts.verbose,
            opts.verbose,
            Some(&oppackage),
        );
        print!("{text}");
    } else {
        if output.is_none() && !symfile.is_empty() {
            output = Some(format!("{}/DEBIAN/symbols", opts.build_dir));
            let debian = format!("{}/DEBIAN", opts.build_dir);
            if !Path::new(&debian).exists() {
                let _ = std::fs::create_dir(&debian);
            }
        }
        if let Some(out) = &output {
            debug(1, &format!("Storing symbols in {out}."));
            let text = symfile.output(
                opts.template_mode,
                opts.verbose,
                opts.verbose,
                Some(&oppackage),
            );
            write_symbols_file(out, &text);
        } else {
            debug(1, "No symbol information to store.");
        }
    }

    // Check if generated files differs from reference file.
    let mut exitcode: i32 = 0;

    if perl_true(&compare_raw) || !opts.quiet {
        // perl hash order is nondeterministic; the modal order is
        // sorted, so sort for the best stable approximation.
        let mut new_libs = symfile.new_libs(&ref_symfile);
        new_libs.sort();
        if !new_libs.is_empty() {
            compare_problem(
                &compare_raw,
                prog0,
                4,
                &format!(
                    "new libraries appeared in the symbols file: {}",
                    new_libs.join(" ")
                ),
                &mut exitcode,
            );
        }
        let mut lost_libs = symfile.lost_libs(&ref_symfile);
        lost_libs.sort();
        if !lost_libs.is_empty() {
            compare_problem(
                &compare_raw,
                prog0,
                3,
                &format!(
                    "some libraries disappeared in the symbols file: {}",
                    lost_libs.join(" ")
                ),
                &mut exitcode,
            );
        }
        if !symfile.new_symbols(&ref_symfile, false).is_empty() {
            compare_problem(
                &compare_raw,
                prog0,
                2,
                "some new symbols appeared in the symbols file: see diff output below",
                &mut exitcode,
            );
        }
        if !symfile.lost_symbols(&ref_symfile).is_empty() {
            compare_problem(
                &compare_raw,
                prog0,
                1,
                "some symbols or patterns disappeared in the symbols file: see diff output below",
                &mut exitcode,
            );
        }
    }

    if !opts.quiet {
        // Compare template symbols files before and after.
        let file_label = ref_symfile
            .file
            .clone()
            .unwrap_or_else(|| "new_symbol_file".into());
        // template_mode => 1; with_deprecated defaults to 1, matches 0.
        let before_text = ref_symfile.output(true, true, false, Some(&oppackage));
        let after_text = symfile.output(true, true, false, Some(&oppackage));

        if before_text != after_text {
            // `not defined($output)` — undef for -O stdout, or when the
            // symfile was empty and no -O<file> was given.
            if output.is_none() {
                warning("the generated symbols file is empty");
            } else if ref_symfile.file.is_some() {
                warning(&format!(
                    "{} doesn't match completely {}",
                    output.clone().unwrap(),
                    ref_symfile.file.clone().unwrap()
                ));
            } else {
                warning(&format!(
                    "no debian/symbols file used as basis for generating {}",
                    output.clone().unwrap()
                ));
            }
            // Real diff -u -L label a b — label uses underscores.
            let diff_label = format!("{file_label} ({oppackage}_{sourceversion}_{host_arch})");
            if let Some(diff) = find_command("diff") {
                let (fa, fb) = (
                    write_temp_symbols(&before_text),
                    write_temp_symbols(&after_text),
                );
                let _ = std::process::Command::new(&diff)
                    .args(["-u", "-L", &diff_label])
                    .arg(&fa)
                    .arg(&fb)
                    .status();
                // File::Temp objects are unlinked when they go out of scope.
                let _ = std::fs::remove_file(&fa);
                let _ = std::fs::remove_file(&fb);
            }
        }
    }

    exitcode
}

/// Perl truthiness: only `undef`, `""` and `"0"` are false.
fn perl_true(s: &str) -> bool {
    !s.is_empty() && s != "0"
}

/// Perl numification for `$compare >= $level`: leading numeric prefix,
/// `Argument "…" isn't numeric` warning at the caller's line when the
/// string is not fully numeric. Returns the numeric value.
fn perl_num(s: &str, prog0: &str) -> i64 {
    let t = s.trim_start_matches(|c: char| c.is_whitespace());
    let bytes = t.as_bytes();
    let mut i = 0;
    if i < bytes.len() && (bytes[i] == b'+' || bytes[i] == b'-') {
        i += 1;
    }
    let int_start = i;
    while i < bytes.len() && bytes[i].is_ascii_digit() {
        i += 1;
    }
    let mut saw_digits = i > int_start;
    if i < bytes.len() && bytes[i] == b'.' {
        let dot = i;
        i += 1;
        let frac_start = i;
        while i < bytes.len() && bytes[i].is_ascii_digit() {
            i += 1;
        }
        if i > frac_start || saw_digits {
            saw_digits = true;
            let _ = dot;
        } else {
            i = dot;
        }
    }
    if !saw_digits {
        perl_numeric_warn(s, prog0);
        return 0;
    }
    if i < bytes.len() && (bytes[i] == b'e' || bytes[i] == b'E') {
        let e = i;
        i += 1;
        if i < bytes.len() && (bytes[i] == b'+' || bytes[i] == b'-') {
            i += 1;
        }
        let exp_start = i;
        while i < bytes.len() && bytes[i].is_ascii_digit() {
            i += 1;
        }
        if i == exp_start {
            i = e;
        }
    }
    // Trailing whitespace is fine; anything else makes it non-numeric.
    if t[i..].trim().is_empty() {
        let numstr = &t[..i];
        return numstr.parse::<f64>().unwrap_or(0.0) as i64;
    }
    perl_numeric_warn(s, prog0);
    t[..i].parse::<f64>().unwrap_or(0.0) as i64
}

/// `Argument "…" isn't numeric in numeric ge (>=) at $0 line 273.`
fn perl_numeric_warn(raw: &str, prog0: &str) {
    let mut esc = String::new();
    for c in raw.chars() {
        match c {
            '\\' => esc.push_str("\\\\"),
            '"' => esc.push_str("\\\""),
            '\n' => esc.push_str("\\n"),
            '\t' => esc.push_str("\\t"),
            c if c.is_control() => esc.push_str(&format!("\\x{:02x}", c as u32)),
            c => esc.push(c),
        }
    }
    eprintln!("Argument \"{esc}\" isn't numeric in numeric ge (>=) at {prog0} line 273.");
}

/// `compare_problem($level, $msg)` — errormsg + exitcode when the
/// compare level reaches `$level`, else warning (quiet-gated).
fn compare_problem(compare_raw: &str, prog0: &str, level: i32, msg: &str, exitcode: &mut i32) {
    if perl_num(compare_raw, prog0) >= level as i64 {
        errormsg(msg);
        *exitcode = level;
    } else {
        warning(msg);
    }
}

fn write_symbols_file(path: &str, text: &str) {
    if path == "-" {
        print!("{text}");
        return;
    }
    if let Err(e) = std::fs::write(path, text) {
        syserr(&format!("cannot write {path}: {e}"));
    }
}

fn write_temp_symbols(text: &str) -> String {
    // File::Temp->new(TEMPLATE => 'dpkg-gensymbolsXXXXXX') — created in
    // the current directory with 6 random [A-Za-z0-9] chars.
    const ALPHABET: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789";
    let mut suffix = String::with_capacity(6);
    if let Ok(mut f) = std::fs::File::open("/dev/urandom") {
        use std::io::Read;
        let mut buf = [0u8; 6];
        if f.read_exact(&mut buf).is_ok() {
            for b in buf {
                suffix.push(ALPHABET[(b % 62) as usize] as char);
            }
        }
    }
    if suffix.len() < 6 {
        static COUNTER: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let n = COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        suffix = format!("{n:06}");
    }
    let name = format!("dpkg-gensymbols{suffix}");
    let _ = std::fs::write(&name, text);
    name
}
