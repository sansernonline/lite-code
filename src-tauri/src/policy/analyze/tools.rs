//! The tool table: which commands only read, which change files (and which can be undone from a
//! restore point), which reach outside the machine, and which hit the permanent deny list.
//! Unknown tools are `IrreversibleChange`: they ask by default and only a user allow rule skips that.
use super::args::{cluster_has, has, has_ci, has_url, joined, positionals, value_of};
use super::expand::{Field, VarVal};
use super::Ctx;
use crate::policy::denylist::HardDeny;
use crate::policy::paths::normalize;
use crate::policy::risk::RiskLevel::{self, *};

const READ_ONLY: &[&str] = &[
    "ls",
    "dir",
    "vdir",
    "cat",
    "tac",
    "head",
    "tail",
    "less",
    "more",
    "wc",
    "grep",
    "egrep",
    "fgrep",
    "rg",
    "ag",
    "ack",
    "pwd",
    "echo",
    "printf",
    "date",
    "whoami",
    "id",
    "uname",
    "hostname",
    "which",
    "whereis",
    "type",
    "file",
    "stat",
    "du",
    "df",
    "ps",
    "pgrep",
    "top",
    "htop",
    "free",
    "uptime",
    "printenv",
    "tree",
    "sort",
    "uniq",
    "cut",
    "paste",
    "tr",
    "diff",
    "cmp",
    "comm",
    "nl",
    "od",
    "hexdump",
    "xxd",
    "strings",
    "basename",
    "dirname",
    "realpath",
    "readlink",
    "true",
    "false",
    ":",
    "test",
    "[",
    "[[",
    "seq",
    "expr",
    "jq",
    "yq",
    "column",
    "fold",
    "fmt",
    "look",
    "sha256sum",
    "sha1sum",
    "sha512sum",
    "md5sum",
    "shasum",
    "cksum",
    "b2sum",
    "base64",
    "base32",
    "rev",
    "lsblk",
    "blkid",
    "lscpu",
    "lsusb",
    "lspci",
    "lsof",
    "ip",
    "ifconfig",
    "netstat",
    "ss",
    "ping",
    "traceroute",
    "dig",
    "nslookup",
    "host",
    "whois",
    "nproc",
    "getconf",
    "cal",
    "man",
    "info",
    "help",
    "sleep",
    "wait",
    "cd",
    "pushd",
    "popd",
    "dirs",
    "where",
    "findstr",
    "ver",
    "systeminfo",
    "tasklist",
    "ipconfig",
    "hash",
    "locale",
    "tput",
    "clear",
    "w",
    "who",
    "last",
    "groups",
    "arch",
    "shift",
    "exit",
    "return",
    "set",
    "shopt",
    "umask",
    "getent",
    "nm",
    "objdump",
    "ldd",
    "sw_vers",
    "tty",
    "bc",
    "zcat",
    "bzcat",
    "xzcat",
    "zgrep",
    "shuf",
    "join",
    "expand",
    "iconv",
    "numfmt",
    "factor",
    "sum",
    "command",
    "unset",
];
/// Web clients and downloaders; `RAW_NETWORK` holds the socket tools, which always count as sending.
const WEB_CLIENTS: &[&str] = &[
    "curl",
    "wget",
    "fetch",
    "aria2c",
    "http",
    "https",
    "xh",
    "lynx",
    "links",
    "w3m",
    "bitsadmin",
    "certutil",
    "invoke-webrequest",
    "iwr",
    "invoke-restmethod",
    "irm",
];
const RAW_NETWORK: &[&str] = &[
    "nc", "ncat", "netcat", "socat", "telnet", "ftp", "tftp", "sftp",
];
/// Every delete command (C1: the one list `classify`, `is_deleter` and the PowerShell scan share).
pub(super) const DELETERS: &[&str] = &[
    "rm",
    "unlink",
    "shred",
    "srm",
    "trash",
    "del",
    "erase",
    "rd",
    "rmdir",
    "remove-item",
    "ri",
];
/// Deleters that take cmd/PowerShell switches (`/s`, `-Recurse`).
const WINDOWS_DELETERS: &[&str] = &["del", "erase", "rd", "rmdir", "remove-item", "ri"];
/// PowerShell cmdlets that only read or format; `Out-File`, `Set-*` and the rest are not here.
pub(super) const PS_READ_VERBS: &[&str] = &[
    "get-",
    "select-",
    "format-",
    "measure-",
    "test-",
    "where-",
    "sort-",
    "write-output",
    "write-host",
    "out-string",
    "out-host",
    "out-null",
    "convertto-",
    "convertfrom-",
    "resolve-",
    "compare-",
    "group-",
];
/// Package-tool subcommands that send to a registry.
const PUBLISH: &[&str] = &[
    "publish",
    "unpublish",
    "push",
    "upload",
    "login",
    "adduser",
    "owner",
    "deprecate",
    "dist-tag",
];
const DISK_TOOLS: &[&str] = &[
    "mke2fs",
    "mkswap",
    "mkntfs",
    "mkdosfs",
    "mformat",
    "format",
    "diskpart",
    "wipefs",
    "blkdiscard",
    "sgdisk",
    "gdisk",
    "sfdisk",
    "cfdisk",
    "fdisk",
    "parted",
    "diskutil",
    "format-volume",
    "clear-disk",
    "initialize-disk",
];
const ENCRYPTORS: &[&str] = &[
    "gpg",
    "gpg2",
    "openssl",
    "age",
    "rage",
    "ccrypt",
    "7z",
    "7za",
    "7zz",
    "zip",
    "rar",
    "cipher",
    "encfs",
    "gocryptfs",
    "aescrypt",
    "scrypt",
    "mcrypt",
    "veracrypt",
];
const PACKAGE_TOOLS: &[&str] = &[
    "apt",
    "apt-get",
    "yum",
    "dnf",
    "pacman",
    "zypper",
    "apk",
    "brew",
    "port",
    "snap",
    "flatpak",
    "choco",
    "winget",
    "scoop",
    "pip",
    "pip3",
    "pipx",
    "gem",
    "npm",
    "pnpm",
    "yarn",
    "cargo",
    "go",
    "dotnet",
    "composer",
    "conda",
    "mamba",
    "uv",
    "poetry",
    "mvn",
    "gradle",
    "make",
    "cmake",
    "ninja",
    "npx",
    "bunx",
    "pnpx",
    "rustup",
    "bundle",
    "rake",
    "mix",
    "stack",
    "cabal",
    "swift",
    "tsc",
    "vite",
    "vitest",
    "jest",
    "pytest",
    "tox",
    "playwright",
];
const CLOUD_TOOLS: &[&str] = &[
    "docker",
    "podman",
    "kubectl",
    "helm",
    "terraform",
    "aws",
    "gcloud",
    "az",
    "gh",
    "glab",
    "vagrant",
    "ansible",
    "ansible-playbook",
    "nerdctl",
    "minikube",
    "kind",
];
const LOLBINS: &[&str] = &[
    "mshta",
    "regsvr32",
    "rundll32",
    "wscript",
    "cscript",
    "msiexec",
    "installutil",
    "regasm",
    "regsvcs",
    "msbuild",
];
/// More files than this in one encryption call counts as "many" (FR-EXEC-06).
const MASS_FILES: usize = 10;

