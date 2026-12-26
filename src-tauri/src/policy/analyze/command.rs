//! One simple command: unwrap wrappers (`sudo`, `env`, `timeout`, `xargs`…), follow code handed to
//! another interpreter (`bash -c`, `eval`, `python -c`, `powershell -enc`), then classify the tool.
//!
//! Parsed and followed: POSIX sh/bash syntax, `bash|sh|zsh|… -c`, `eval`, `alias`, `trap`, `source`,
//! `cmd /c`, `env -S`, `su -c`, `ssh host CMD`, `find -exec`, `xargs`, pipes into interpreters with a
//! statically known payload (echo/printf/here-doc + base64/xxd/rev). Opaque (always Destructive, so
//! always asked): inline programs (`python -c`, `node -e`, non-trivial `awk`), PowerShell beyond a
//! keyword scan, `case`, functions, commands or code built at run time, and data piped into an
//! interpreter. Scans of opaque code only ever add a deny, never lower anything.
use super::args::{has, joined, positionals, skip_operands, skip_options};
use super::expand::{decode_base64, Field};
use super::tools::DELETERS;
use super::{Ctx, Segment, Stdin};
use crate::policy::denylist::HardDeny;
use crate::policy::fold::fold;
use crate::policy::paths::{is_wipe_root, normalize};
use crate::policy::risk::RiskLevel;

const SHELLS: &[&str] = &[
    "sh", "bash", "zsh", "dash", "ksh", "mksh", "ash", "fish", "csh", "tcsh", "yash", "rbash",
];
const INTERPRETERS: &[&str] = &[
    "python",
    "python2",
    "python3",
    "py",
    "pypy",
    "pypy3",
    "perl",
    "ruby",
    "node",
    "nodejs",
    "deno",
    "bun",
    "php",
    "lua",
    "luajit",
    "rscript",
    "osascript",
    "tclsh",
    "wish",
    "groovy",
    "jshell",
];
const AWKS: &[&str] = &["awk", "gawk", "mawk", "nawk"];
const STDIN_PATHS: &[&str] = &["-", "/dev/stdin", "/dev/fd/0", "/proc/self/fd/0"];

/// `/usr/bin/RM.exe` → `rm`.
pub fn command_name(folded: &str) -> String {
    let base = folded.rsplit(['/', '\\']).next().unwrap_or(folded);
    let base = [".exe", ".com", ".cmd", ".bat"]
        .iter()
        .find_map(|ext| base.strip_suffix(ext))
        .unwrap_or(base);
    base.to_string()
}

pub fn is_deleter(text: &str) -> bool {
    DELETERS.contains(&command_name(&fold(text)).as_str())
}

impl Ctx {
    pub(super) fn command(&mut self, argv: &[Field], stdin: &Stdin) {
        if self.a.too_deep {
            return;
        }
        if self.wrappers + self.open.len() >= super::MAX_WRAPPERS {
            self.a.too_deep = true;
            return self.opaque("commands wrapped too deep");
        }
        let first = &argv[0];
        if first.dynamic {
            if first.net {
                self.deny(HardDeny::DownloadExec, "downloaded text run as a command");
            } else {
                self.opaque("command name built at run time");
            }
            return;
        }
        let folded = fold(&first.text);
        if folded.split_whitespace().count() > 1 {
            self.a.homoglyph = true;
            self.opaque("whitespace inside a command name");
            let mut split: Vec<Field> = folded.split_whitespace().map(Field::lit).collect();
            split.extend_from_slice(&argv[1..]);
            return self.command(&split, stdin);
        }
        if !first.text.is_ascii() {
            self.a.homoglyph = true;
            self.opaque("non-ASCII command name");
        }
        let index = self.a.segments.len();
        self.a.segments.push(Segment {
            argv: argv.iter().map(|f| f.text.clone()).collect(),
            ..Segment::default()
        });
        self.open.push(index);
        let before = self.sends();
        self.dispatch(&command_name(&folded), first, &argv[1..], stdin);
        self.a.segments[index].network = self.sends() > before;
        self.open.pop();
    }

