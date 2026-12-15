// SPDX-License-Identifier: GPL-3.0-or-later
use std::io::Write;
use std::process::{Command, Stdio};

fn unexpand(args: &[&str], input: &[u8]) -> (Vec<u8>, String, i32) {
    let mut c = Command::new(env!("CARGO_BIN_EXE_unexpand"))
        .args(args)
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    use std::io::Write;
    c.stdin.as_mut().unwrap().write_all(input).unwrap();
    let out = c.wait_with_output().unwrap();
    (
        out.stdout,
        String::from_utf8_lossy(&out.stderr).to_string(),
        out.status.code().unwrap_or(-1),
    )
}

#[test]
fn leading_blanks_only_by_default() {
    let (o, _, _) = unexpand(&[], b"a       b\n");
    assert_eq!(o, b"a       b\n");
    let (o2, _, _) = unexpand(&[], b"        a\n");
    assert_eq!(o2, b"\ta\n");
}

#[test]
fn all_mode_converts_everything() {
    let (o, _, _) = unexpand(&["-a"], b"a       b       c\n");
    assert_eq!(o, b"a\tb\tc\n");
}

#[test]
fn first_only_overrides_all() {
    let (o, _, _) = unexpand(&["-a", "--first-only"], b"a       b\n");
    assert_eq!(o, b"a       b\n");
}

#[test]
fn tab_size_option() {
    let (o, _, _) = unexpand(&["-a", "-t", "4"], b"a       b       c\n");
    assert_eq!(o, b"a\t\tb\t\tc\n");
}

#[test]
fn digit_and_comma_stops() {
    let (o, _, _) = unexpand(&["-4,5"], b"    x     y\n");
    assert_eq!(o, b"\tx     y\n");
}

#[test]
fn single_blank_before_stop_kept() {
    // "x  y" with tab stops every 2 -> "x\t y"
    let (o, _, _) = unexpand(&["-t", "2"], b"x  y\n");
    assert_eq!(o, b"x\t y\n");
}

#[test]
fn trailing_pending_flushed_at_eof() {
    let (o, _, _) = unexpand(&["-a"], b"a  ");
    assert_eq!(o, b"a  ");
}

#[test]
fn backspace_recalculates() {
    let (o, _, _) = unexpand(&["-a"], b"ab\x08        c\n");
    assert_eq!(o, b"ab\x08\t c\n");
}

#[test]
fn zero_tab_size_error() {
    let (_, err, rc) = unexpand(&["-t", "0"], b"");
    assert_eq!(rc, 1);
    assert!(err.contains("tab size cannot be 0"));
}

#[test]
fn missing_file_error() {
    let o = Command::new(env!("CARGO_BIN_EXE_unexpand"))
        .arg("/nonexistent-unexpand-file")
        .output()
        .unwrap();
    assert_eq!(o.status.code(), Some(1));
    let err = String::from_utf8_lossy(&o.stderr);
    assert!(err.contains("/nonexistent-unexpand-file: No such file or directory"));
}

#[test]
fn version_flag() {
    let (o, _, rc) = unexpand(&["--version"], b"");
    assert_eq!(rc, 0);
    assert!(o.starts_with(b"unexpand (GNU coreutils) 9.4"));
}

