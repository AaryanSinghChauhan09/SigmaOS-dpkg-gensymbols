//! AAA CLI integration tests for sigmaos-dpkg-gensymbols.

use std::process::Command;

fn bin() -> std::path::PathBuf {
    std::path::PathBuf::from(env!("CARGO_BIN_EXE_sigmaos-dpkg-gensymbols"))
}

// ── Arrange helpers ────────────────────────────────────────────────────

fn tmp_dir(name: &str) -> std::path::PathBuf {
    let d = std::env::temp_dir().join(format!(
        "sigmaos-gensymbols-{}-{}-{}",
        name,
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::create_dir_all(d.join("debian")).unwrap();
    d
}

/// Minimal package tree: debian/control + debian/changelog.
fn pkg_tree(name: &str) -> std::path::PathBuf {
    let d = tmp_dir(name);
    std::fs::write(
        d.join("debian/control"),
        "Source: foo\nPackage: foo\nVersion: 1.0-1\nArchitecture: amd64\n\
         Maintainer: A U Thor <a@b.c>\nDescription: test\n",
    )
    .unwrap();
    std::fs::write(
        d.join("debian/changelog"),
        "foo (1.0-1) unstable; urgency=low\n\n  * initial.\n\n \
         -- A U Thor <a@b.c>  Wed, 10 Dec 2026 00:00:00 +0000\n",
    )
    .unwrap();
    d
}

// ── version / help ────────────────────────────────────────────────────

#[test]
fn version_flag_prints_version() {
    // Act
    let out = Command::new(bin()).arg("--version").output().unwrap();
    // Assert
    assert!(out.status.success());
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(stdout.contains("sigmaos-dpkg-gensymbols"));
    assert!(stdout.contains("free software"));
}

#[test]
fn help_flag_exits_zero_on_stdout() {
    // Act
    let out = Command::new(bin()).arg("--help").output().unwrap();
    // Assert — real usage() prints to stdout
    assert!(out.status.success());
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(stdout.contains("Usage: sigmaos-dpkg-gensymbols"));
    assert!(stdout.contains("-l<library-path>"));
}

// ── option errors (usageerr → exit 2) ─────────────────────────────────

#[test]
fn unknown_option_is_usageerr() {
    // Act
    let out = Command::new(bin()).arg("-z").output().unwrap();
    // Assert
    assert_eq!(out.status.code(), Some(2));
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(stderr.contains("unknown option '-z'"));
    assert!(stderr.contains("Use --help for program usage information."));
}

#[test]
fn empty_option_argument_is_unknown() {
    // -v with no value fails the -v(.+) match → usageerr.
    let out = Command::new(bin()).arg("-v").output().unwrap();
    assert_eq!(out.status.code(), Some(2));
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(stderr.contains("unknown option '-v'"));
}

#[test]
fn check_level_accepts_single_digit() {
    // -c5 is accepted by the real tool (no range check).
    let dir = pkg_tree("c5");
    let out = Command::new(bin())
        .args(["-pfoo", "-c5"])
        .current_dir(&dir)
        .output()
        .unwrap();
    std::fs::remove_dir_all(&dir).ok();
    // No libraries → empty symfile → exit 0 (diff of two empty templates).
    assert_eq!(out.status.code(), Some(0));
}

#[test]
fn check_level_rejects_nondigit() {
    let out = Command::new(bin()).arg("-cx").output().unwrap();
    assert_eq!(out.status.code(), Some(2));
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(stderr.contains("unknown option '-cx'"));
}

// ── package-name validation ───────────────────────────────────────────

#[test]
fn illegal_package_name_errors() {
    let dir = pkg_tree("badpkg");
    let out = Command::new(bin())
        .args(["-pFOO", "-v1.0"])
        .current_dir(&dir)
        .output()
        .unwrap();
    std::fs::remove_dir_all(&dir).ok();
    assert_ne!(out.status.code(), Some(0));
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(stderr.contains("illegal package name 'FOO'"));
    assert!(stderr.contains("character 'F' not allowed"));
}

#[test]
fn leading_dash_package_name_errors() {
    let dir = pkg_tree("dashpkg");
    let out = Command::new(bin())
        .args(["-p-foo", "-v1.0"])
        .current_dir(&dir)
        .output()
        .unwrap();
    std::fs::remove_dir_all(&dir).ok();
    assert_ne!(out.status.code(), Some(0));
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(stderr.contains("must start with an alphanumeric character"));
}

// ── missing inputs ────────────────────────────────────────────────────

#[test]
fn missing_changelog_errors_when_no_version() {
    // No -v and no debian/changelog → parser error.
    let dir = tmp_dir("nochlog");
    let out = Command::new(bin())
        .args(["-pfoo"])
        .current_dir(&dir)
        .output()
        .unwrap();
    std::fs::remove_dir_all(&dir).ok();
    assert_ne!(out.status.code(), Some(0));
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(stderr.contains("cannot open file debian/changelog"));
}

#[test]
fn missing_control_errors_even_with_package() {
    // -p given but debian/control unreadable → Control::Info->new dies.
    let dir = tmp_dir("noctrl");
    std::fs::write(
        dir.join("debian/changelog"),
        "foo (1.0-1) unstable; urgency=low\n\n  * x.\n\n \
         -- A U Thor <a@b.c>  Wed, 10 Dec 2026 00:00:00 +0000\n",
    )
    .unwrap();
    let out = Command::new(bin())
        .args(["-pfoo", "-v1.0"])
        .current_dir(&dir)
        .output()
        .unwrap();
    std::fs::remove_dir_all(&dir).ok();
    assert_ne!(out.status.code(), Some(0));
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(stderr.contains("cannot read debian/control"));
}

#[test]
fn package_defaults_to_sole_control_stanza() {
    // No -p: single Package stanza → used automatically.
    let dir = pkg_tree("solepkg");
    let out = Command::new(bin())
        .args(["-v1.0", "-q"])
        .current_dir(&dir)
        .output()
        .unwrap();
    std::fs::remove_dir_all(&dir).ok();
    assert_eq!(out.status.code(), Some(0));
}

#[test]
fn multiple_control_stanzas_require_package() {
    let dir = tmp_dir("multipkg");
    std::fs::write(
        dir.join("debian/control"),
        "Package: foo\nVersion: 1.0-1\n\nPackage: bar\nVersion: 1.0-1\n",
    )
    .unwrap();
    std::fs::write(
        dir.join("debian/changelog"),
        "foo (1.0-1) unstable; urgency=low\n\n  * x.\n\n \
         -- A U Thor <a@b.c>  Wed, 10 Dec 2026 00:00:00 +0000\n",
    )
    .unwrap();
    let out = Command::new(bin())
        .args(["-v1.0"])
        .current_dir(&dir)
        .output()
        .unwrap();
    std::fs::remove_dir_all(&dir).ok();
    assert_ne!(out.status.code(), Some(0));
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(stderr.contains("must specify package since control info has many"));
}