    fn dispatch(&mut self, name: &str, first: &Field, args: &[Field], stdin: &Stdin) {
        match name {
            "sudo" | "doas" | "pkexec" | "run0" | "gsudo" => {
                self.a.elevated = true;
                self.raise(RiskLevel::IrreversibleChange);
                let opts = [
                    "-u", "-g", "-C", "-h", "-p", "-r", "-t", "-U", "-D", "--user", "--group",
                    "--host", "--prompt", "--chdir",
                ];
                self.wrapped(skip_options(args, &opts), stdin);
            }
            "env" => self.env_command(args, stdin),
            "nohup" | "setsid" | "unbuffer" | "builtin" | "caffeinate" | "busybox" => {
                self.wrapped(skip_options(args, &[]), stdin)
            }
            "exec" => self.wrapped(skip_options(args, &["-a"]), stdin),
            "nice" => self.wrapped(skip_options(args, &["-n", "--adjustment"]), stdin),
            "ionice" => self.wrapped(skip_options(args, &["-c", "-n", "-p", "-P", "-u"]), stdin),
            "stdbuf" => self.wrapped(skip_options(args, &["-i", "-o", "-e"]), stdin),
            "watch" => self.wrapped(skip_options(args, &["-n", "--interval"]), stdin),
            "time" => self.wrapped(
                skip_options(args, &["-f", "-o", "--format", "--output"]),
                stdin,
            ),
            "strace" | "ltrace" => self.wrapped(
                skip_options(args, &["-o", "-p", "-e", "-s", "-u", "-E"]),
                stdin,
            ),
            "timeout" | "gtimeout" => self.wrapped(
                skip_operands(args, &["-s", "--signal", "-k", "--kill-after"], 1),
                stdin,
            ),
            "chrt" | "taskset" | "flock" => self.wrapped(skip_operands(args, &[], 1), stdin),
            "chroot" => {
                self.raise(RiskLevel::IrreversibleChange);
                self.wrapped(skip_operands(args, &[], 1), stdin);
            }
            "command" if !has(args, &["-v", "-V"]) => self.wrapped(skip_options(args, &[]), stdin),
            "xargs" => self.xargs(args, stdin),
            "su" | "runuser" => {
                self.a.elevated = true;
                self.raise(RiskLevel::IrreversibleChange);
                if let Some(code) = super::args::value_of(args, &["-c", "--command"]) {
                    self.code_arg(&code);
                }
            }
            "eval" => self.eval(args),
            "alias" => self.alias(args),
            "trap" => {
                if let Some(code) = args.first() {
                    self.code_arg(code);
                }
            }
            "source" | "." => self.script_file(args.first(), stdin),
            "cmd" => self.cmd(args),
            "powershell" | "pwsh" => self.powershell(args, stdin),
            "find" => self.find(args),
            "git" => self.git(args),
            "ssh" => self.ssh(args),
            "cd" | "chdir" | "pushd" | "set-location" | "sl" | "push-location" => {
                self.change_dir(positionals(args).first().copied())
            }
            "popd" | "pop-location" => self.cwd = None,
            n if SHELLS.contains(&n) => self.shell(args, stdin),
            n if AWKS.contains(&n) => self.awk(args),
            n if INTERPRETERS.contains(&n) => self.interpreter(n, args, stdin),
            _ => self.classify(name, first, args),
        }
    }

    fn wrapped(&mut self, rest: &[Field], stdin: &Stdin) {
        if !rest.is_empty() {
            self.mark(|s| s.wrapper = true);
            self.command(rest, stdin);
        }
    }

    fn env_command(&mut self, args: &[Field], stdin: &Stdin) {
        let mut i = 0;
        while let Some(a) = args.get(i) {
            let t = a.text.as_str();
            if t == "-S" || t == "--split-string" {
                return self.nested_text(&joined(&args[i + 1..]));
            }
            if let Some(code) = t.strip_prefix("-S") {
                return self.nested_text(&format!("{code} {}", joined(&args[i + 1..])));
            }
            match t {
                "-u" | "--unset" | "-C" | "--chdir" => i += 2,
                _ if t.starts_with('-') || t.contains('=') => i += 1,
                _ => break,
            }
        }
        self.wrapped(&args[i.min(args.len())..], stdin);
    }

    /// Text that is about to be executed as code.
    fn code_arg(&mut self, code: &Field) {
        if code.dynamic {
            if code.net {
                self.deny(HardDeny::DownloadExec, "downloaded text run as code");
            } else {
                self.opaque("code built at run time");
            }
            return;
        }
        self.nested_text(&code.text);
    }

    fn eval(&mut self, args: &[Field]) {
        let code = Field {
            text: joined(args),
            dynamic: args.iter().any(|a| a.dynamic),
            net: args.iter().any(|a| a.net),
            ..Field::default()
        };
        self.code_arg(&code);
    }

    fn alias(&mut self, args: &[Field]) {
        self.raise(RiskLevel::ReversibleChange);
        for a in args {
            if let Some((_, body)) = a.text.split_once('=') {
                let body = Field {
                    text: body.to_string(),
                    ..a.clone()
                };
                self.code_arg(&body);
            }
        }
    }

