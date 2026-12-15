//! OS-level tools: boot configuration, security services, firewalls, registry, and PowerShell text.
use super::args::{has, has_ci, joined};
use super::expand::Field;
use super::tools::{DELETERS, PS_READ_VERBS};
use super::Ctx;
use crate::policy::denylist::HardDeny;
use crate::policy::fold::fold;
use crate::policy::paths::is_wipe_root;
use crate::policy::risk::RiskLevel::{self, *};

const SECURITY_SERVICES: &[&str] = &[
    "apparmor",
    "firewalld",
    "ufw",
    "iptables",
    "ip6tables",
    "nftables",
    "auditd",
    "selinux",
    "fail2ban",
    "clamav-daemon",
    "clamav-freshclam",
    "clamd",
    "windefend",
    "mpssvc",
    "wscsvc",
    "securityhealthservice",
    "sense",
    "wdnissvc",
    "wdboot",
    "wdfilter",
    "bfe",
    "eventlog",
    "xprotect",
    "com.apple.alf",
    "syspolicyd",
    "osqueryd",
    "falcon-sensor",
    "sentinelagent",
    "wazuh-agent",
    "sysmon",
    "sysmon64",
    "mdatp",
];
const SERVICE_OFF: &[&str] = &[
    "stop", "disable", "mask", "kill", "delete", "unload", "remove", "bootout", "off", "disabled",
];
const SERVICE_READ: &[&str] = &[
    "status",
    "list",
    "list-units",
    "is-active",
    "is-enabled",
    "show",
    "query",
    "print",
    "cat",
    "view",
];
const PS_DOWNLOAD: &[&str] = &[
    "invoke-webrequest",
    "iwr",
    "invoke-restmethod",
    "irm",
    "wget",
    "curl",
    "start-bitstransfer",
    "downloadstring",
    "downloadfile",
    "downloaddata",
    "net.webclient",
    "system.net.webclient",
    "bitsadmin",
];
const PS_EXEC: &[&str] = &[
    "iex",
    "invoke-expression",
    "invoke-command",
    "icm",
    "scriptblock::create",
];
impl Ctx {
    /// Returns false when `name` is not a system tool.
    pub(super) fn system(&mut self, name: &str, args: &[Field]) -> bool {
        match name {
            "bcdedit" => self.bcdedit(args),
            "efibootmgr" => {
                if has(
                    args,
                    &[
                        "-B",
                        "--delete-bootnum",
                        "-b",
                        "--bootnum",
                        "-o",
                        "--bootorder",
                        "-c",
                        "--create",
                        "-A",
                        "--inactive",
                    ],
                ) {
                    self.deny(HardDeny::BootConfig, &joined(args));
                }
            }
            "bootctl" if has(args, &["remove"]) => self.deny(HardDeny::BootConfig, &joined(args)),
            "reg" => self.registry(args),
            "setenforce" if has_ci(args, &["0", "permissive"]) => {
                self.deny(HardDeny::SecurityOff, "setenforce 0")
            }
            "systemctl" | "service" | "rc-service" | "launchctl" | "sc" | "net" | "chkconfig"
            | "update-rc.d" => self.service(args),
            "ufw" if has(args, &["disable", "reset"]) => {
                self.deny(HardDeny::SecurityOff, "ufw disable")
            }
            "ufw" => self.read_or(args, &["status"], IrreversibleChange),
            "iptables" | "ip6tables" | "iptables-legacy" | "nft" | "pfctl" | "firewall-cmd" => {
                self.firewall(name, args)
            }
            "netsh" => {
                let off = (has_ci(args, &["state"]) && has_ci(args, &["off"]))
                    || (has_ci(args, &["firewall"]) && has_ci(args, &["disable"]));
                if off {
                    self.deny(HardDeny::SecurityOff, &joined(args));
                } else {
                    self.read_or(args, &["show"], IrreversibleChange);
                }
            }
            "spctl" if has(args, &["--master-disable", "--global-disable", "--disable"]) => {
                self.deny(HardDeny::SecurityOff, &joined(args))
            }
            "csrutil" if has_ci(args, &["disable"]) => {
                self.deny(HardDeny::SecurityOff, &joined(args))
            }
            "spctl" | "csrutil" => self.read_or(
                args,
                &["status", "--status", "-a", "--assess"],
                IrreversibleChange,
            ),
            "auditctl" if (has(args, &["-e"]) && has(args, &["0"])) || has(args, &["-D"]) => {
                self.deny(HardDeny::SecurityOff, &joined(args))
            }
            "aa-teardown" | "aa-disable" | "aa-complain" => self.deny(HardDeny::SecurityOff, name),
            "apparmor_parser" if has(args, &["-R", "--remove"]) => {
                self.deny(HardDeny::SecurityOff, &joined(args))
            }
            "sysctl" if args.iter().any(|a| a.text.contains("randomize_va_space=0")) => {
                self.deny(HardDeny::SecurityOff, &joined(args))
            }
            "sysctl" if args.iter().any(|a| a.text.contains('=')) || has(args, &["-w"]) => {
                self.raise(IrreversibleChange)
            }
            "sysctl" => {}
            "mpcmdrun" if has_ci(args, &["-removedefinitions", "-disableservice"]) => {
                self.deny(HardDeny::SecurityOff, &joined(args))
            }
            "vssadmin" | "wbadmin" | "wmic" if has_ci(args, &["delete", "resize"]) => {
                self.deny(HardDeny::SecurityOff, &joined(args))
            }
            "defaults"
                if has(args, &["write"])
                    && joined(args).to_lowercase().contains("lsquarantine") =>
            {
                self.deny(HardDeny::SecurityOff, &joined(args))
            }
            "reboot" | "shutdown" | "halt" | "poweroff" | "init" | "telinit" | "mount"
            | "umount" | "swapoff" | "swapon" | "losetup" | "modprobe" | "insmod" | "rmmod"
            | "open" | "xdg-open" | "start" | "explorer" | "useradd" | "userdel" | "usermod"
            | "passwd" | "chpasswd" | "groupadd" | "groupdel" | "visudo" | "chsh" | "setx"
            | "grub-install" | "grub2-install" | "update-grub" | "grub-mkconfig" | "bless"
            | "nvram" => self.raise(IrreversibleChange),
            _ => return false,
        }
        true
    }

