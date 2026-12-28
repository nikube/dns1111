//! Affiche l'état du DNS 1.1.1.1 et propose de l'activer ou de le désactiver.
//! `dns1111 on|off` applique directement (droits admin requis sous Windows et macOS).
#![cfg_attr(not(test), windows_subsystem = "windows")]

#[cfg_attr(windows, path = "windows.rs")]
#[cfg_attr(target_os = "macos", path = "macos.rs")]
#[cfg_attr(target_os = "linux", path = "linux.rs")]
mod platform;

type Res<T> = Result<T, String>;

const V4: &str = "1.1.1.1,1.0.0.1";
const V6: &str = "2606:4700:4700::1111,2606:4700:4700::1001";

/// Lance une commande système et rend sa sortie, ou son message d'erreur.
#[cfg(unix)]
fn cmd(program: &str, args: &[&str]) -> Res<String> {
    let out = std::process::Command::new(program)
        .args(args)
        .env("LC_ALL", "C.UTF-8")
        .output()
        .map_err(|e| format!("{program} : {e}"))?;
    if out.status.success() {
        return Ok(String::from_utf8_lossy(&out.stdout).trim().to_string());
    }
    // networksetup écrit ses erreurs sur stdout.
    let text = if out.stderr.is_empty() { out.stdout } else { out.stderr };
    Err(format!("{program} : {}", String::from_utf8_lossy(&text).trim()))
}

/// Windows : le réglage du profil réseau (Paramètres, par Wi-Fi) prime sur celui de la carte.
#[cfg(any(windows, test))]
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

fn run() -> Res<()> {
    let arg = std::env::args().nth(1);
    let on = match arg.as_deref() {
        None => None,
        Some("on") => Some(true),
        Some("off") => Some(false),
        Some(_) => return Err("Usage : dns1111 [on|off]".into()),
    };
    let (name, id) = platform::interface()?;
    if let Some(on) = on {
        platform::apply(&id, on)?;
        let text = describe(&name, &platform::current(&id)?);
        if cfg!(windows) { platform::info(&text) } else { println!("{text}") }
        return Ok(());
    }

    let servers = platform::current(&id)?;
    let on = !is_on(&servers);
    let question = if on { "Activer ?" } else { "Désactiver ?" };
    if platform::ask(&format!("{}\n\n{question}", describe(&name, &servers))) && platform::change(&id, on)? {
        platform::info(&describe(&name, &platform::current(&id)?));
    }
    Ok(())
}

fn main() {
    if let Err(e) = run() {
        if cfg!(unix) && std::env::args().len() > 1 { eprintln!("{e}") } else { platform::error(&e) }
        std::process::exit(1);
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

    /// Lancé en CI sur les trois OS : `cargo test -- --ignored --test-threads=1`.
    #[test]
    #[ignore = "modifie le DNS de la machine (admin)"]
    fn live_on_off() {
        let (name, id) = platform::interface().unwrap();
        for on in [true, false] {
            platform::apply(&id, on).unwrap();
            let servers = platform::current(&id).unwrap();
            println!("{}", describe(&name, &servers));
            assert_eq!(is_on(&servers), on);
        }
    }
}