    /// `bash FILE`, `source FILE`, `./FILE`: unknown local code, unless it is stdin or a fresh download.
    fn script_file(&mut self, file: Option<&Field>, stdin: &Stdin) {
        let Some(f) = file else {
            return self.stdin_code(stdin);
        };
        if f.net || self.downloaded.contains(&normalize(&f.text)) {
            return self.deny(HardDeny::DownloadExec, &f.text);
        }
        if STDIN_PATHS.contains(&f.text.as_str()) {
            return self.stdin_code(stdin);
        }
        if f.text.starts_with("/dev/fd/") {
            return self.opaque("code from a process substitution");
        }
        if f.dynamic {
            return self.opaque("script path built at run time");
        }
        self.read(f);
        self.raise(RiskLevel::IrreversibleChange);
    }

    fn stdin_code(&mut self, stdin: &Stdin) {
        if stdin.network {
            self.deny(HardDeny::DownloadExec, "download piped into an interpreter");
        } else if let Some(text) = stdin.text.clone() {
            self.nested_text(&text);
        } else if stdin.piped {
            self.opaque("data piped into an interpreter");
        } else {
            self.raise(RiskLevel::IrreversibleChange);
        }
    }

    fn shell(&mut self, args: &[Field], stdin: &Stdin) {
        let mut i = 0;
        while let Some(a) = args.get(i) {
            let t = a.text.as_str();
            if t == "--" {
                i += 1;
                break;
            }
            if super::args::cluster_has(t, 'c') || t == "--command" {
                return match args.get(i + 1) {
                    Some(code) => self.code_arg(code),
                    None => self.opaque("shell -c without code"),
                };
            }
            if !(t.starts_with('-') || t.starts_with('+')) {
                break;
            }
            i += if matches!(t, "-o" | "+o" | "--rcfile" | "--init-file") {
                2
            } else {
                1
            };
        }
        self.script_file(args.get(i), stdin);
    }

    fn interpreter(&mut self, name: &str, args: &[Field], stdin: &Stdin) {
        let code_flags: &[&str] = match name {
            "perl" => &["-e", "-E"],
            "node" | "nodejs" | "bun" => &["-e", "--eval", "-p", "--print"],
            "deno" => &["eval"],
            "php" => &["-r"],
            n if n.starts_with("py") => &["-c"],
            _ => &["-e"],
        };
        if args.len() == 1 && has(args, &["--version", "-v", "-V", "--help", "-h"]) {
            return;
        }
        let mut i = 0;
        while let Some(a) = args.get(i) {
            let t = a.text.as_str();
            if code_flags.contains(&t) {
                return self.inline_code(args.get(i + 1));
            }
            if let Some(code) = code_flags
                .iter()
                .find_map(|f| t.strip_prefix(f).filter(|c| f.len() == 2 && !c.is_empty()))
            {
                return self.inline_code(Some(&Field {
                    text: code.to_string(),
                    ..a.clone()
                }));
            }
            if t == "-m" {
                return self.raise(RiskLevel::IrreversibleChange);
            }
            if t == "-" || !t.starts_with('-') {
                break;
            }
            i += 1;
        }
        self.script_file(args.get(i), stdin);
    }

    fn inline_code(&mut self, code: Option<&Field>) {
        let Some(code) = code else {
            return self.opaque("interpreter flag without code");
        };
        if code.dynamic {
            return self.code_arg(code);
        }
        self.opaque("inline program code");
        self.scan_literals(&code.text);
    }

    /// Escalate-only scan of opaque code: a quoted string that is itself a deny-listed command, or a
    /// recursive-delete call on a whole-system path, denies. Nothing found here lowers the risk.
    fn scan_literals(&mut self, code: &str) {
        let literals = string_literals(code);
        for lit in &literals {
            let mut sub = Ctx::new(self.depth + 1, self.shell);
            sub.wrappers = self.wrappers + self.open.len();
            (sub.text_read, sub.paths) = (self.text_read, self.paths);
            sub.text(lit);
            (self.text_read, self.paths) = (sub.text_read, sub.paths);
            self.a.too_deep |= sub.a.too_deep;
            if let Some((category, evidence)) = sub.a.hard_deny {
                return self.deny(category, &evidence);
            }
        }
        let lower = code.to_lowercase();
        let deletes = [
            "rmtree",
            "rmsync",
            "rm_rf",
            "remove_dir_all",
            "rimraf",
            "deltree",
            "rmdirsync",
            "rm -rf",
        ]
        .iter()
        .any(|k| lower.contains(k));
        if deletes && literals.iter().any(|l| is_wipe_root(l)) {
            self.deny(HardDeny::FsWipe, code);
        }
    }

