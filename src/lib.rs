// SPDX-License-Identifier: GPL-3.0-or-later
//! unexpand — convert blanks to tabs (GNU unexpand-compatible).
//!
//! Faithful port of GNU coreutils `unexpand.c` + `expand-common.c`:
//! pending-blank buffering, tab-stop lists with `/` extend and `+`
//! increment suffixes, `-a`/`--first-only` modes, backspace tracking.

#![forbid(unsafe_code)]
#![warn(missing_docs)]

/// Tab-stop specification shared by expand/unexpand (expand-common.c).
#[derive(Debug, Default, Clone)]
pub struct TabStops {
    tab_size: u64,
    tab_list: Vec<u64>,
    extend_size: u64,
    increment_size: u64,
}

/// Errors from tab-stop parsing/validation. Payloads are raw bytes so
/// non-UTF-8 arguments round-trip like the reference's byte strings.
#[derive(Debug, thiserror::Error)]
pub enum TabError {
    /// A '/' or '+' specifier appeared after digits started.
    #[error("'/' specifier not at start of number: ‘{}’", String::from_utf8_lossy(.0))]
    SlashNotAtStart(Vec<u8>),
    /// '+' specifier appeared after digits started.
    #[error("'+' specifier not at start of number: ‘{}’", String::from_utf8_lossy(.0))]
    PlusNotAtStart(Vec<u8>),
    /// Invalid character in the tab-stop list.
    #[error("tab size contains invalid character(s): ‘{}’", String::from_utf8_lossy(.0))]
    InvalidChars(Vec<u8>),
    /// Numeric overflow in a tab stop.
    #[error("tab stop is too large ‘{}’", String::from_utf8_lossy(.0))]
    TooLarge(Vec<u8>),
    /// '/' used more than once.
    #[error("'/' specifier only allowed with the last value")]
    ExtendTwice,
    /// '+' used more than once.
    #[error("'+' specifier only allowed with the last value")]
    IncrementTwice,
    /// A tab stop of zero.
    #[error("tab size cannot be 0")]
    Zero,
    /// Stops must strictly increase.
    #[error("tab sizes must be ascending")]
    NotAscending,
    /// '/' and '+' are mutually exclusive.
    #[error("'/' specifier is mutually exclusive with '+'")]
    MutuallyExclusive,
}

impl TabStops {
    /// Empty spec; finalize() applies the default of 8.
    pub fn new() -> Self {
        Self::default()
    }

    /// Add an explicit tab stop (column number, first column is 0).
    pub fn add_stop(&mut self, tabval: u64) {
        self.tab_list.push(tabval);
    }

    /// Parse a `-t` argument: comma/blank separated stops, with `/N`
    /// (extend) and `+N` (increment) suffix entries.
    ///
    /// Mirrors `parse_tab_stops()`: collects every diagnostic (some
    /// errors do not abort the scan immediately) and returns them all;
    /// an empty vec means the spec parsed cleanly.
    pub fn parse(&mut self, stops: &[u8]) -> Vec<TabError> {
        let b = stops;
        let mut errors = Vec::new();
        let mut i = 0usize;
        let mut have_tabval = false;
        let mut tabval: u64 = 0;
        let mut extend_tabval = false;
        let mut increment_tabval = false;
        let mut num_start = 0usize;
        let mut ok = true;

        while i < b.len() {
            let ch = b[i];
            if ch == b',' || ch == b' ' || ch == b'\t' {
                if have_tabval {
                    let r = if extend_tabval {
                        self.set_extend(tabval)
                    } else if increment_tabval {
                        self.set_increment(tabval)
                    } else {
                        self.add_stop(tabval);
                        Ok(())
                    };
                    if let Err(e) = r {
                        errors.push(e);
                        ok = false;
                        break;
                    }
                    have_tabval = false;
                }
            } else if ch == b'/' {
                if have_tabval {
                    errors.push(TabError::SlashNotAtStart(b[i..].to_vec()));
                    ok = false;
                }
                extend_tabval = true;
                increment_tabval = false;
            } else if ch == b'+' {
                if have_tabval {
                    errors.push(TabError::PlusNotAtStart(b[i..].to_vec()));
                    ok = false;
                }
                increment_tabval = true;
                extend_tabval = false;
            } else if ch.is_ascii_digit() {
                if !have_tabval {
                    tabval = 0;
                    have_tabval = true;
                    num_start = i;
                }
                let d = (ch - b'0') as u64;
                match tabval.checked_mul(10).and_then(|v| v.checked_add(d)) {
                    Some(v) => tabval = v,
                    None => {
                        let len = b[num_start..]
                            .iter()
                            .take_while(|c| c.is_ascii_digit())
                            .count();
                        errors.push(TabError::TooLarge(b[num_start..num_start + len].to_vec()));
                        ok = false;
                        // Skip the rest of this digit run, like the
                        // reference's `stops = num_start + len - 1`.
                        i = num_start + len - 1;
                    }
                }
            } else {
                errors.push(TabError::InvalidChars(b[i..].to_vec()));
                ok = false;
                break;
            }
            i += 1;
        }
        if ok && have_tabval {
            let r = if extend_tabval {
                self.set_extend(tabval)
            } else if increment_tabval {
                self.set_increment(tabval)
            } else {
                self.add_stop(tabval);
                Ok(())
            };
            if let Err(e) = r {
                errors.push(e);
            }
        }
        errors
    }