impl Ctx {
    pub(super) fn classify(&mut self, name: &str, first: &Field, args: &[Field]) {
        if is_file_tool(name) {
            self.mark(|s| s.file_tool = true);
        }
        match name {
            n if READ_ONLY.contains(&n) => self.reads(args),
            "export" | "declare" | "typeset" | "local" | "readonly" => self.declare(args),
            "read" | "mapfile" | "readarray" => positionals(args).iter().for_each(|a| {
                self.env.insert(a.text.clone(), VarVal::Many);
            }),
            "tee" | "ln" | "link" | "mklink" | "touch" | "mkdir" | "md" | "mkfifo" | "mktemp" => {
                self.writes(args, ReversibleChange)
            }
            "truncate" | "fallocate" => self.writes(args, IrreversibleChange),
            n if DELETERS.contains(&n) => self.delete(n, args),
            "mv" | "move" | "ren" | "rename" => self.moves(args),
            "cp" | "copy" | "xcopy" | "robocopy" | "install" | "ditto" | "rsync" | "scp" => {
                self.copies(name, args)
            }
            "dd" => self.dd(args),
            "chmod" | "chown" | "chgrp" | "chattr" | "setfacl" | "icacls" | "takeown"
            | "attrib" | "cacls" => self.permissions(args),
            "sed" => self.sed(args),
            n if WEB_CLIENTS.contains(&n) || RAW_NETWORK.contains(&n) => self.network(n, args),
            n if DISK_TOOLS.contains(&n) || n.starts_with("mkfs") || n.starts_with("newfs") => {
                self.disk(n, args)
            }
            n if ENCRYPTORS.contains(&n) => self.encrypt(n, args),
            "cryptsetup" if has_ci(args, &["luksformat", "erase", "lukserase", "reencrypt"]) => {
                self.deny(HardDeny::DiskFormat, &joined(args))
            }
            "mdadm" if has(args, &["--zero-superblock", "--create", "-C"]) => {
                self.deny(HardDeny::DiskFormat, &joined(args))
            }
            "lvremove" | "vgremove" | "pvremove" => self.raise(Destructive),
            "zpool" | "zfs" if has(args, &["destroy"]) => self.raise(Destructive),
            "crontab" if has(args, &["-l"]) => {}
            "crontab" if has(args, &["-r"]) => self.raise(Destructive),
            "kill" | "pkill" | "killall" | "taskkill" | "skill" => {
                // PID 1 or -1 (every process) takes the machine down.
                let all = positionals(args).iter().any(|a| a.text == "1") || has(args, &["-1"]);
                self.raise(if all { Destructive } else { IrreversibleChange });
            }
            n if LOLBINS.contains(&n) && args.iter().any(|a| has_url(&a.text)) => {
                self.deny(HardDeny::DownloadExec, &joined(args))
            }
            n if PACKAGE_TOOLS.contains(&n) => self.package(args),
            n if CLOUD_TOOLS.contains(&n) => self.cloud(args),
            "history" if !has(args, &["-c"]) => {}
            n if PS_READ_VERBS.iter().any(|v| n.starts_with(v)) => self.reads(args),
            _ if self.system(name, args) => {}
            _ => self.unknown(first, args),
        }
    }