    fn awk(&mut self, args: &[Field]) {
        if has(args, &["-f"]) {
            return self.raise(RiskLevel::IrreversibleChange);
        }
        let operands = skip_options(args, &["-F", "-v"]);
        let Some((program, files)) = operands.split_first() else {
            return;
        };
        let p = program.text.replace(' ', "");
        if program.dynamic
            || ["system", "getline", "|\"", ">\"", "|$", ">$"]
                .iter()
                .any(|k| p.contains(k))
        {
            self.opaque("awk program that runs commands or writes files");
            return self.scan_literals(&program.text);
        }
        for f in files {
            self.read(f);
        }
    }

    fn cmd(&mut self, args: &[Field]) {
        let Some(p) = args.iter().position(|a| {
            ["/c", "/k", "/r"]
                .iter()
                .any(|f| a.text.eq_ignore_ascii_case(f))
        }) else {
            return self.raise(RiskLevel::IrreversibleChange);
        };
        let rest = &args[p + 1..];
        let code = Field {
            // cmd has no backslash escapes and uses `^` as its escape character.
            text: joined(rest).replace('^', "").replace('\\', "/"),
            dynamic: rest.iter().any(|a| a.dynamic),
            net: rest.iter().any(|a| a.net),
            ..Field::default()
        };
        self.code_arg(&code);
    }

    fn powershell(&mut self, args: &[Field], stdin: &Stdin) {
        const VALUE_OPTS: &[&str] = &[
            "-executionpolicy",
            "-ep",
            "-ex",
            "-exec",
            "-windowstyle",
            "-w",
            "-win",
            "-inputformat",
            "-inp",
            "-if",
            "-outputformat",
            "-o",
            "-of",
            "-configurationname",
            "-config",
            "-workingdirectory",
            "-wd",
            "-wo",
            "-version",
            "-v",
            "-psconsolefile",
            "-settingsfile",
            "-custompipename",
        ];
        let abbrev = |t: &str, full: &str| t.len() >= 2 && full.starts_with(t);
        let mut i = 0;
        while let Some(a) = args.get(i) {
            let t = a.text.to_ascii_lowercase();
            if VALUE_OPTS.contains(&t.as_str()) {
                i += 2;
            } else if abbrev(&t, "-command") {
                return self.powershell_command(&args[i + 1..], stdin);
            } else if abbrev(&t, "-encodedcommand") || t == "-ec" {
                return self.powershell_encoded(args.get(i + 1));
            } else if abbrev(&t, "-file") {
                return self.script_file(args.get(i + 1), stdin);
            } else if t.starts_with('-') && t != "-" {
                i += 1;
            } else {
                return self.powershell_command(&args[i..], stdin);
            }
        }
        self.stdin_code(stdin);
    }

    fn powershell_command(&mut self, rest: &[Field], stdin: &Stdin) {
        if rest.is_empty() || (rest.len() == 1 && rest[0].text == "-") {
            return self.stdin_code(stdin);
        }
        if rest.iter().any(|a| a.dynamic) {
            let net = rest.iter().any(|a| a.net);
            return self.code_arg(&Field {
                dynamic: true,
                net,
                ..Field::default()
            });
        }
        self.powershell_text(&joined(rest));
    }

    fn powershell_encoded(&mut self, payload: Option<&Field>) {
        let Some(p) = payload.filter(|p| !p.dynamic) else {
            return self.opaque("encoded PowerShell built at run time");
        };
        let Some(bytes) = decode_base64(&p.text) else {
            return self.opaque("undecodable encoded PowerShell");
        };
        let units: Vec<u16> = bytes
            .chunks(2)
            .map(|c| u16::from_le_bytes([c[0], *c.get(1).unwrap_or(&0)]))
            .collect();
        self.powershell_text(&String::from_utf16_lossy(&units));
    }

