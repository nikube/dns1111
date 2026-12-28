# dns1111

Mini app qui active le DNS 1.1.1.1 (Cloudflare) ou le désactive, c'est-à-dire revient au DNS automatique.
On la lance, elle affiche l'état et demande quoi faire. En ligne de commande : `dns1111 on` ou `dns1111 off`.

| OS | Fichier | Portée du réglage |
|---|---|---|
| Windows 10 2004+ / 11 | `dns1111-windows-x64.exe` | carte réseau active, tous réseaux |
| macOS 11+ | `dns1111-macos-universal.zip` | service réseau actif (Wi-Fi, Ethernet) |
| Linux avec NetworkManager | `dns1111-linux-x64.tar.gz` | connexion active seulement |

## Installation

- **Windows** : double-clic. L'exe n'est pas signé : SmartScreen peut demander confirmation.
- **macOS** : dézipper, ouvrir l'app. Elle n'est pas notarisée : au premier lancement, l'autoriser dans
  Réglages Système > Confidentialité et sécurité.
- **Linux** : les fenêtres passent par `zenity` ; dans un terminal, il n'est pas nécessaire.

  ```sh
  tar xzf dns1111-linux-x64.tar.gz
  install -D dns1111 ~/.local/bin/dns1111
  install -Dm644 dns1111.desktop ~/.local/share/applications/dns1111.desktop
  ```

## Release

Monter `version` dans `Cargo.toml`, avancer `main` depuis `dev`, puis pousser un tag `vX.Y.Z` sur `main` :
GitHub Actions teste, compile et publie les trois fichiers.

Les tests `--ignored` modifient le DNS de la machine ; la CI les lance sur les trois OS.
