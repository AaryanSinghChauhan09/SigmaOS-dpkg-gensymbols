//! AAA CLI integration tests for sigmaos-dpkg-gensymbols.

use std::process::Command;

fn bin() -> std::path::PathBuf {
    std::path::PathBuf::from(env!("CARGO_BIN_EXE_sigmaos-dpkg-gensymbols"))
}

// ── Arrange helper ─────────────────────────────────────────────────────

fn tmp_dir(name: &str) -> std::path::PathBuf {
    let d = std::env::temp_dir().join(format!(
        "sigmaos-gensymbols-{}-{}",
        name,
        std::process::id()
    ));
    std::fs::create_dir_all(&d).unwrap();
    d
}

// ── Test 1: --version ─────────────────────────────────────────────────

#[test]
fn version_flag_prints_version() {
    // Arrange
    // Act
    let out = Command::new(bin()).arg("--version").output().unwrap();
    // Assert
    assert!(out.status.success());
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(stdout.contains("sigmaos-dpkg-gensymbols"));
}

// ── Test 2: --help ────────────────────────────────────────────────────

#[test]
fn help_flag_exits_zero() {
    // Arrange
    // Act
    let out = Command::new(bin()).arg("--help").output().unwrap();
    // Assert
    assert!(out.status.success());
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(stderr.contains("Usage:"));
}

// ── Test 3: missing -p fails with exit 2 ─────────────────────────────

#[test]
fn missing_package_name_exits_two() {
    // Arrange — no -p flag
    let dir = tmp_dir("nopkg");
    // Act
    let out = Command::new(bin())
        .arg("-O") // stdout output so we don't need DEBIAN/
        .arg(format!("-P{}", dir.display()))
        .output()
        .unwrap();
    // Assert
    std::fs::remove_dir_all(&dir).ok();
    assert_eq!(out.status.code(), Some(2));
}

// ── Test 4: illegal package name exits 2 ─────────────────────────────

#[test]
fn illegal_package_name_exits_two() {
    // Arrange
    let dir = tmp_dir("illpkg");
    // Act
    let out = Command::new(bin())
        .args(["-pILLEGAL_NAME", "-O", &format!("-P{}", dir.display())])
        .output()
        .unwrap();
    // Assert
    std::fs::remove_dir_all(&dir).ok();
    assert_eq!(out.status.code(), Some(2));
}

// ── Test 5: empty build tree, stdout output, check level 0 ───────────

#[test]
fn empty_tree_level0_exits_zero() {
    // Arrange — build dir with no libraries
    let dir = tmp_dir("empty");
    // Act
    let out = Command::new(bin())
        .args(["-pfoo", "-c0", "-O", "-q", &format!("-P{}", dir.display())])
        .output()
        .unwrap();
    // Assert
    std::fs::remove_dir_all(&dir).ok();
    // With -q and -c0 and no libraries: exit 0, empty stdout
    assert_eq!(out.status.code(), Some(0));
}

// ── Test 6: -c option range validation ───────────────────────────────

#[test]
fn invalid_check_level_exits_two() {
    // Arrange
    let dir = tmp_dir("badlevel");
    // Act
    let out = Command::new(bin())
        .args(["-pfoo", "-c9", &format!("-P{}", dir.display())])
        .output()
        .unwrap();
    // Assert
    std::fs::remove_dir_all(&dir).ok();
    assert_eq!(out.status.code(), Some(2));
}