    fn set_extend(&mut self, tabval: u64) -> Result<(), TabError> {
        if self.extend_size != 0 {
            return Err(TabError::ExtendTwice);
        }
        self.extend_size = tabval;
        Ok(())
    }

    fn set_increment(&mut self, tabval: u64) -> Result<(), TabError> {
        if self.increment_size != 0 {
            return Err(TabError::IncrementTwice);
        }
        self.increment_size = tabval;
        Ok(())
    }

    /// Validate stops and resolve the effective mode (finalize_tab_stops).
    pub fn finalize(&mut self) -> Result<(), TabError> {
        let mut prev = 0u64;
        for &t in &self.tab_list {
            if t == 0 {
                return Err(TabError::Zero);
            }
            if t <= prev {
                return Err(TabError::NotAscending);
            }
            prev = t;
        }
        if self.increment_size != 0 && self.extend_size != 0 {
            return Err(TabError::MutuallyExclusive);
        }
        if self.tab_list.is_empty() {
            self.tab_size = if self.extend_size != 0 {
                self.extend_size
            } else if self.increment_size != 0 {
                self.increment_size
            } else {
                8
            };
        } else if self.tab_list.len() == 1 && self.extend_size == 0 && self.increment_size == 0 {
            self.tab_size = self.tab_list[0];
        } else {
            self.tab_size = 0;
        }
        Ok(())
    }

    /// Next tab column after `column` (0-based count of chars so far).
    /// Returns (column, last_tab). Mirrors get_next_tab_column.
    pub fn next_column(&self, column: u64, tab_index: &mut usize) -> (u64, bool) {
        if self.tab_size != 0 {
            return (
                column.wrapping_add(self.tab_size - column % self.tab_size),
                false,
            );
        }
        while *tab_index < self.tab_list.len() {
            let tab = self.tab_list[*tab_index];
            if column < tab {
                return (tab, false);
            }
            *tab_index += 1;
        }
        if self.extend_size != 0 {
            return (
                column.wrapping_add(self.extend_size - column % self.extend_size),
                false,
            );
        }
        if self.increment_size != 0 {
            let end_tab = self.tab_list[self.tab_list.len() - 1];
            return (
                column.wrapping_add(
                    self.increment_size
                        .wrapping_sub(column.wrapping_sub(end_tab) % self.increment_size),
                ),
                false,
            );
        }
        (0, true)
    }
}

/// Unexpand blanks to tabs. `convert_entire_line` = -a (all blanks);
/// otherwise only leading blank runs are converted.
pub fn unexpand(
    data: &[u8],
    stops: &TabStops,
    convert_entire_line: bool,
) -> Result<Vec<u8>, String> {
    let mut out = Vec::with_capacity(data.len() + 16);
    let mut i = 0usize;
    let mut done = false;
    while !done {
        // per-line state (fresh for each input line, like fmt.c/unexpand.c)
        let mut convert = true;
        let mut column: u64 = 0;
        let mut tab_index: usize = 0;
        let mut one_blank_before_tab_stop = false;
        let mut prev_blank = true;
        let mut pending: Vec<u8> = Vec::new();

        loop {
            // c = -1 models EOF, exactly like getc() returning EOF
            let c: i32 = if i < data.len() {
                let c = data[i] as i32;
                i += 1;
                c
            } else {
                -1
            };
            let mut ch = c;
            let mut skip_put = false;
            if convert {
                let blank = c == b' ' as i32 || c == b'\t' as i32;
                if blank {
                    let (next_tab_column, last_tab) = stops.next_column(column, &mut tab_index);
                    if last_tab {
                        convert = false;
                    }
                    if convert {
                        if next_tab_column < column {
                            return Err("input line is too long".into());
                        }
                        if c == b'\t' as i32 {
                            column = next_tab_column;
                            if !pending.is_empty() {
                                pending[0] = b'\t';
                            }
                            pending.truncate(if one_blank_before_tab_stop { 1 } else { 0 });
                        } else {
                            column = column.wrapping_add(1);
                            if !(prev_blank && column == next_tab_column) {
                                if column == next_tab_column {
                                    one_blank_before_tab_stop = true;
                                }
                                pending.push(b' ');
                                skip_put = true;
                            } else {
                                if pending.is_empty() {
                                    pending.push(b'\t');
                                } else {
                                    pending[0] = b'\t';
                                }
                                ch = b'\t' as i32;
                                pending.truncate(if one_blank_before_tab_stop { 1 } else { 0 });
                            }
                        }
                    }
                } else if c == 0x08 {
                    column = column.saturating_sub(1);
                    tab_index = tab_index.saturating_sub(1);
                } else {
                    column = column.wrapping_add(1);
                    if column == 0 {
                        return Err("input line is too long".into());
                    }
                }

                if !skip_put {
                    if pending.len() > 1 && one_blank_before_tab_stop {
                        pending[0] = b'\t';
                    }
                    out.extend_from_slice(&pending);
                    pending.clear();
                    one_blank_before_tab_stop = false;
                }

                prev_blank = blank;
                convert &= convert_entire_line || blank;
            }

            if c < 0 {
                done = true;
                break;
            }
            if !skip_put {
                out.push(ch as u8);
            }
            if ch == b'\n' as i32 {
                break;
            }
        }
    }
    Ok(out)
}