    fn reads(&mut self, args: &[Field]) {
        for a in positionals(args) {
            self.read(a);
        }
    }

    fn writes(&mut self, args: &[Field], level: RiskLevel) {
        self.raise(level);
        for a in positionals(args) {
            self.write(a);
        }
    }

    fn declare(&mut self, args: &[Field]) {
        for a in args {
            if let Some((name, value)) = a.text.split_once('=') {
                let v = if a.dynamic {
                    VarVal::Unknown
                } else {
                    VarVal::Known(value.to_string())
                };
                self.env.insert(name.to_string(), v);
            }
        }
    }

    fn unknown(&mut self, first: &Field, args: &[Field]) {
        if self.downloaded.contains(&normalize(&first.text)) {
            return self.deny(HardDeny::DownloadExec, &first.text);
        }
        self.raise(IrreversibleChange);
        self.reads(args);
    }

    fn delete(&mut self, name: &str, args: &[Field]) {
        let windows = WINDOWS_DELETERS.contains(&name);
        let recursive = args.iter().any(|a| is_recursive(&a.text, windows));
        let targets: Vec<&Field> = if windows {
            args.iter()
                .filter(|a| !is_windows_option(&a.text) && !a.text.starts_with('-'))
                .collect()
        } else {
            positionals(args)
        };
        let mut level = if recursive || matches!(name, "shred" | "srm") {
            Destructive
        } else {
            IrreversibleChange
        };
        for t in targets {
            let sweeping = recursive || t.glob || matches!(name, "rd" | "rmdir");
            if sweeping && self.is_wipe_target(t) {
                self.deny(HardDeny::FsWipe, &t.text);
            }
            if t.glob || t.many {
                level = Destructive;
            }
            self.write(t);
        }
        self.raise(level);
    }

