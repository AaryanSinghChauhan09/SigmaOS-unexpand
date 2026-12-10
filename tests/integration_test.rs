// SPDX-License-Identifier: GPL-3.0-or-later
use std::process::Command;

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
    assert!(String::from_utf8_lossy(&o.stderr).contains("cannot open"));
}

#[test]
fn version_flag() {
    let (o, _, rc) = unexpand(&["--version"], b"");
    assert_eq!(rc, 0);
    assert!(o.starts_with(b"unexpand (GNU coreutils)"));
}
