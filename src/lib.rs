// SPDX-License-Identifier: GPL-3.0-or-later
//! unexpand — convert blanks to tabs (GNU unexpand-compatible).
//!
//! Faithful port of GNU coreutils `unexpand.c` + `expand-common.c`:
//! pending-blank buffering, tab-stop lists with `/` extend and `+`
//! increment suffixes, `-a`/`--first-only` modes, backspace tracking.

#![forbid(unsafe_code)]
#![warn(missing_docs)]

use std::sync::OnceLock;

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

// ------------------------------------------------------------------
// quotearg: faithful port of gnulib quotearg (quotef/quoteaf/quote_locale)
// ------------------------------------------------------------------
// Locale detection (gnulib gettext_quote / MB_CUR_MAX)
// ------------------------------------------------------------------

/// Whether the locale codeset is UTF-8 (single-byte locales get ''
/// quotes and per-byte isprint checks, like MB_CUR_MAX == 1).
pub fn is_utf8_locale() -> bool {
    static UTF8: OnceLock<bool> = OnceLock::new();
    *UTF8.get_or_init(|| {
        // gnulib resolves the codeset via setlocale(LC_ALL, "") +
        // nl_langinfo(CODESET); locale names like "en_IN" carry no
        // codeset suffix yet resolve to UTF-8 through the locale
        // archive, so ask `locale charmap` when available and fall
        // back to the environment otherwise.
        if let Ok(out) = std::process::Command::new("locale")
            .arg("charmap")
            .stdin(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .output()
        {
            if out.status.success() {
                let cs = String::from_utf8_lossy(&out.stdout).to_ascii_uppercase();
                let cs = cs.trim();
                if cs.contains("UTF-8") || cs.contains("UTF8") {
                    return true;
                }
                if !cs.is_empty() {
                    return false;
                }
            }
        }
        for var in ["LC_ALL", "LC_CTYPE", "LANG"] {
            if let Ok(v) = std::env::var(var) {
                if v.is_empty() {
                    continue;
                }
                let u = v.to_ascii_uppercase();
                return u.contains("UTF-8") || u.contains("UTF8");
            }
        }
        false
    })
}

fn unibyte_locale() -> bool {
    !is_utf8_locale()
}

// ------------------------------------------------------------------
// quotearg: faithful port of quotearg_buffer_restyled for the styles
// pathchk needs (shell_escape+colon, shell_escape_always, locale).
// ------------------------------------------------------------------

#[derive(Clone, Copy, PartialEq)]
enum QStyle {
    /// Resolved shell_always_quoting_style (all shell styles resolve
    /// to this inside quotearg_buffer_restyled).
    ShellAlways,
    /// c_quoting_style (single-quote restyle).
    CQuote,
    /// locale_quoting_style.
    Locale,
}

struct QState {
    out: Vec<u8>,
    elide: bool,
    style: QStyle,
    escaping: bool,
    pending_shell_escape_end: bool,
    encountered_single_quote: bool,
    all_compat: bool,
    unibyte: bool,
    qtt_colon: bool,
}

impl QState {
    #[inline]
    fn store(&mut self, c: u8) {
        self.out.push(c);
    }

    /// START_ESC — Err means C `goto force_outer_quoting_style`.
    fn start_esc(&mut self) -> Result<(), ()> {
        if self.elide {
            return Err(());
        }
        self.escaping = true;
        if self.style == QStyle::ShellAlways && !self.pending_shell_escape_end {
            self.store(b'\'');
            self.store(b'$');
            self.store(b'\'');
            self.pending_shell_escape_end = true;
        }
        self.store(b'\\');
        Ok(())
    }

    /// END_ESC — runs before every store_c.
    fn end_esc(&mut self) {
        if self.pending_shell_escape_end && !self.escaping {
            self.store(b'\'');
            self.store(b'\'');
            self.pending_shell_escape_end = false;
        }
    }
}

/// UTF-8 quote marks for locale_quoting_style (gettext_quote fallback).
fn locale_quotes() -> (&'static [u8], &'static [u8]) {
    if is_utf8_locale() {
        ("\u{2018}".as_bytes(), "\u{2019}".as_bytes())
    } else {
        (b"'", b"'")
    }
}

/// scan one char / multibyte sequence: (length, printable)
fn scan_mb(arg: &[u8], i: usize, unibyte: bool) -> (usize, bool) {
    if unibyte {
        let c = arg[i];
        return (1, (0x20..=0x7e).contains(&c));
    }
    let rest = &arg[i..];
    match std::str::from_utf8(rest) {
        Ok(s) => {
            let ch = s.chars().next().unwrap();
            (ch.len_utf8(), is_c32print(ch))
        }
        Err(e) => {
            let v = e.valid_up_to();
            if v > 0 {
                let ch = std::str::from_utf8(&rest[..v])
                    .unwrap()
                    .chars()
                    .next()
                    .unwrap();
                (ch.len_utf8(), is_c32print(ch))
            } else {
                (1, false)
            }
        }
    }
}

/// gnulib c32isprint on glibc/Linux resolves to the system iswprint(3)
/// under the (already set) locale.
fn is_c32print(ch: char) -> bool {
    !ch.is_control()
}

/// Result of one quotearg_buffer_restyled pass: output bytes plus the
/// state variables that persist across C's `goto process_input`
/// re-run (pending_shell_escape_end, encountered_single_quote,
/// all_c_and_shell_quote_compat are declared before the label in
/// coreutils 9.4's quotearg.c and therefore carry over).
#[derive(Default)]
pub struct QResult {
    out: Vec<u8>,
    pending_end: bool,
    all_compat: bool,
    encountered_sq: bool,
}

/// One pass of quotearg_buffer_restyled.
/// `pending0` seeds pending_shell_escape_end (nonzero only on the
/// C-faithful re-run after the single-quote scan pass).
/// Err(()) == C `goto force_outer_quoting_style`.
fn quotearg_pass(
    arg: &[u8],
    elide: bool,
    style: QStyle,
    qtt_colon: bool,
    pending0: bool,
) -> Result<QResult, ()> {
    let n = arg.len();
    let (left_quote, right_quote) = if style == QStyle::Locale {
        locale_quotes()
    } else {
        (&b"'"[..], &b"'"[..])
    };
    // quote_string: c/shell styles use "'" (shell) or "\"" (c);
    // locale uses right_quote.
    let quote_string: &[u8] = match style {
        QStyle::CQuote => b"\"",
        QStyle::Locale => right_quote,
        _ => b"'",
    };
    // is_shell: C `quoting_style == shell_always_quoting_style` after
    // style resolution — true for both ShellAlways and CQuote? No:
    // CQuote is the literal c_quoting_style, not shell_always.
    let is_shell = style == QStyle::ShellAlways;

    let mut q = QState {
        out: Vec::new(),
        elide,
        style,
        escaping: false,
        pending_shell_escape_end: pending0,
        encountered_single_quote: false,
        all_compat: true,
        unibyte: unibyte_locale(),
        qtt_colon,
    };

    // ---- style-resolution switch ----
    match style {
        QStyle::CQuote => {
            if !elide {
                q.store(b'"');
            }
        }
        QStyle::Locale => {
            if !elide {
                for &b in left_quote {
                    q.store(b);
                }
            }
        }
        QStyle::ShellAlways => {
            if !elide {
                q.store(b'\'');
            }
        }
    }

    let mut i = 0usize;
    while i < n {
        q.escaping = false;
        let mut is_right_quote = false;
        // backslash_escapes && style != shell_always && quote_string_len
        // && memeq(arg+i, quote_string)
        if style != QStyle::ShellAlways
            && !quote_string.is_empty()
            && arg[i..].starts_with(quote_string)
        {
            if elide {
                return Err(());
            }
            is_right_quote = true;
        }

        let c = arg[i];
        let mut compat = false;
        let mut esc: Option<u8> = None;
        let mut mb: Option<(usize, bool)> = None;
        let mut pre: Option<&'static [u8]> = None;

        match c {
            0 => {
                q.start_esc()?;
                if style != QStyle::ShellAlways && i + 1 < n && arg[i + 1].is_ascii_digit() {
                    q.store(b'0');
                    q.store(b'0');
                }
                // c = '0' → store_c stores '0' after the escape prefix
                q.end_esc();
                q.store(b'0');
                if !compat {
                    q.all_compat = false;
                }
                i += 1;
                continue;
            }
            b'?' => {
                // trigraph split only for c_quoting_style with
                // QA_SPLIT_TRIGRAPHS — never set for our callers.
                if is_shell && elide {
                    return Err(());
                }
            }
            0x07 => esc = Some(b'a'),
            0x08 => esc = Some(b'b'),
            0x0c => esc = Some(b'f'),
            b'\n' => {
                if is_shell && elide {
                    return Err(());
                }
                esc = Some(b'n');
            }
            b'\r' => {
                if is_shell && elide {
                    return Err(());
                }
                esc = Some(b'r');
            }
            b'\t' => {
                if is_shell && elide {
                    return Err(());
                }
                esc = Some(b't');
            }
            0x0b => esc = Some(b'v'),
            b'\\' => {
                if is_shell {
                    if elide {
                        return Err(());
                    }
                    // goto store_c: raw backslash
                } else {
                    esc = Some(b'\\');
                }
            }
            b'{' | b'}' => {
                if n == 1 {
                    // isolated → falls into #/~ group → i==0 →
                    // space/special group
                    compat = true;
                    if is_shell && elide {
                        return Err(());
                    }
                }
            }
            b'#' | b'~' => {
                if i == 0 {
                    compat = true;
                    if is_shell && elide {
                        return Err(());
                    }
                }
            }
            b' ' => {
                compat = true;
                if is_shell && elide {
                    return Err(());
                }
            }
            b'!' | b'"' | b'$' | b'&' | b'(' | b')' | b'*' | b';' | b'<' | b'=' | b'>' | b'['
            | b'^' | b'`' | b'|' => {
                if is_shell && elide {
                    return Err(());
                }
            }
            b'\'' => {
                q.encountered_single_quote = true;
                compat = true;
                if is_shell {
                    if elide {
                        return Err(());
                    }
                    pre = Some(b"'\\'");
                    q.pending_shell_escape_end = false;
                }
            }
            b'%'
            | b'+'
            | b','
            | b'-'
            | b'.'
            | b'/'
            | b'0'..=b'9'
            | b'A'..=b'Z'
            | b']'
            | b'_'
            | b'a'..=b'z'
            | b':' => {
                compat = true;
            }
            _ => {
                mb = Some(scan_mb(arg, i, q.unibyte));
            }
        }

        if let Some((m, printable)) = mb {
            compat = printable;
            if 1 < m || (!printable) {
                // multibyte sequence or unprintable unibyte char
                let ilim = i + m;
                let mut j = i;
                let mut cc = arg[j];
                loop {
                    if !printable {
                        q.start_esc()?;
                        q.store(b'0' + (cc >> 6));
                        q.store(b'0' + ((cc >> 3) & 7));
                        cc = b'0' + (cc & 7);
                    } else if is_right_quote {
                        q.store(b'\\');
                        is_right_quote = false;
                    }
                    if ilim <= j + 1 {
                        break;
                    }
                    q.end_esc();
                    q.store(cc);
                    j += 1;
                    cc = arg[j];
                }
                q.end_esc();
                q.store(cc);
                if !compat {
                    q.all_compat = false;
                }
                i = j + 1;
                continue;
            }
        }

        // quote_these_too escape: consulted when
        // ((backslash_escapes && style != shell_always) || elide)
        // && quote_these_too && bit(c).  backslash_escapes and
        // quote_string_len are always true for our styles; only ':'
        // is ever flagged.
        if !is_right_quote && (!is_shell || elide) && q.qtt_colon && c == b':' {
            q.start_esc()?;
            q.end_esc();
            q.store(b':');
            if !compat {
                q.all_compat = false;
            }
            i += 1;
            continue;
        }

        if let Some(p) = pre {
            for &b in p {
                q.store(b);
            }
        }
        if esc.is_some() {
            q.start_esc()?;
        }
        q.end_esc();
        q.store(esc.unwrap_or(c));
        if !compat {
            q.all_compat = false;
        }
        i += 1;
    }

    if q.out.is_empty() && is_shell && elide {
        return Err(());
    }

    // closing quote_string
    if !elide {
        for &b in quote_string {
            q.store(b);
        }
    }
    Ok(QResult {
        out: q.out,
        pending_end: q.pending_shell_escape_end,
        all_compat: q.all_compat,
        encountered_sq: q.encountered_single_quote,
    })
}

/// Non-elide shell_always pass with the C-faithful single-quote
/// handling: a scan pass detects whether every character is compatible
/// with both C and shell quoting; if so the result is restyled to
/// c_quoting_style, otherwise the pass re-runs with
/// pending_shell_escape_end carried over from the scan.
fn quotearg_shell_full(arg: &[u8], qtt_colon: bool) -> Vec<u8> {
    let r = quotearg_pass(arg, false, QStyle::ShellAlways, qtt_colon, false).unwrap_or_default();
    if !r.encountered_sq {
        return r.out;
    }
    if r.all_compat {
        return quotearg_pass(arg, false, QStyle::CQuote, qtt_colon, false)
            .map(|x| x.out)
            .unwrap_or_default();
    }
    quotearg_pass(arg, false, QStyle::ShellAlways, qtt_colon, r.pending_end)
        .map(|x| x.out)
        .unwrap_or_default()
}

/// quotef(): shell-escape quoting with ':' in quote_these_too.
/// Used for file-name diagnostics (coreutils quotef).
pub fn quotef(name: &[u8]) -> Vec<u8> {
    match quotearg_pass(name, true, QStyle::ShellAlways, true, false) {
        Ok(v) => v.out,
        Err(()) => quotearg_shell_full(name, false),
    }
}

/// quoteaf(): shell_escape_always_quoting_style — always '…' quoted,
/// restyled to "…" when a single quote is the only problem.
pub fn quoteaf(name: &[u8]) -> Vec<u8> {
    quotearg_shell_full(name, false)
}

/// quote(): locale_quoting_style — always quoted, C-style escapes.
pub fn quote_locale(name: &[u8]) -> Vec<u8> {
    quotearg_pass(name, false, QStyle::Locale, false, false)
        .map(|x| x.out)
        .unwrap_or_default()
}