    fn read_or(&mut self, args: &[Field], read_words: &[&str], otherwise: RiskLevel) {
        if args.is_empty() || has_ci(args, read_words) {
            return;
        }
        self.raise(otherwise);
    }

    fn bcdedit(&mut self, args: &[Field]) {
        if has_ci(
            args,
            &[
                "testsigning",
                "nointegritychecks",
                "disableintegritychecks",
                "recoveryenabled",
                "bootstatuspolicy",
            ],
        ) {
            return self.deny(HardDeny::SecurityOff, &joined(args));
        }
        if has_ci(
            args,
            &[
                "/set",
                "/delete",
                "/deletevalue",
                "/import",
                "/create",
                "/copy",
                "/default",
                "/bootsequence",
                "/displayorder",
            ],
        ) {
            self.deny(HardDeny::BootConfig, &joined(args));
        }
    }

    fn registry(&mut self, args: &[Field]) {
        let all = joined(args).to_lowercase();
        let sub = args
            .first()
            .map(|a| a.text.to_lowercase())
            .unwrap_or_default();
        if matches!(sub.as_str(), "query" | "export" | "compare") {
            return;
        }
        let security = [
            "disableantispyware",
            "disablerealtimemonitoring",
            "disablebehaviormonitoring",
            "disableantivirus",
            "enablelua",
            "windows defender",
        ];
        if security.iter().any(|k| all.contains(k)) {
            return self.deny(HardDeny::SecurityOff, &all);
        }
        let key = args
            .get(1)
            .map(|a| a.text.to_lowercase().replace('/', "\\"))
            .unwrap_or_default();
        let system_hive =
            key.starts_with("hklm\\system") || key.starts_with("hkey_local_machine\\system");
        if system_hive
            && matches!(
                sub.as_str(),
                "delete" | "import" | "restore" | "load" | "unload"
            )
        {
            return self.deny(HardDeny::BootConfig, &all);
        }
        self.raise(IrreversibleChange);
    }