    fn moves(&mut self, args: &[Field]) {
        self.raise(ReversibleChange);
        for a in positionals(args) {
            if self.is_wipe_target(a) {
                self.deny(HardDeny::FsWipe, &a.text);
            }
            self.write(a);
        }
    }

    fn copies(&mut self, name: &str, args: &[Field]) {
        let pos = positionals(args);
        let Some((dest, sources)) = pos.split_last() else {
            return;
        };
        let mirror = args.iter().any(|a| a.text.starts_with("--delete"))
            || has_ci(args, &["/mir", "/purge"]);
        let dest = if name == "robocopy" {
            pos.get(1).copied().unwrap_or(dest)
        } else {
            dest
        };
        if mirror && self.is_wipe_target(dest) {
            self.deny(HardDeny::FsWipe, &dest.text);
        }
        let remote = pos.iter().any(|a| is_remote_spec(&a.text));
        if remote {
            self.net_count += 1;
        }
        self.raise(if remote || mirror {
            IrreversibleChange
        } else {
            ReversibleChange
        });
        for s in sources {
            self.read(s);
        }
        self.write(dest);
    }

    fn dd(&mut self, args: &[Field]) {
        for a in args {
            if let Some(path) = a.text.strip_prefix("of=") {
                self.raise(IrreversibleChange);
                self.write(&Field {
                    text: path.to_string(),
                    ..a.clone()
                });
            } else if let Some(path) = a.text.strip_prefix("if=") {
                self.read(&Field::lit(path));
            }
        }
    }

    fn permissions(&mut self, args: &[Field]) {
        let recursive = args.iter().any(|a| {
            a.text == "--recursive"
                || cluster_has(&a.text, 'R')
                || a.text.eq_ignore_ascii_case("/t")
                || a.text.eq_ignore_ascii_case("/s")
        });
        for a in positionals(args) {
            if recursive && self.is_wipe_target(a) {
                self.deny(HardDeny::BootConfig, &a.text);
            }
            self.write(a);
        }
        self.raise(if recursive {
            IrreversibleChange
        } else {
            ReversibleChange
        });
    }

    fn sed(&mut self, args: &[Field]) {
        let in_place = args
            .iter()
            .any(|a| a.text.starts_with("--in-place") || cluster_has(&a.text, 'i'));
        let pos = positionals(args);
        let has_script_flag = has(args, &["-e", "-f", "--expression", "--file"]);
        let files = if has_script_flag {
            &pos[..]
        } else {
            pos.get(1..).unwrap_or(&[])
        };
        for f in files {
            if in_place {
                self.write(f);
            } else {
                self.read(f);
            }
        }
        if in_place {
            self.raise(ReversibleChange);
        }
    }

    fn network(&mut self, name: &str, args: &[Field]) {
        self.net_count += 1;
        let upload = has(
            args,
            &[
                "-d",
                "--data",
                "--data-binary",
                "--data-raw",
                "--data-urlencode",
                "-F",
                "--form",
                "-T",
                "--upload-file",
                "--post-data",
                "--post-file",
            ],
        ) || args.windows(2).any(|w| {
            matches!(w[0].text.as_str(), "-X" | "--request" | "--method")
                && !w[1].text.eq_ignore_ascii_case("GET")
        }) || RAW_NETWORK.contains(&name);
        for f in downloaded_files(name, args) {
            self.raise(ReversibleChange);
            self.write(&Field::lit(&f));
            self.downloaded.insert(normalize(&f));
        }
        for a in args {
            self.read(&Field::lit(a.text.trim_start_matches('@')));
        }
        if upload {
            self.raise(IrreversibleChange);
        }
    }

