//! Linux : NetworkManager (`nmcli`), qui gère lui-même les droits via polkit.
//! Lancé depuis un terminal, on discute dans le terminal ; sinon fenêtres `zenity`.
use crate::{Res, V4, V6, cmd};
use std::io::{IsTerminal, stdin};

pub struct Connection {
    device: String,
    uuid: String,
}

fn zenity(kind: &str, text: &str) -> bool {
    cmd("zenity", &[kind, "--no-markup", "--title=DNS 1.1.1.1", &format!("--text={text}")]).is_ok()
}

pub fn info(text: &str) {
    if stdin().is_terminal() { println!("{text}") } else { zenity("--info", text); }
}

pub fn error(text: &str) {
    if stdin().is_terminal() { eprintln!("{text}") } else { zenity("--error", text); }
}

pub fn ask(text: &str) -> bool {
    if !stdin().is_terminal() {
        return zenity("--question", text);
    }
    println!("{text} [o/N]");
    let mut answer = String::new();
    stdin().read_line(&mut answer).is_ok() && matches!(answer.trim(), "o" | "O" | "oui" | "y")
}

pub fn change(c: &Connection, on: bool) -> Res<bool> {
    apply(c, on).map(|_| true)
}

/// Connexion NetworkManager qui porte la route vers Internet.
pub fn interface() -> Res<(String, Connection)> {
    let route = cmd("ip", &["route", "get", "1.1.1.1"])?;
    let mut words = route.split_whitespace().skip_while(|w| *w != "dev");
    let device = words.nth(1).ok_or("Pas de connexion Internet")?.to_string();
    let uuid = cmd("nmcli", &["-g", "GENERAL.CON-UUID", "device", "show", &device])?;
    if uuid.is_empty() {
        return Err(format!("{device} n'est pas géré par NetworkManager"));
    }
    let name = get("connection.id", &uuid)?;
    Ok((name, Connection { device, uuid }))
}

fn get(field: &str, uuid: &str) -> Res<String> {
    cmd("nmcli", &["-e", "no", "-g", field, "connection", "show", uuid])
}

/// DNS IPv4 forcés ; vide = automatique.
pub fn current(c: &Connection) -> Res<String> {
    get("ipv4.dns", &c.uuid)
}

pub fn apply(c: &Connection, on: bool) -> Res<()> {
    let ignore = if on { "yes" } else { "no" };
    let (v4, v6) = if on { (V4, V6) } else { ("", "") };
    let mut args = vec!["connection", "modify", &c.uuid, "ipv4.dns", v4, "ipv4.ignore-auto-dns", ignore];
    // NetworkManager refuse un DNS IPv6 si IPv6 est coupé sur la connexion.
    if matches!(get("ipv6.method", &c.uuid)?.as_str(), "auto" | "dhcp" | "manual") {
        args.extend(["ipv6.dns", v6, "ipv6.ignore-auto-dns", ignore]);
    }
    cmd("nmcli", &args)?;
    cmd("nmcli", &["device", "reapply", &c.device])?;
    Ok(())
}
