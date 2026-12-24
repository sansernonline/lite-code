//! Windows Filtering Platform filters that block every connection the sandbox user makes or
//! accepts: outbound TCP and UDP (DNS to any server included), listening, inbound, IPv4 and IPv6,
//! loopback too. Persistent (they outlive a reboot) and removed by key on uninstall. Adding or
//! removing them needs admin; nothing per run.
use super::ffi;
use std::{io, mem, ptr};
use windows_sys::core::GUID;
use windows_sys::Win32::Foundation::HANDLE;
use windows_sys::Win32::NetworkManagement::WindowsFilteringPlatform::*;

const PROVIDER: GUID = GUID::from_u128(0x5f1c_9a2e_7b3d_4c61_a8e4_1d2b_3c4f_5a60);
const SUBLAYER: GUID = GUID::from_u128(0x5f1c_9a2e_7b3d_4c61_a8e4_1d2b_3c4f_5a61);
/// One filter per layer: connect (outbound, UDP's first packet included), listen and accept.
const FILTERS: [(GUID, GUID); 6] = [
    (
        GUID::from_u128(0x5f1c_9a2e_7b3d_4c61_a8e4_1d2b_3c4f_5a71),
        FWPM_LAYER_ALE_AUTH_CONNECT_V4,
    ),
    (
        GUID::from_u128(0x5f1c_9a2e_7b3d_4c61_a8e4_1d2b_3c4f_5a72),
        FWPM_LAYER_ALE_AUTH_CONNECT_V6,
    ),
    (
        GUID::from_u128(0x5f1c_9a2e_7b3d_4c61_a8e4_1d2b_3c4f_5a73),
        FWPM_LAYER_ALE_AUTH_LISTEN_V4,
    ),
    (
        GUID::from_u128(0x5f1c_9a2e_7b3d_4c61_a8e4_1d2b_3c4f_5a74),
        FWPM_LAYER_ALE_AUTH_LISTEN_V6,
    ),
    (
        GUID::from_u128(0x5f1c_9a2e_7b3d_4c61_a8e4_1d2b_3c4f_5a75),
        FWPM_LAYER_ALE_AUTH_RECV_ACCEPT_V4,
    ),
    (
        GUID::from_u128(0x5f1c_9a2e_7b3d_4c61_a8e4_1d2b_3c4f_5a76),
        FWPM_LAYER_ALE_AUTH_RECV_ACCEPT_V6,
    ),
];
const RPC_C_AUTHN_DEFAULT: u32 = 0xFFFF_FFFF;
const ALREADY_EXISTS: u32 = 0x8032_0009;
/// Lets the filter match: the ALE user condition is an access check against this right.
const MATCH_FILTER: &str = "CC";
/// Who may see or change the filters: admins and SYSTEM in full, any signed-in user may read
/// them, so a run without admin can check they are still there.
const FILTER_ACCESS: &str = "O:BAG:BAD:(A;;GA;;;BA)(A;;GA;;;SY)(A;;GR;;;AU)";

/// Blocks `user_sid`; run again, it first takes the old filters off.
pub fn block(user_sid: &str) -> io::Result<()> {
    let engine = Engine::open()?;
    engine.in_transaction(|h| {
        delete_all(h);
        add_provider(h)?;
        add_sublayer(h)?;
        let rule = format!("O:LSD:(A;;{MATCH_FILTER};;;{user_sid})");
        let sd = SelfRelative::parse(&rule)?;
        let access = SelfRelative::parse(FILTER_ACCESS)?;
        FILTERS
            .iter()
            .try_for_each(|(key, layer)| add_filter(h, (key, layer), &sd, &access))
    })
}

pub fn unblock() -> io::Result<()> {
    let engine = Engine::open()?;
    engine.in_transaction(|h| {
        delete_all(h);
        Ok(())
    })
}

/// Every filter is in place; false too when they cannot be read.
pub fn all_present() -> bool {
    Engine::open().is_ok_and(|e| FILTERS.iter().all(|(key, _)| e.has(key)))
}

/// Whether any of the filters is still there (the uninstall check).
#[cfg(test)]
pub fn any_left() -> io::Result<bool> {
    let engine = Engine::open()?;
    Ok(FILTERS.iter().any(|(key, _)| engine.has(key)))
}

fn delete_all(h: HANDLE) {
    // SAFETY: deleting by key; a key that is not there only returns an error code.
    unsafe {
        for (key, _) in &FILTERS {
            FwpmFilterDeleteByKey0(h, key);
        }
        FwpmSubLayerDeleteByKey0(h, &SUBLAYER);
        FwpmProviderDeleteByKey0(h, &PROVIDER);
    }
}

fn add_provider(h: HANDLE) -> io::Result<()> {
    let name = ffi::wide("Lite Code sandbox");
    // SAFETY: an all-zero FWPM_PROVIDER0 is valid: no data, no service name.
    let mut provider: FWPM_PROVIDER0 = unsafe { mem::zeroed() };
    provider.providerKey = PROVIDER;
    provider.displayData.name = name.as_ptr() as *mut u16;
    provider.flags = FWPM_PROVIDER_FLAG_PERSISTENT;
    // SAFETY: `provider` and its name outlive the call.
    check(unsafe { FwpmProviderAdd0(h, &provider, ptr::null_mut()) })
}

