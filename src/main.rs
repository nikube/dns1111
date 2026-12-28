//! Double-clic : affiche l'état du DNS 1.1.1.1 et propose de l'activer ou de le désactiver.
//! `dns1111.exe on|off` applique directement (droits admin requis).
#![cfg_attr(not(test), windows_subsystem = "windows")]

use std::ptr::{null, null_mut};

const V4: &str = "1.1.1.1,1.0.0.1";
const V6: &str = "2606:4700:4700::1111,2606:4700:4700::1001";

const FLAG_IPV6: u64 = 0x1;
const FLAG_NAMESERVER: u64 = 0x2;
const FLAG_PROFILE_NAMESERVER: u64 = 0x200;

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct Guid(u32, u16, u16, [u8; 8]);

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

type Res<T> = Result<T, String>;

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

fn message(text: &str, kind: u32) -> i32 {
    unsafe { MessageBoxW(null(), wide(text).as_ptr(), wide("DNS 1.1.1.1").as_ptr(), kind) }
}

/// Carte qui porte la route vers Internet : (nom, guid).
// ponytail: une seule carte ; avec un exit node Tailscale ce serait Tailscale. Le nom est affiché.
fn interface() -> Res<(String, Guid)> {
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

/// DNS IPv4 forcé sur la carte ; vide = automatique (box).
fn current(guid: Guid) -> Res<String> {
    let mut s = DnsSettings::new(FLAG_NAMESERVER | FLAG_PROFILE_NAMESERVER);
    unsafe {
        check("Lecture du DNS", GetInterfaceDnsSettings(guid, &mut s))?;
        let found = effective(from_wide(s.profile_name_server), from_wide(s.name_server));
        FreeInterfaceDnsSettings(&mut s);
        Ok(found)
    }
}

/// Le réglage du profil réseau (Paramètres Windows, par Wi-Fi) prime sur celui de la carte.
fn effective(profile: String, adapter: String) -> String {
    if profile.is_empty() { adapter } else { profile }
}

fn is_on(servers: &str) -> bool {
    servers.split([',', ' ']).any(|s| s == "1.1.1.1")
}

fn describe(name: &str, servers: &str) -> String {
    match servers {
        s if is_on(s) => format!("{name} : 1.1.1.1 activé"),
        "" => format!("{name} : 1.1.1.1 désactivé (DNS automatique)"),
        s => format!("{name} : 1.1.1.1 désactivé (DNS actuel : {s})"),
    }
}

fn apply(guid: Guid, on: bool) -> Res<()> {
    for (family, servers) in [(0, V4), (FLAG_IPV6, V6)] {
        let mut servers = wide(if on { servers } else { "" });
        let mut empty = wide("");
        let mut s = DnsSettings::new(family | FLAG_NAMESERVER | FLAG_PROFILE_NAMESERVER);
        s.name_server = servers.as_mut_ptr();
        s.profile_name_server = empty.as_mut_ptr();
        check("Modification du DNS", unsafe { SetInterfaceDnsSettings(guid, &s) })?;
    }
    unsafe { DnsFlushResolverCache() };
    Ok(())
}

fn run() -> Res<()> {
    let (name, guid) = interface()?;
    if let Some(arg) = std::env::args().nth(1) {
        let on = match arg.as_str() {
            "on" => true,
            "off" => false,
            _ => return Err("Usage : dns1111.exe [on|off]".into()),
        };
        apply(guid, on)?;
        message(&describe(&name, &current(guid)?), 0x40); // MB_ICONINFORMATION
        return Ok(());
    }

    let servers = current(guid)?;
    let (question, arg) = if is_on(&servers) { ("Désactiver ?", "off") } else { ("Activer ?", "on") };
    let answer = message(&format!("{}\n\n{question}", describe(&name, &servers)), 0x24); // MB_YESNO | MB_ICONQUESTION
    if answer == 6 {
        // IDYES : on se relance en admin (UAC). Un refus de l'UAC n'est pas une erreur.
        let exe = std::env::current_exe().map_err(|e| e.to_string())?;
        let exe = wide(&exe.to_string_lossy());
        unsafe { ShellExecuteW(null(), wide("runas").as_ptr(), exe.as_ptr(), wide(arg).as_ptr(), null(), 1) };
    }
    Ok(())
}

fn main() {
    if let Err(e) = run() {
        message(&e, 0x10); // MB_ICONERROR
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn state() {
        assert!(is_on(V4) && is_on("9.9.9.9 1.1.1.1"));
        assert!(!is_on("") && !is_on("1.1.1.10") && !is_on("192.168.1.1"));
        assert_eq!(effective("1.1.1.1".into(), "9.9.9.9".into()), "1.1.1.1");
        assert_eq!(effective("".into(), "9.9.9.9".into()), "9.9.9.9");
    }

    /// Lecture seule sur la vraie machine : `cargo test -- --nocapture`.
    #[test]
    fn reads_live_state() {
        let (name, guid) = interface().unwrap();
        println!("{}", describe(&name, &current(guid).unwrap()));
    }
}