#[test]
fn options_after_operands_are_permuted() {
    // Arrange — GNU getopt permutes: -a applies even after the file arg
    let dir = std::env::temp_dir().join(format!("unexpand-test-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let f = dir.join("in.txt");
    std::fs::write(&f, b"a        b        c\n").unwrap();

    // Act
    let o = Command::new(env!("CARGO_BIN_EXE_unexpand"))
        .arg(&f)
        .arg("-a")
        .output()
        .unwrap();

    // Assert
    assert_eq!(o.status.code(), Some(0));
    assert_eq!(o.stdout, b"a\t b\t  c\n");
}

#[test]
fn first_only_wins_in_any_order() {
    // Arrange — --first-only wins regardless of option order
    let (o1, _, _) = unexpand(&["-a", "--first-only"], b"a        b        c\n");
    let (o2, _, _) = unexpand(&["--first-only", "-a"], b"a        b        c\n");

    // Assert — leading 'a' stops conversion; blanks pass through
    assert_eq!(o1, b"a        b        c\n");
    assert_eq!(o2, o1);
}

#[test]
fn digit_options_do_not_enable_all() {
    // Arrange — bare digit/comma stops leave convert_entire_line off
    let (o, _, _) = unexpand(&["-4"], b"a        b\n");
    assert_eq!(o, b"a        b\n");
    let (o2, _, _) = unexpand(&["-t", "4"], b"a        b\n");
    assert_eq!(o2, b"a\t\t b\n");
}

#[test]
fn tab_spec_reports_multiple_errors() {
    // Arrange — '/' after digits does not abort the scan
    let (_, err, rc) = unexpand(&["-t", "1/2/3"], b"");

    // Assert
    assert_eq!(rc, 1);
    assert!(err.contains("specifier not at start of number: ‘/2/3’"));
    assert!(err.contains("specifier not at start of number: ‘/3’"));
}

#[test]
fn file_error_quotes_names() {
    // Arrange
    let o = Command::new(env!("CARGO_BIN_EXE_unexpand"))
        .arg("no such file")
        .output()
        .unwrap();

    // Assert
    assert_eq!(o.status.code(), Some(1));
    let err = String::from_utf8_lossy(&o.stderr);
    assert!(err.contains("'no such file': No such file or directory"));
}

// ---------------------------------------------------------------------------
// Binary-level differential tests vs GNU unexpand
// ---------------------------------------------------------------------------

fn unexpand_shim_dir(gnu: bool) -> std::path::PathBuf {
    static OURS: std::sync::OnceLock<std::path::PathBuf> = std::sync::OnceLock::new();
    static GNU: std::sync::OnceLock<std::path::PathBuf> = std::sync::OnceLock::new();
    let slot = if gnu { &GNU } else { &OURS };
    slot.get_or_init(|| {
        let tag = if gnu { "gnu" } else { "sigmaos" };
        let dir = std::env::temp_dir().join(format!(
            "sigmaos-unexpand-{tag}-shim-{}",
            std::process::id()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let link = dir.join("unexpand");
        let _ = std::fs::remove_file(&link);
        let target = if gnu {
            "/usr/bin/unexpand"
        } else {
            env!("CARGO_BIN_EXE_unexpand")
        };
        std::os::unix::fs::symlink(target, &link).unwrap();
        dir
    })
    .clone()
}

fn run_unexpand(
    shim: &std::path::Path,
    args: &[&str],
    input: &[u8],
) -> (Option<i32>, Vec<u8>, Vec<u8>) {
    let mut child = Command::new("unexpand")
        .args(args)
        .current_dir("/tmp")
        .env("PATH", format!("{}:/usr/bin:/bin", shim.display()))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child.stdin.take().unwrap().write_all(input).unwrap();
    let out = child.wait_with_output().unwrap();
    (out.status.code(), out.stdout, out.stderr)
}

#[test]
fn binary_matches_gnu_matrix() {
    let inputs: &[&[u8]] = &[
        b"",
        b"        x\n",
        b"                y\n",
        b"a       b\n",
        b"  x       y\n",
        b"\t\t\tx\n",
        b"a\tb\n",
        b" \t \t x\n",
        b"no newline      ",
        b"a\x08b       c\n",
        b"x",
        &[b' '; 50],
        b"        ",
        b" \t",
        b"word       word\n",
        b"\t \t mixed \t blanks\n",
    ];
    let cases: &[&[&str]] = &[
        &[],
        &["-a"],
        &["--all"],
        &["-t", "4"],
        &["-t4"],
        &["-4"],
        &["-12"],
        &["-4", "-8"],
        &["-4", ",", "-8"],
        &["-t", "1,5,9"],
        &["-t", "4,/8"],
        &["-t", "4,+3"],
        &["-t", "/8"],
        &["-t", "+4"],
        &["-t", "0"],
        &["-t", "3,3"],
        &["-t", "5,2"],
        &["-t", "x"],
        &["-t", "12x"],
        &["-t", "99999999999999999999"],
        &["-t", "1,,2"],
        &["--first-only"],
        &["--first-only", "-a", "-t4"],
        &["-a", "--first-only"],
        &["-t4", "--first-only"],
        &["--tabs=4"],
        &["--tabs", "4,8"],
        &["--t", "5"],
        &["--f"],
        &["--a"],
        &["--help"],
        &["--version"],
        &["--bogus"],
        &["-x"],
        &["-t"],
        &["--tabs"],
        &["-t-5"],
        &["-t", "+"],
        &["-t", "/"],
        &["-w"],
        &["-a4"],
        &["-4a"],
        &["-t4", "-t8"],
        &["-a", "-t", "2,6,/3"],
        &["-t", "2,6,+3"],
        &["-"],
        &["--", "-"],
        &["-t4", "-"],
    ];
    for args in cases {
        for inp in inputs {
            let gnu = run_unexpand(&unexpand_shim_dir(true), args, inp);
            let ours = run_unexpand(&unexpand_shim_dir(false), args, inp);
            assert_eq!(
                ours,
                gnu,
                "unexpand {args:?} on {:?} differs\ngnu: {:?}\nours: {:?}",
                String::from_utf8_lossy(&inp[..inp.len().min(40)]),
                gnu,
                ours
            );
        }
    }

    // file operands: continuous stream across boundaries
    let base = std::env::temp_dir().join(format!("sigmaos-unexpand-test-{}", std::process::id()));
    std::fs::create_dir_all(&base).unwrap();
    std::fs::write(base.join("a"), b"x       y").unwrap();
    std::fs::write(base.join("b"), b"        z\n").unwrap();
    for args in [
        &["a", "b"][..],
        &["-t4", "a", "b"][..],
        &["a", "-t4", "b"][..],
        &["nofile", "a"][..],
        &["a", "nofile", "b"][..],
        &["-", "a"][..],
        &["a", "-", "b"][..],
        &["--", "-t4"][..],
        &["-a", "a", "b"][..],
    ] {
        let gnu = run_unexpand_cwd(&unexpand_shim_dir(true), args, &base, b"STDIN       IN\n");
        let ours = run_unexpand_cwd(&unexpand_shim_dir(false), args, &base, b"STDIN       IN\n");
        assert_eq!(ours, gnu, "file-operand case {args:?}");
    }
    let _ = std::fs::remove_dir_all(&base);
}

fn run_unexpand_cwd(
    shim: &std::path::Path,
    args: &[&str],
    cwd: &std::path::Path,
    input: &[u8],
) -> (Option<i32>, Vec<u8>, Vec<u8>) {
    let mut child = Command::new("unexpand")
        .args(args)
        .current_dir(cwd)
        .env("PATH", format!("{}:/usr/bin:/bin", shim.display()))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child.stdin.take().unwrap().write_all(input).unwrap();
    let out = child.wait_with_output().unwrap();
    (out.status.code(), out.stdout, out.stderr)
}
