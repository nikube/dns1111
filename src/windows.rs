//! Windows : API iphlpapi, qui couvre le réglage de la carte et celui du profil réseau.
use crate::{Res, V4, V6, effective};
use std::os::windows::ffi::OsStrExt;
use std::ptr::{null, null_mut};

const FLAG_IPV6: u64 = 0x1;
const FLAG_NAMESERVER: u64 = 0x2;
const FLAG_PROFILE_NAMESERVER: u64 = 0x200;

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct Guid(u32, u16, u16, [u8; 8]);

/// DNS_INTERFACE_SETTINGS (netioapi.h), version 1.
#[repr(C)]
struct DnsSettings {
    version: u32,
    flags: u64,
    domain: *mut u16,
    name_server: *mut u16,
    search_list: *mut u16,
    registration_enabled: u32,
    register_adapter_name: u32,
    enable_llmnr: u32,
    query_adapter_name: u32,
    profile_name_server: *mut u16,
}

impl DnsSettings {
    fn new(flags: u64) -> Self {
        DnsSettings {
            version: 1,
            flags,
            domain: null_mut(),
            name_server: null_mut(),
            search_list: null_mut(),
            registration_enabled: 0,
            register_adapter_name: 0,
            enable_llmnr: 0,
            query_adapter_name: 0,
            profile_name_server: null_mut(),
        }
    }
}

#[link(name = "iphlpapi", kind = "raw-dylib")]
unsafe extern "system" {
    fn GetBestInterface(dest: u32, index: *mut u32) -> u32;
    fn ConvertInterfaceIndexToLuid(index: u32, luid: *mut u64) -> u32;
    fn ConvertInterfaceLuidToGuid(luid: *const u64, guid: *mut Guid) -> u32;
    fn ConvertInterfaceLuidToAlias(luid: *const u64, alias: *mut u16, len: usize) -> u32;
    fn GetInterfaceDnsSettings(guid: Guid, settings: *mut DnsSettings) -> u32;
    fn SetInterfaceDnsSettings(guid: Guid, settings: *const DnsSettings) -> u32;
    fn FreeInterfaceDnsSettings(settings: *mut DnsSettings);
}
#[link(name = "dnsapi", kind = "raw-dylib")]
unsafe extern "system" {
    fn DnsFlushResolverCache() -> i32;
}
#[link(name = "user32", kind = "raw-dylib")]
unsafe extern "system" {
    fn MessageBoxW(hwnd: *const u8, text: *const u16, title: *const u16, kind: u32) -> i32;
}
#[link(name = "shell32", kind = "raw-dylib")]
unsafe extern "system" {
    fn ShellExecuteW(
        hwnd: *const u8,
        verb: *const u16,
        file: *const u16,
        args: *const u16,
        dir: *const u16,
        show: i32,
    ) -> isize;
}

fn check(what: &str, code: u32) -> Res<()> {
    if code == 0 {
        return Ok(());
    }
    Err(format!("{what} : {}", std::io::Error::from_raw_os_error(code as i32)))
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}

unsafe fn from_wide(p: *const u16) -> String {
    if p.is_null() {
        return String::new();
    }
    let len = (0..).take_while(|&i| unsafe { *p.add(i) } != 0).count();
    String::from_utf16_lossy(unsafe { std::slice::from_raw_parts(p, len) })
}

fn message_box(text: &str, kind: u32) -> i32 {
    unsafe { MessageBoxW(null(), wide(text).as_ptr(), wide("DNS 1.1.1.1").as_ptr(), kind) }
}

pub fn info(text: &str) {
    message_box(text, 0x40); // MB_ICONINFORMATION
}

pub fn error(text: &str) {
    message_box(text, 0x10); // MB_ICONERROR
}

pub fn ask(text: &str) -> bool {
    message_box(text, 0x24) == 6 // MB_YESNO | MB_ICONQUESTION, IDYES
}

/// Se relance en admin (UAC) ; c'est cette seconde instance qui affiche le résultat.
/// Un refus de l'UAC n'est pas une erreur.
pub fn change(_: &Guid, on: bool) -> Res<bool> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let exe: Vec<u16> = exe.as_os_str().encode_wide().chain([0]).collect();
    let arg = wide(if on { "on" } else { "off" });
    let code = unsafe { ShellExecuteW(null(), wide("runas").as_ptr(), exe.as_ptr(), arg.as_ptr(), null(), 1) };
    // Succès au-delà de 32 ; 5 = UAC refusé.
    if code > 32 || code == 5 { Ok(false) } else { Err(format!("Passage en administrateur impossible (code {code})")) }
}

/// Carte qui porte la route vers Internet : (nom, guid).
// ponytail: une seule carte ; avec un exit node Tailscale ce serait Tailscale. Le nom est affiché.
pub fn interface() -> Res<(String, Guid)> {
    let (mut index, mut luid, mut guid) = (0, 0, Guid::default());
    let mut alias = [0u16; 257];
    unsafe {
        check("Pas de connexion Internet", GetBestInterface(u32::from_ne_bytes([1, 1, 1, 1]), &mut index))?;
        check("Carte réseau", ConvertInterfaceIndexToLuid(index, &mut luid))?;
        check("Carte réseau", ConvertInterfaceLuidToGuid(&luid, &mut guid))?;
        check("Carte réseau", ConvertInterfaceLuidToAlias(&luid, alias.as_mut_ptr(), alias.len()))?;
        Ok((from_wide(alias.as_ptr()), guid))
    }
}

/// DNS IPv4 forcé ; vide = automatique (box).
pub fn current(guid: &Guid) -> Res<String> {
    let mut s = DnsSettings::new(FLAG_NAMESERVER | FLAG_PROFILE_NAMESERVER);
    unsafe {
        check("Lecture du DNS", GetInterfaceDnsSettings(*guid, &mut s))?;
        let found = effective(from_wide(s.profile_name_server), from_wide(s.name_server));
        FreeInterfaceDnsSettings(&mut s);
        Ok(found)
    }
}

pub fn apply(guid: &Guid, on: bool) -> Res<()> {
    for (family, servers) in [(0, V4), (FLAG_IPV6, V6)] {
        let mut servers = wide(if on { servers } else { "" });
        let mut empty = wide("");
        let mut s = DnsSettings::new(family | FLAG_NAMESERVER | FLAG_PROFILE_NAMESERVER);
        s.name_server = servers.as_mut_ptr();
        s.profile_name_server = empty.as_mut_ptr();
        let code = unsafe { SetInterfaceDnsSettings(*guid, &s) };
        // IPv6 absent de la carte (ERROR_FILE_NOT_FOUND, ERROR_NOT_FOUND) : rien à régler.
        if !(family == FLAG_IPV6 && matches!(code, 2 | 1168)) {
            check("Modification du DNS", code)?;
        }
    }
    unsafe { DnsFlushResolverCache() };
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Le cas des Paramètres Windows : 1.1.1.1 posé sur le profil réseau doit aussi sauter.
    #[test]
    #[ignore = "modifie le DNS de la machine (admin)"]
    fn live_profile_is_cleared() {
        let (_, guid) = interface().unwrap();
        let mut servers = wide(V4);
        let mut s = DnsSettings::new(FLAG_PROFILE_NAMESERVER);
        s.profile_name_server = servers.as_mut_ptr();
        check("profil", unsafe { SetInterfaceDnsSettings(guid, &s) }).unwrap();
        assert_eq!(current(&guid).unwrap(), V4);
        apply(&guid, false).unwrap();
        assert_eq!(current(&guid).unwrap(), "");
    }
}