/// `quotef()` from the reference: shell-style quoting for file names.
/// Bare when the name is shell-simple, `'...'` otherwise, `"..."` when a
/// single quote is present but nothing that is special inside double
/// quotes, and `$'...'` ANSI-C escapes for control/non-printable bytes.
pub fn quotef(name: &[u8]) -> Vec<u8> {
    fn shell_safe(b: u8, first: bool) -> bool {
        b.is_ascii_alphanumeric()
            || matches!(
                b,
                b'_' | b'-' | b'.' | b'/' | b',' | b'%' | b'@' | b'+' | b']' | b'}' | b'#'
            )
            || (b == b'~' && !first)
    }

    if name.is_empty() {
        return b"''".to_vec();
    }
    let needs_quote = name
        .iter()
        .enumerate()
        .any(|(i, &b)| !shell_safe(b, i == 0));
    if !needs_quote {
        return name.to_vec();
    }

    // Double-quote style when a single quote is present but the string
    // contains nothing special inside double quotes.
    let has_sq = name.contains(&b'\'');
    let dq_safe = !name
        .iter()
        .any(|&b| matches!(b, b'"' | b'$' | b'`' | b'\\') || !(0x20..=0x7e).contains(&b));
    if has_sq && dq_safe {
        let mut out = vec![b'"'];
        out.extend_from_slice(name);
        out.push(b'"');
        return out;
    }

    // Single-quote style: printable runs inside '...', controls in $'...'.
    // A leading control run is preceded by an empty '' segment.
    let mut out = Vec::new();
    if !(0x20..=0x7e).contains(&name[0]) {
        out.extend_from_slice(b"''");
    }
    let mut i = 0usize;
    while i < name.len() {
        let b = name[i];
        if (0x20..=0x7e).contains(&b) {
            // printable run (may be empty -> emits '')
            let start = i;
            while i < name.len() && (0x20..=0x7e).contains(&name[i]) {
                i += 1;
            }
            out.push(b'\'');
            let mut j = start;
            while j < i {
                if name[j] == b'\'' {
                    out.extend_from_slice(b"'\\''");
                } else {
                    out.push(name[j]);
                }
                j += 1;
            }
            out.push(b'\'');
        } else {
            // ANSI-C $'...' escape run
            let start = i;
            while i < name.len() && !(0x20..=0x7e).contains(&name[i]) {
                i += 1;
            }
            out.extend_from_slice(b"$'");
            for &c in &name[start..i] {
                match c {
                    0x07 => out.extend_from_slice(b"\\a"),
                    0x08 => out.extend_from_slice(b"\\b"),
                    b'\t' => out.extend_from_slice(b"\\t"),
                    b'\n' => out.extend_from_slice(b"\\n"),
                    0x0b => out.extend_from_slice(b"\\v"),
                    0x0c => out.extend_from_slice(b"\\f"),
                    b'\r' => out.extend_from_slice(b"\\r"),
                    b'\\' => out.extend_from_slice(b"\\\\"),
                    b'\'' => out.extend_from_slice(b"\\'"),
                    b'"' => out.extend_from_slice(b"\\\""),
                    _ => out.extend_from_slice(format!("\\{:03o}", c).as_bytes()),
                }
            }
            out.push(b'\'');
        }
    }
    out
}
