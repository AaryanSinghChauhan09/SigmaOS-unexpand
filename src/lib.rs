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

/// Errors from tab-stop parsing/validation.
#[derive(Debug, thiserror::Error)]
pub enum TabError {
    /// A '/' or '+' specifier appeared after digits started.
    #[error("'/' specifier not at start of number: \u{2018}{0}\u{2019}")]
    SlashNotAtStart(String),
    /// '+' specifier appeared after digits started.
    #[error("'+' specifier not at start of number: \u{2018}{0}\u{2019}")]
    PlusNotAtStart(String),
    /// Invalid character in the tab-stop list.
    #[error("tab size contains invalid character(s): \u{2018}{0}\u{2019}")]
    InvalidChars(String),
    /// Numeric overflow in a tab stop.
    #[error("tab stop is too large \u{2018}{0}\u{2019}")]
    TooLarge(String),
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
    pub fn parse(&mut self, stops: &str) -> Result<(), TabError> {
        let b = stops.as_bytes();
        let mut i = 0;
        let mut have_tabval = false;
        let mut tabval: u64 = 0;
        let mut extend_tabval = false;
        let mut increment_tabval = false;
        let mut num_start = 0usize;
        let ok = true;

        while i < b.len() {
            let ch = b[i];
            if ch == b',' || ch == b' ' || ch == b'\t' {
                if have_tabval {
                    if extend_tabval {
                        self.set_extend(tabval)?;
                    } else if increment_tabval {
                        self.set_increment(tabval)?;
                    } else {
                        self.add_stop(tabval);
                    }
                    have_tabval = false;
                }
            } else if ch == b'/' {
                if have_tabval {
                    return Err(TabError::SlashNotAtStart(stops[i..].to_string()));
                }
                extend_tabval = true;
                increment_tabval = false;
            } else if ch == b'+' {
                if have_tabval {
                    return Err(TabError::PlusNotAtStart(stops[i..].to_string()));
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
                        let len = stops[num_start..]
                            .bytes()
                            .take_while(|c| c.is_ascii_digit())
                            .count();
                        return Err(TabError::TooLarge(
                            stops[num_start..num_start + len].to_string(),
                        ));
                    }
                }
            } else {
                return Err(TabError::InvalidChars(stops[i..].to_string()));
            }
            i += 1;
        }
        let _ = ok;
        if have_tabval {
            if extend_tabval {
                self.set_extend(tabval)?;
            } else if increment_tabval {
                self.set_increment(tabval)?;
            } else {
                self.add_stop(tabval);
            }
        }
        Ok(())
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