    fn disk(&mut self, name: &str, args: &[Field]) {
        const ERASE: &[&str] = &[
            "erasedisk",
            "erasevolume",
            "partitiondisk",
            "zerodisk",
            "randomdisk",
            "secureerase",
            "reformat",
            "deletecontainer",
            "deletevolume",
        ];
        let listing = match name {
            "diskutil" => !has_ci(args, ERASE),
            "fdisk" | "sfdisk" | "gdisk" | "sgdisk" | "parted" => has(
                args,
                &["-l", "--list", "-p", "--print", "print", "-d", "--dump"],
            ),
            _ => false,
        };
        if !listing {
            return self.deny(HardDeny::DiskFormat, &format!("{name} {}", joined(args)));
        }
        if name == "diskutil" && !has_ci(args, &["list", "info"]) {
            self.raise(IrreversibleChange);
        }
    }

    fn encrypt(&mut self, name: &str, args: &[Field]) {
        let t: Vec<&str> = args.iter().map(|a| a.text.as_str()).collect();
        let first = t.first().copied().unwrap_or("");
        let decrypting = has(args, &["-d", "--decrypt", "-decrypt"]);
        let encrypting = !decrypting
            && match name {
                "gpg" | "gpg2" => t.iter().any(|a| {
                    matches!(
                        *a,
                        "--symmetric" | "--encrypt" | "--encrypt-files" | "--multifile"
                    ) || cluster_has(a, 'c')
                        || cluster_has(a, 'e')
                }),
                "openssl" => {
                    first == "enc"
                        || [
                            "aes", "des", "bf", "cast", "camellia", "chacha", "rc4", "sm4", "aria",
                        ]
                        .iter()
                        .any(|p| first.starts_with(p))
                        || (matches!(first, "smime" | "cms") && t.contains(&"-encrypt"))
                }
                "7z" | "7za" | "7zz" => first == "a" && t.iter().any(|a| a.starts_with("-p")),
                "zip" => t.iter().any(|a| {
                    *a == "-e" || *a == "--encrypt" || a.starts_with("-P") || *a == "--password"
                }),
                "rar" => {
                    first == "a"
                        && t.iter()
                            .any(|a| a.starts_with("-p") || a.starts_with("-hp"))
                }
                "cipher" => has_ci(args, &["/e"]),
                _ => true,
            };
        if !encrypting {
            return self.raise(ReversibleChange);
        }
        let mass = name == "cipher"
            || args.iter().any(|a| a.glob || a.many)
            || t.iter().any(|a| {
                matches!(
                    *a,
                    "-r" | "-R" | "--recursive" | "--multifile" | "--encrypt-files"
                ) || cluster_has(a, 'r')
            })
            || positionals(args).len() > MASS_FILES;
        if mass {
            return self.deny(HardDeny::MassEncrypt, &format!("{name} {}", joined(args)));
        }
        self.writes(args, ReversibleChange);
    }

    fn package(&mut self, args: &[Field]) {
        const READ: &[&str] = &[
            "list",
            "ls",
            "show",
            "info",
            "search",
            "view",
            "outdated",
            "version",
            "--version",
            "-v",
            "-V",
            "help",
            "--help",
            "why",
            "explain",
            "tree",
            "query",
            "whoami",
            "audit",
        ];
        let sub = positionals(args)
            .first()
            .map(|a| a.text.to_ascii_lowercase());
        let flag_only = args.len() == 1 && READ.contains(&args[0].text.as_str());
        if sub.as_deref().is_some_and(|s| PUBLISH.contains(&s)) {
            self.egress_count += 1;
        }
        if flag_only || (sub.as_deref().is_some_and(|s| READ.contains(&s)) && !has(args, &["fix"]))
        {
            return;
        }
        self.raise(IrreversibleChange);
    }

    fn cloud(&mut self, args: &[Field]) {
        const READ: &[&str] = &[
            "ps", "images", "ls", "list", "get", "describe", "logs", "inspect", "version",
            "status", "show", "view", "plan", "top", "info", "search", "history", "diff",
            "validate", "whoami",
        ];
        const DESTROY: &[&str] = &[
            "destroy",
            "delete",
            "rm",
            "rmi",
            "prune",
            "remove",
            "uninstall",
            "purge",
            "kill",
        ];
        // Cloud and container CLIs talk to a remote API.
        self.egress_count += 1;
        let pos = positionals(args);
        if subcommands(args).any(|a| DESTROY.contains(&a)) {
            return self.raise(Destructive);
        }
        if pos.first().is_some_and(|a| READ.contains(&a.text.as_str())) {
            return;
        }
        self.raise(IrreversibleChange);
    }
}

