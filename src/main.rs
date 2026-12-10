// SPDX-License-Identifier: GPL-3.0-or-later
//! unexpand — thin CLI entry point.

#![forbid(unsafe_code)]

use sigmaos_unexpand::{unexpand, TabError, TabStops};
use std::env;
use std::fs;
use std::io::{self, Read, Write};

const HELP_BODY: &str = "Convert blanks in each FILE to tabs, writing to standard output.\n\nWith no FILE, or when FILE is -, read standard input.\n\nMandatory arguments to long options are mandatory for short options too.\n  -a, --all        convert all blanks, instead of just initial blanks\n      --first-only  convert only leading sequences of blanks (overrides -a)\n  -t, --tabs=N     have tabs N characters apart instead of 8 (enables -a)\n  -t, --tabs=LIST  use comma separated list of tab positions.\n                     The last specified position can be prefixed with '/'\n                     to specify a tab size to use after the last\n                     explicitly specified tab stop.  Also a prefix of '+'\n                     can be used to align remaining tab stops relative to\n                     the last specified tab stop instead of the first column\n      --help        display this help and exit\n      --version     output version information and exit\n\nGNU coreutils online help: <https://www.gnu.org/software/coreutils/>\nFull documentation <https://www.gnu.org/software/coreutils/unexpand>\nor available locally via: info '(coreutils) unexpand invocation'\n";

const VERSION: &str = "unexpand (GNU coreutils) 9.4\nCopyright (C) 2023 Free Software Foundation, Inc.\nLicense GPLv3+: GNU GPL version 3 or later <https://gnu.org/licenses/gpl.html>.\nThis is free software: you are free to change and redistribute it.\nThere is NO WARRANTY, to the extent permitted by law.\n\nWritten by David MacKenzie.\n";

fn io_errmsg(e: &io::Error) -> String {
    let s = e.to_string();
    if let Some(idx) = s.rfind(" (os error ") {
        s[..idx].to_string()
    } else {
        s
    }
}

fn tab_err(prog: &str, e: &TabError) -> ! {
    eprintln!("{}: {}", prog, e);
    std::process::exit(1);
}

fn usage_err(prog: &str) -> ! {
    eprintln!("Try '{} --help' for more information.", prog);
    std::process::exit(1);
}

fn resolve_long(name: &str) -> Option<&'static str> {
    const OPTS: [&str; 5] = ["all", "first-only", "tabs", "help", "version"];
    let mut found = None;
    for o in OPTS {
        if o == name {
            return Some(o);
        }
        if !name.is_empty() && o.starts_with(name) {
            if found.is_some() {
                return None;
            }
            found = Some(o);
        }
    }
    found
}

