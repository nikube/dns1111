//! macOS : `networksetup` pour le DNS, `osascript` pour les fenêtres et le mot de passe admin.
use crate::{Res, V4, V6, cmd};
use std::net::IpAddr;

/// Exécute un AppleScript ; `args` arrive dans `argv`, donc sans échappement à gérer.
fn script(line: &str, args: &[&str]) -> Res<String> {
    let mut all = vec!["-e", "on run argv", "-e", line, "-e", "end run", "--"];
    all.extend(args);
    cmd("/usr/bin/osascript", &all)
}

pub fn info(text: &str) {
    let _ = script("display dialog (item 1 of argv) with title \"DNS 1.1.1.1\" buttons {\"OK\"} default button 1", &[text]);
}

pub fn error(text: &str) {
    let _ = script("display dialog (item 1 of argv) with title \"DNS 1.1.1.1\" buttons {\"OK\"} default button 1 with icon stop", &[text]);
}

pub fn ask(text: &str) -> bool {
    let line = "display dialog (item 1 of argv) with title \"DNS 1.1.1.1\" buttons {\"Non\", \"Oui\"} default button \"Oui\"";
    script(line, &[text]).is_ok_and(|s| s.ends_with("Oui"))
}

/// argv : service, puis serveurs séparés par des espaces.
const SET_DNS: &str = "do shell script \"/usr/sbin/networksetup -setdnsservers \" & (quoted form of item 1 of argv) \
    & \" \" & (item 2 of argv) & \" && { /usr/bin/dscacheutil -flushcache; /usr/bin/killall -HUP mDNSResponder; true; }\"";

fn servers(on: bool) -> String {
    if on { format!("{V4},{V6}").replace(',', " ") } else { "Empty".into() }
}

/// Seules des commandes système tournent en root, jamais ce binaire (modifiable, et bloqué dans Téléchargements).
/// `false` si l'utilisateur annule la demande de mot de passe (-128).
pub fn change(service: &String, on: bool) -> Res<bool> {
    match script(&format!("{SET_DNS} with administrator privileges"), &[service, &servers(on)]) {
        Ok(_) => Ok(true),
        Err(e) if e.contains("-128") => Ok(false),
        Err(e) => Err(e),
    }
}

/// Service réseau (« Wi-Fi ») qui porte la route vers Internet : (nom, nom).
pub fn interface() -> Res<(String, String)> {
    let route = cmd("/sbin/route", &["-n", "get", "1.1.1.1"])?;
    let device = route.lines().find_map(|l| l.trim().strip_prefix("interface: ")).ok_or("Pas de connexion Internet")?;
    let order = cmd("/usr/sbin/networksetup", &["-listnetworkserviceorder"])?;
    let name = service(&order, device).ok_or(format!("Aucun service réseau pour {device} (VPN actif ?)"))?;
    Ok((name.clone(), name))
}

/// Le nom est sur la ligne qui précède « (Hardware Port: …, Device: en0) » ; « (*) » = service désactivé.
fn service(order: &str, device: &str) -> Option<String> {
    let suffix = format!("Device: {device})");
    let lines: Vec<&str> = order.lines().collect();
    let pair = lines.windows(2).find(|w| !w[0].starts_with("(*)") && w[1].ends_with(&suffix))?;
    Some(pair[0].split_once(") ")?.1.to_string())
}

/// DNS forcés ; vide = automatique. Sans DNS, networksetup rend une phrase, d'où le filtre.
pub fn current(service: &String) -> Res<String> {
    let out = cmd("/usr/sbin/networksetup", &["-getdnsservers", service])?;
    let ips: Vec<&str> = out.lines().filter(|l| l.parse::<IpAddr>().is_ok()).collect();
    Ok(ips.join(","))
}

pub fn apply(service: &String, on: bool) -> Res<()> {
    script(SET_DNS, &[service, &servers(on)]).map(|_| ())
}

#[cfg(test)]
mod tests {
    #[test]
    fn service_of_device() {
        let order = "An asterisk (*) denotes…\n(1) USB (LAN) 10\n(Hardware Port: USB, Device: en10)\n\n(*) Ancien\n(Hardware Port: Wi-Fi, Device: en1)\n\n(2) Wi-Fi\n(Hardware Port: Wi-Fi, Device: en1)\n";
        assert_eq!(super::service(order, "en1").unwrap(), "Wi-Fi");
        assert_eq!(super::service(order, "en10").unwrap(), "USB (LAN) 10");
        assert!(super::service(order, "utun3").is_none());
    }

    #[test]
    fn script_argument_starting_with_a_dash() {
        assert_eq!(super::script("return item 1 of argv", &["-Bureau : activé"]).unwrap(), "-Bureau : activé");
    }
}