    fn find(&mut self, args: &[Field]) {
        self.mark(|s| s.file_tool = true);
        let split = args
            .iter()
            .position(|a| a.text.starts_with('-') || a.text == "(" || a.text == "!")
            .unwrap_or(args.len());
        let roots = &args[..split];
        let wipe = roots.iter().any(|r| self.is_wipe_target(r));
        for r in roots {
            self.read(r);
        }
        let mut i = split;
        while let Some(a) = args.get(i) {
            match a.text.as_str() {
                "-delete" => {
                    self.raise(RiskLevel::Destructive);
                    for r in roots {
                        if wipe {
                            self.deny(HardDeny::FsWipe, &r.text);
                        }
                        self.write(r);
                    }
                }
                "-exec" | "-execdir" | "-ok" | "-okdir" => {
                    let end = args[i + 1..]
                        .iter()
                        .position(|a| a.text == ";" || a.text == "+")
                        .map_or(args.len(), |p| i + 1 + p);
                    let sub: Vec<Field> = args[i + 1..end].iter().map(found_placeholder).collect();
                    if let Some(name) = sub.first() {
                        if wipe && is_deleter(&name.text) {
                            self.deny(HardDeny::FsWipe, "find over the whole system with a delete");
                        }
                        self.command(&sub, &Stdin::default());
                    }
                    i = end;
                }
                "-fprint" | "-fprint0" | "-fprintf" | "-fls" => {
                    if let Some(f) = args.get(i + 1) {
                        self.raise(RiskLevel::ReversibleChange);
                        self.write(f);
                    }
                }
                _ => {}
            }
            i += 1;
        }
    }

    fn xargs(&mut self, args: &[Field], stdin: &Stdin) {
        self.mark(|s| s.wrapper = true);
        const VALUE: &[&str] = &[
            "-a",
            "-d",
            "-E",
            "-L",
            "-l",
            "-n",
            "-P",
            "-s",
            "--arg-file",
            "--delimiter",
            "--eof",
            "--max-lines",
            "--max-args",
            "--max-procs",
            "--max-chars",
        ];
        let mut i = 0;
        let mut replace: Option<String> = None;
        while let Some(a) = args.get(i) {
            let t = a.text.as_str();
            if t == "-I" || t == "--replace" {
                replace = args.get(i + 1).map(|f| f.text.clone());
                i += 2;
            } else if let Some(r) = t.strip_prefix("-I").filter(|r| !r.is_empty()) {
                replace = Some(r.to_string());
                i += 1;
            } else if VALUE.contains(&t) {
                i += 2;
            } else if t.starts_with('-') {
                i += 1;
            } else {
                break;
            }
        }
        let rest = &args[i.min(args.len())..];
        let mut sub: Vec<Field> = if rest.is_empty() {
            vec![Field::lit("echo")]
        } else {
            rest.to_vec()
        };
        let data = Field {
            dynamic: true,
            many: true,
            net: stdin.network,
            ..Field::default()
        };
        match replace {
            Some(r) => sub
                .iter_mut()
                .filter(|f| f.text.contains(&r))
                .for_each(|f| {
                    f.text = f.text.replace(&r, "");
                    f.dynamic = true;
                    f.many = true;
                    f.net |= stdin.network;
                }),
            None => sub.push(data),
        }
        if stdin.wipe_root && is_deleter(&sub[0].text) {
            self.deny(
                HardDeny::FsWipe,
                "xargs fed whole-system paths into a delete",
            );
        }
        self.command(&sub, &Stdin::default());
    }

    fn ssh(&mut self, args: &[Field]) {
        const VALUE: &[&str] = &[
            "-b", "-c", "-D", "-E", "-e", "-F", "-I", "-i", "-J", "-L", "-l", "-m", "-O", "-o",
            "-p", "-Q", "-R", "-S", "-W", "-w",
        ];
        self.net_count += 1;
        self.raise(RiskLevel::IrreversibleChange);
        let rest = skip_operands(args, VALUE, 1);
        if !rest.is_empty() {
            let code = Field {
                text: joined(rest),
                dynamic: rest.iter().any(|a| a.dynamic),
                ..Field::default()
            };
            self.code_arg(&code);
        }
    }
}

/// `{}` in `find -exec`: every file found, unknown at analysis time.
fn found_placeholder(f: &Field) -> Field {
    if !f.text.contains("{}") {
        return f.clone();
    }
    Field {
        text: f.text.replace("{}", ""),
        dynamic: true,
        many: true,
        ..f.clone()
    }
}

/// Contents of '…', "…" and `…` literals inside program code.
fn string_literals(code: &str) -> Vec<String> {
    let chars: Vec<char> = code.chars().collect();
    let mut out = Vec::new();
    let mut i = 0;
    while i < chars.len() {
        let q = chars[i];
        if !matches!(q, '\'' | '"' | '`') {
            i += 1;
            continue;
        }
        let mut lit = String::new();
        i += 1;
        while i < chars.len() && chars[i] != q {
            if chars[i] == '\\' && i + 1 < chars.len() {
                i += 1;
            }
            lit.push(chars[i]);
            i += 1;
        }
        i += 1;
        if !lit.trim().is_empty() {
            out.push(lit);
        }
    }
    out
}