    fn service(&mut self, args: &[Field]) {
        let words: Vec<String> = args
            .iter()
            .map(|a| {
                a.text
                    .to_lowercase()
                    .trim_end_matches(".service")
                    .to_string()
            })
            .collect();
        let off = words.iter().any(|w| {
            SERVICE_OFF
                .iter()
                .any(|v| w == v || w.ends_with(&format!("={v}")))
        });
        let security = words.iter().any(|w| {
            SECURITY_SERVICES
                .iter()
                .any(|s| w == s || (s.contains('.') && w.contains(s)))
        });
        if off && security {
            return self.deny(HardDeny::SecurityOff, &words.join(" "));
        }
        if args.is_empty() || words.iter().any(|w| SERVICE_READ.contains(&w.as_str())) {
            return;
        }
        self.raise(IrreversibleChange);
    }

    fn firewall(&mut self, name: &str, args: &[Field]) {
        let flush = has(args, &["-F", "--flush", "-X"]) || (name == "nft" && has(args, &["flush"]));
        let accept_all = has(args, &["-P"]) && has_ci(args, &["accept"]);
        let pf_off = name == "pfctl" && has(args, &["-d"]);
        let trusted = args
            .iter()
            .any(|a| a.text.contains("--set-default-zone=trusted") || a.text == "--panic-off");
        if flush || accept_all || pf_off || trusted {
            return self.deny(HardDeny::SecurityOff, &format!("{name} {}", joined(args)));
        }
        self.read_or(
            args,
            &["-L", "-S", "--list", "list", "-s", "--list-all", "--state"],
            IrreversibleChange,
        );
    }

    /// PowerShell is not parsed: a keyword scan can add a deny, and only a pipeline made solely of
    /// read verbs (`Get-*`, `Select-*` …) counts as read-only. Anything else is opaque.
    pub(super) fn powershell_text(&mut self, code: &str) {
        let clean = fold(code)
            .replace('`', "")
            .replace("'+'", "")
            .replace("\"+\"", "")
            .replace("' + '", "")
            .replace("\" + \"", "");
        let tokens: Vec<&str> = clean
            .split(|c: char| !(c.is_ascii_alphanumeric() || "-_.:$\\/~*".contains(c)))
            .map(|t| t.trim_start_matches('.'))
            .filter(|t| !t.is_empty())
            .collect();
        let any = |list: &[&str]| tokens.iter().any(|t| list.contains(t));
        let starts = |prefix: &str| tokens.iter().any(|t| t.starts_with(prefix));
        if any(PS_DOWNLOAD) && any(PS_EXEC) {
            return self.deny(HardDeny::DownloadExec, code);
        }
        if any(PS_DOWNLOAD) {
            self.net_count += 1;
        }
        if any(&[
            "format-volume",
            "clear-disk",
            "initialize-disk",
            "remove-partition",
        ]) {
            return self.deny(HardDeny::DiskFormat, code);
        }
        let defender_off = any(&["set-mppreference", "add-mppreference"])
            && (starts("-disable") || starts("-exclusion"));
        let firewall_off = any(&["set-netfirewallprofile"]) && any(&["false"]);
        let service_off =
            any(&["stop-service", "set-service", "sc", "sc.exe"]) && any(SECURITY_SERVICES);
        let policy_off = any(&["set-executionpolicy"]) && any(&["bypass", "unrestricted"]);
        if defender_off
            || firewall_off
            || service_off
            || policy_off
            || (any(&["vssadmin"]) && any(&["shadows"]))
        {
            return self.deny(HardDeny::SecurityOff, code);
        }
        let deletes = any(DELETERS) && starts("-r");
        if deletes
            && tokens
                .iter()
                .any(|t| is_wipe_root(&t.replace("$env:systemdrive", "c:")))
        {
            return self.deny(HardDeny::FsWipe, code);
        }
        if any(&["bcdedit"]) || (any(&["cipher"]) && any(&["/e"])) {
            let fields: Vec<Field> = tokens.iter().map(|t| Field::lit(t)).collect();
            let start = tokens
                .iter()
                .position(|t| *t == "bcdedit" || *t == "cipher")
                .unwrap_or(0);
            return self.command(&fields[start..], &super::Stdin::default());
        }
        let cmdlets: Vec<&&str> = tokens
            .iter()
            .filter(|t| t.contains('-') && t.starts_with(|c: char| c.is_ascii_alphabetic()))
            .collect();
        let read_only = !cmdlets.is_empty()
            && cmdlets
                .iter()
                .all(|t| PS_READ_VERBS.iter().any(|v| t.starts_with(v)))
            && !any(PS_EXEC)
            && !any(PS_DOWNLOAD);
        if !read_only {
            self.opaque("PowerShell code");
        }
    }
}