fn main() {
    let prog = env::args().next().unwrap_or_else(|| "unexpand".into());
    let args: Vec<String> = env::args().skip(1).collect();
    let mut stops = TabStops::new();
    let mut convert_entire_line = false;
    let mut convert_first_only = false;
    let mut files: Vec<String> = Vec::new();
    let mut options_done = false;

    // unexpand digits accumulate into a single tabval across options,
    // and ',' is itself an option char that commits the pending value.
    let mut have_tabval = false;
    let mut tabval: u64 = 0;

    let mut i = 0;
    while i < args.len() {
        let a = args[i].clone();
        if options_done || !a.starts_with('-') || a == "-" {
            files.push(a);
        } else if a == "--" {
            options_done = true;
        } else if let Some(long) = a.strip_prefix("--") {
            if let Some(eq) = long.find('=') {
                let (name, val) = long.split_at(eq);
                match resolve_long(name) {
                    Some("tabs") => {
                        convert_entire_line = true;
                        if let Err(e) = stops.parse(&val[1..]) {
                            tab_err(&prog, &e);
                        }
                    }
                    Some(canon) => {
                        eprintln!("{}: option '--{}' doesn't allow an argument", prog, canon);
                        usage_err(&prog);
                    }
                    None => {
                        eprintln!("{}: unrecognized option '--{}'", prog, long);
                        usage_err(&prog);
                    }
                }
            } else {
                match resolve_long(long) {
                    Some("all") => convert_entire_line = true,
                    Some("first-only") => convert_first_only = true,
                    Some("tabs") => {
                        convert_entire_line = true;
                        i += 1;
                        if i >= args.len() {
                            eprintln!("{}: option '--tabs' requires an argument", prog);
                            usage_err(&prog);
                        }
                        if let Err(e) = stops.parse(&args[i]) {
                            tab_err(&prog, &e);
                        }
                    }
                    Some("help") => {
                        print!("Usage: {} [OPTION]... [FILE]...\n{}", prog, HELP_BODY);
                        return;
                    }
                    Some("version") => {
                        print!("{}", VERSION);
                        return;
                    }
                    Some(_) => unreachable!(),
                    None => {
                        eprintln!("{}: unrecognized option '--{}'", prog, long);
                        usage_err(&prog);
                    }
                }
            }
        } else {
            // short options; getopt string ",0123456789at:"
            let chars: Vec<char> = a[1..].chars().collect();
            let mut j = 0;
            while j < chars.len() {
                let c = chars[j];
                match c {
                    'a' => convert_entire_line = true,
                    't' => {
                        convert_entire_line = true;
                        let rest: String = chars[j + 1..].iter().collect();
                        let v = if !rest.is_empty() {
                            rest
                        } else {
                            i += 1;
                            if i >= args.len() {
                                eprintln!("{}: option requires an argument -- 't'", prog);
                                usage_err(&prog);
                            }
                            args[i].clone()
                        };
                        if let Err(e) = stops.parse(&v) {
                            tab_err(&prog, &e);
                        }
                        j = chars.len();
                        continue;
                    }
                    ',' => {
                        if have_tabval {
                            stops.add_stop(tabval);
                            have_tabval = false;
                        }
                    }
                    '0'..='9' => {
                        if !have_tabval {
                            tabval = 0;
                            have_tabval = true;
                        }
                        let d = (c as u64) - ('0' as u64);
                        match tabval.checked_mul(10).and_then(|v| v.checked_add(d)) {
                            Some(v) => tabval = v,
                            None => {
                                eprintln!("{}: tab stop value is too large", prog);
                                std::process::exit(1);
                            }
                        }
                    }
                    _ => {
                        eprintln!("{}: invalid option -- '{}'", prog, c);
                        usage_err(&prog);
                    }
                }
                j += 1;
            }
        }
        i += 1;
    }

    if convert_first_only {
        convert_entire_line = false;
    }
    if have_tabval {
        stops.add_stop(tabval);
    }
    if let Err(e) = stops.finalize() {
        tab_err(&prog, &e);
    }

    // GNU streams all inputs as one continuous byte stream.
    enum FErr {
        Open(String),
        Read(String),
    }
    let read_one = |f: &str, input: &mut Vec<u8>| -> Result<(), FErr> {
        if f == "-" {
            let mut buf = Vec::new();
            io::stdin()
                .read_to_end(&mut buf)
                .map(|_| ())
                .map_err(|e| FErr::Read(io_errmsg(&e)))?;
            input.extend_from_slice(&buf);
            Ok(())
        } else {
            let mut fh = fs::File::open(f).map_err(|e| FErr::Open(io_errmsg(&e)))?;
            fh.read_to_end(input)
                .map(|_| ())
                .map_err(|e| FErr::Read(io_errmsg(&e)))
        }
    };

    let mut input = Vec::new();
    let mut ok = true;
    let mut out = io::stdout().lock();
    if files.is_empty() {
        if let Err(e) = read_one("-", &mut input) {
            match e {
                FErr::Read(m) => eprintln!("{}: -: read error: {}", prog, m),
                FErr::Open(m) => eprintln!("{}: cannot open '-' for reading: {}", prog, m),
            }
            std::process::exit(1);
        }
    } else {
        for f in &files {
            if let Err(e) = read_one(f, &mut input) {
                match e {
                    FErr::Open(m) => {
                        eprintln!("{}: cannot open '{}' for reading: {}", prog, f, m);
                    }
                    FErr::Read(m) => {
                        eprintln!("{}: {}: {}", prog, f, m);
                    }
                }
                ok = false;
            }
        }
    }
    match unexpand(&input, &stops, convert_entire_line) {
        Ok(o) => {
            let _ = out.write_all(&o);
        }
        Err(e) => {
            eprintln!("{}: {}", prog, e);
            std::process::exit(1);
        }
    }
    std::process::exit(if ok { 0 } else { 1 });
}