/// Commands whose only effect is on the files they name (FR-EXEC-17 folder rules cover nothing else).
fn is_file_tool(name: &str) -> bool {
    const FILE_TOOLS: &[&str] = &[
        "tee",
        "ln",
        "link",
        "mklink",
        "touch",
        "mkdir",
        "md",
        "mkfifo",
        "mktemp",
        "truncate",
        "fallocate",
        "mv",
        "move",
        "ren",
        "rename",
        "cp",
        "copy",
        "xcopy",
        "robocopy",
        "install",
        "ditto",
        "rsync",
        "dd",
        "chmod",
        "chown",
        "chgrp",
        "attrib",
        "sed",
    ];
    READ_ONLY.contains(&name)
        || FILE_TOOLS.contains(&name)
        || DELETERS.contains(&name)
        || PS_READ_VERBS.iter().any(|v| name.starts_with(v))
}

/// Positionals that are not the value of the option before them (`--label remove` is a value).
fn subcommands(args: &[Field]) -> impl Iterator<Item = &str> {
    args.iter().enumerate().filter_map(|(i, a)| {
        let t = a.text.as_str();
        let prev = i
            .checked_sub(1)
            .map(|p| args[p].text.as_str())
            .unwrap_or("");
        let takes_value = (prev.starts_with("--") && !prev.contains('='))
            || (prev.len() == 2 && prev.starts_with('-'));
        (!t.starts_with('-') && !takes_value).then_some(t)
    })
}

fn is_recursive(arg: &str, windows: bool) -> bool {
    let lower = arg.to_ascii_lowercase();
    if windows {
        return matches!(lower.as_str(), "/s" | "-recurse" | "-r");
    }
    lower == "--recursive" || cluster_has(arg, 'r') || cluster_has(arg, 'R')
}

/// `/s`, `/q`, `/a:h` — cmd switches, not paths.
fn is_windows_option(arg: &str) -> bool {
    let b = arg.as_bytes();
    b.len() >= 2 && b[0] == b'/' && b[1].is_ascii_alphabetic() && (b.len() == 2 || b[2] == b':')
}

/// `host:path` or `user@host:path` (not `c:/…`).
fn is_remote_spec(text: &str) -> bool {
    match text.split_once(':') {
        Some((host, _)) => host.len() > 1 && !host.contains('/'),
        None => false,
    }
}

fn downloaded_files(name: &str, args: &[Field]) -> Vec<String> {
    let urls: Vec<&str> = args
        .iter()
        .map(|a| a.text.as_str())
        .filter(|t| t.contains("://"))
        .collect();
    let remote_names = || urls.iter().map(|u| url_basename(u)).collect::<Vec<_>>();
    match name {
        "curl" => {
            let mut files: Vec<String> = value_of(args, &["-o", "--output"])
                .map(|f| f.text)
                .into_iter()
                .collect();
            if has(args, &["-O", "--remote-name", "--remote-name-all"]) {
                files.extend(remote_names());
            }
            files
        }
        "wget" => match value_of(args, &["-O", "--output-document"]) {
            Some(f) if f.text == "-" => Vec::new(),
            Some(f) => vec![f.text],
            None => remote_names(),
        },
        "certutil" => positionals(args)
            .last()
            .filter(|f| !f.text.contains("://"))
            .map(|f| vec![f.text.clone()])
            .unwrap_or_default(),
        _ => value_of(args, &["-o", "-OutFile", "-outfile", "--out"])
            .map(|f| vec![f.text])
            .unwrap_or_default(),
    }
}

fn url_basename(url: &str) -> String {
    let path = url.split(['?', '#']).next().unwrap_or(url);
    match path.rsplit('/').next() {
        Some(name) if !name.is_empty() && !name.contains(':') => name.to_string(),
        _ => "index.html".into(),
    }
}
