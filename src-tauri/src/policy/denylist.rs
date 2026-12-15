use serde::Serialize;

/// FR-EXEC-06 / BR-EXEC-040: no setting, user or model can lift these. The eighth, `SecurityConfig`,
/// is FR-EXEC-19 (agents editing Agent Desk's own security files, FSD EXEC-020-A1 "deny, never ask").
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum HardDeny {
    FsWipe,
    BlockDevice,
    DiskFormat,
    BootConfig,
    SecurityOff,
    DownloadExec,
    MassEncrypt,
    SecurityConfig,
}

impl HardDeny {
    pub const ALL: [HardDeny; 8] = [
        Self::FsWipe,
        Self::BlockDevice,
        Self::DiskFormat,
        Self::BootConfig,
        Self::SecurityOff,
        Self::DownloadExec,
        Self::MassEncrypt,
        Self::SecurityConfig,
    ];

    /// API-SPEC 3 `context.ruleId`, e.g. `hard_deny.fs_wipe`.
    pub fn rule_id(self) -> &'static str {
        match self {
            Self::FsWipe => "hard_deny.fs_wipe",
            Self::BlockDevice => "hard_deny.block_device",
            Self::DiskFormat => "hard_deny.disk_format",
            Self::BootConfig => "hard_deny.boot_config",
            Self::SecurityOff => "hard_deny.security_off",
            Self::DownloadExec => "hard_deny.download_exec",
            Self::MassEncrypt => "hard_deny.mass_encrypt",
            Self::SecurityConfig => "hard_deny.security_config",
        }
    }

    /// The `<หมวด>` in EXEC-020-E1, worded as BR-EXEC-040 lists them.
    pub fn label(self) -> &'static str {
        match self {
            Self::FsWipe => "ลบทั้งระบบไฟล์",
            Self::BlockDevice => "เขียนทับอุปกรณ์บล็อก",
            Self::DiskFormat => "จัดรูปแบบดิสก์",
            Self::BootConfig => "แก้ค่าระบบที่ทำให้เครื่องบูตไม่ได้",
            Self::SecurityOff => "ปิดกลไกความปลอดภัยของ OS",
            Self::DownloadExec => "ดาวน์โหลดสคริปต์เข้าตัวแปลคำสั่งโดยตรง",
            Self::MassEncrypt => "เข้ารหัสไฟล์จำนวนมากในคราวเดียว",
            Self::SecurityConfig => "แก้ไฟล์ตั้งค่าความปลอดภัยของ Agent Desk",
        }
    }
}