fn add_sublayer(h: HANDLE) -> io::Result<()> {
    let name = ffi::wide("Lite Code sandbox: no network for the sandbox user");
    let mut provider = PROVIDER;
    // SAFETY: an all-zero FWPM_SUBLAYER0 is valid.
    let mut sublayer: FWPM_SUBLAYER0 = unsafe { mem::zeroed() };
    sublayer.subLayerKey = SUBLAYER;
    sublayer.displayData.name = name.as_ptr() as *mut u16;
    sublayer.flags = FWPM_SUBLAYER_FLAG_PERSISTENT;
    sublayer.providerKey = &mut provider;
    sublayer.weight = u16::MAX;
    // SAFETY: `sublayer` and what it points to outlive the call.
    check(unsafe { FwpmSubLayerAdd0(h, &sublayer, ptr::null_mut()) })
}

fn add_filter(
    h: HANDLE,
    (key, layer): (&GUID, &GUID),
    sd: &SelfRelative,
    access: &SelfRelative,
) -> io::Result<()> {
    let name = ffi::wide("Lite Code sandbox: block");
    let mut provider = PROVIDER;
    let mut blob = FWP_BYTE_BLOB {
        size: sd.len,
        data: sd.raw.cast(),
    };
    // SAFETY: an all-zero condition is valid before its fields are set.
    let mut condition: FWPM_FILTER_CONDITION0 = unsafe { mem::zeroed() };
    condition.fieldKey = FWPM_CONDITION_ALE_USER_ID;
    condition.matchType = FWP_MATCH_EQUAL;
    condition.conditionValue.r#type = FWP_SECURITY_DESCRIPTOR_TYPE;
    condition.conditionValue.Anonymous.sd = &mut blob;
    // SAFETY: an all-zero FWPM_FILTER0 is valid: empty weight, no context.
    let mut filter: FWPM_FILTER0 = unsafe { mem::zeroed() };
    filter.filterKey = *key;
    filter.displayData.name = name.as_ptr() as *mut u16;
    // A later "permit" filter in a higher sublayer cannot override this block.
    filter.flags = FWPM_FILTER_FLAG_PERSISTENT | FWPM_FILTER_FLAG_CLEAR_ACTION_RIGHT;
    filter.providerKey = &mut provider;
    filter.layerKey = *layer;
    filter.subLayerKey = SUBLAYER;
    filter.weight.r#type = FWP_EMPTY;
    filter.numFilterConditions = 1;
    filter.filterCondition = &mut condition;
    filter.action.r#type = FWP_ACTION_BLOCK;
    // SAFETY: `filter` and everything it points to outlive the call.
    check(unsafe { FwpmFilterAdd0(h, &filter, access.raw, ptr::null_mut()) })
}

struct Engine(HANDLE);

impl Engine {
    fn open() -> io::Result<Self> {
        let mut handle = ptr::null_mut();
        // SAFETY: local engine, default authentication, no session (persistent objects).
        let status = unsafe {
            FwpmEngineOpen0(
                ptr::null(),
                RPC_C_AUTHN_DEFAULT,
                ptr::null(),
                ptr::null(),
                &mut handle,
            )
        };
        check(status)?;
        Ok(Self(handle))
    }

    fn has(&self, key: &GUID) -> bool {
        let mut found = ptr::null_mut();
        // SAFETY: `found` is freed with FwpmFreeMemory0 when the call fills it.
        let status = unsafe { FwpmFilterGetByKey0(self.0, key, &mut found) };
        if status == 0 {
            // SAFETY: as above.
            unsafe { FwpmFreeMemory0((&mut found as *mut *mut FWPM_FILTER0).cast()) };
        }
        status == 0
    }

    /// All or nothing: a failure leaves the filters as they were.
    fn in_transaction(&self, work: impl FnOnce(HANDLE) -> io::Result<()>) -> io::Result<()> {
        // SAFETY: the engine is open.
        check(unsafe { FwpmTransactionBegin0(self.0, 0) })?;
        match work(self.0) {
            // SAFETY: a transaction is open.
            Ok(()) => check(unsafe { FwpmTransactionCommit0(self.0) }),
            Err(e) => {
                // SAFETY: a transaction is open.
                unsafe { FwpmTransactionAbort0(self.0) };
                Err(e)
            }
        }
    }
}

impl Drop for Engine {
    fn drop(&mut self) {
        // SAFETY: opened in `open`, closed only here.
        unsafe { FwpmEngineClose0(self.0) };
    }
}

/// A self-relative security descriptor made from SDDL.
struct SelfRelative {
    raw: *mut core::ffi::c_void,
    len: u32,
}

impl SelfRelative {
    fn parse(sddl: &str) -> io::Result<Self> {
        let (mut raw, mut len) = (ptr::null_mut(), 0);
        // SAFETY: the text is null-terminated; the descriptor is freed on drop.
        let ok = unsafe {
            ffi::ConvertStringSecurityDescriptorToSecurityDescriptorW(
                ffi::wide(sddl).as_ptr(),
                ffi::SDDL_REVISION_1,
                &mut raw,
                &mut len,
            )
        };
        if ok == 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(Self { raw, len })
    }
}

impl Drop for SelfRelative {
    fn drop(&mut self) {
        // SAFETY: allocated by the conversion.
        unsafe { ffi::LocalFree(self.raw) };
    }
}

fn check(status: u32) -> io::Result<()> {
    match status {
        0 | ALREADY_EXISTS => Ok(()),
        code => Err(io::Error::other(format!("WFP error {code:#x}"))),
    }
}
