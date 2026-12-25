//! Is an address one of this machine's own interfaces? A public address can be, and a page served
//! there is this machine's, not the web's.
use std::net::IpAddr;

/// `true` also when Windows cannot list the addresses: nothing is fetched on a guess.
#[cfg(windows)]
pub fn is_this_machine(ip: IpAddr) -> bool {
    own_addresses().is_none_or(|own| own.contains(&ip.to_canonical()))
}

// simple: macOS and Linux have no list without a new dependency; loopback and private ranges are
// refused there, a public address of the machine itself is not.
#[cfg(not(windows))]
pub fn is_this_machine(_: IpAddr) -> bool {
    false
}

#[cfg(windows)]
fn own_addresses() -> Option<Vec<IpAddr>> {
    use windows_sys::Win32::NetworkManagement::IpHelper::{
        FreeMibTable, GetUnicastIpAddressTable, MIB_UNICASTIPADDRESS_TABLE,
    };
    use windows_sys::Win32::Networking::WinSock::{AF_INET, AF_INET6, AF_UNSPEC};

    let mut table: *mut MIB_UNICASTIPADDRESS_TABLE = std::ptr::null_mut();
    // SAFETY: on success `table` points to a table that is freed below.
    if unsafe { GetUnicastIpAddressTable(AF_UNSPEC, &mut table) } != 0 {
        return None;
    }
    // SAFETY: the table holds `NumEntries` rows, one after another from `Table`.
    let rows = unsafe {
        std::slice::from_raw_parts((*table).Table.as_ptr(), (*table).NumEntries as usize)
    };
    let own = rows
        .iter()
        .filter_map(|row| {
            // SAFETY: `si_family` says which member of the union Windows filled.
            unsafe {
                match row.Address.si_family {
                    AF_INET => {
                        let raw = row.Address.Ipv4.sin_addr.S_un.S_addr;
                        Some(IpAddr::from(raw.to_ne_bytes()))
                    }
                    AF_INET6 => Some(IpAddr::from(row.Address.Ipv6.sin6_addr.u.Byte)),
                    _ => None,
                }
            }
        })
        .collect();
    // SAFETY: `table` came from the call above and is not used again.
    unsafe { FreeMibTable(table.cast()) };
    Some(own)
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;

    #[test]
    fn nfr_sec_s10_an_address_of_this_machine_is_told_apart() {
        assert!(is_this_machine("127.0.0.1".parse().unwrap()));
        assert!(is_this_machine("::1".parse().unwrap()));
        assert!(!is_this_machine("93.184.216.34".parse().unwrap()));
    }
}
