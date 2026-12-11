<div align="center">

# Tetris in Rust

**Un Tetris complet écrit en Rust, jouable dans le terminal (TUI) et dans le navigateur (WebAssembly + PWA) avec classement en ligne.**

![Rust](https://img.shields.io/badge/Rust-2021-orange?logo=rust&logoColor=white)
![WebAssembly](https://img.shields.io/badge/WebAssembly-~29%20Ko-654FF0?logo=webassembly&logoColor=white)
![Ratatui](https://img.shields.io/badge/TUI-Ratatui%200.29-22d3ee)
![Axum](https://img.shields.io/badge/Serveur-Axum%200.8-c084fc)
![PWA](https://img.shields.io/badge/PWA-Hors%20ligne%20%26%20Tactile-4ade80)

</div>

---

## Aperçu

### Version Web & Mobile (WebAssembly + PWA)

<table>
  <tr>
    <td align="center" width="70%">
      <img src="docs/screenshots/web-desktop.png" alt="Tetris en Rust — Interface Web bureau" width="100%">
      <br>
      <sub><b>Bureau</b> — Rendu Canvas 2D HiDPI, pièce fantôme, réserve, aperçu 4 pièces et classement</sub>
    </td>
    <td align="center" width="30%">
      <img src="docs/screenshots/web-mobile.png" alt="Tetris en Rust — Interface Web mobile" width="100%">
      <br>
      <sub><b>Mobile</b> — Gestes tactiles directs (glisser, tapoter, balayer) et case Réserve cliquable</sub>
    </td>
  </tr>
</table>

### Version Terminal (TUI Ratatui)

<p align="center">
  <img src="docs/screenshots/terminal-tui.png" alt="Tetris en Rust — Interface Terminal Ratatui" width="680">
</p>

---

## Fonctionnalités

### Moteur de jeu partagé ([`src/game.rs`](src/game.rs))
Une seule logique Rust alimente aussi bien le binaire terminal que le module WebAssembly :
- **Règles modernes (*Tetris Guideline*)** : plateau 10×20 (+ 2 rangées cachées en haut), générateur de sac de 7 pièces (*7-bag*) via `xorshift64*`.
- **Rotations SRS** (*Super Rotation System*) avec tables de *wall kicks* dédiées pour la pièce `I` et les pièces `J/L/S/T/Z`.
- **Confort de jeu** : pièce fantôme, réserve (*Hold* utilisable une fois par pièce), *lock delay* de 0,5 s (jusqu'à 15 réinitialisations de mouvement au sol) et animation d'effacement des lignes.
- **Score & progression** : gravité progressive par niveau (toutes les 10 lignes), combos enchaînés et bonus **Back-to-Back Tetris (×1,5)**.

### Interface Terminal ([`src/main.rs`](src/main.rs), [`src/ui.rs`](src/ui.rs))
- Rendu 24 bits RGB avec [`ratatui`](https://ratatui.rs/) : blocs en relief, pièce fantôme translucide, panneaux **Réserve**, **Suivants** (4 pièces), **Partie** et **Touches**.
- Prise en charge des flèches directionnelles **et** des touches Vim (`h`/`j`/`k`/`l`).
- Sauvegarde automatique du record local dans `$XDG_DATA_HOME/tetris-rs/record` (ou `~/.local/share/tetris-rs/record`).

### Version Web & PWA ([`web/`](web/))
- **Zéro dépendance Rust côté WASM** : [`web/src/lib.rs`](web/src/lib.rs) compile la logique du jeu vers `tetris.wasm` (~29 Ko) et échange l'état via un tampon mémoire `u32` plat.
- **Contrôles réactifs** : répétition automatique DAS/ARR (150 ms / 35 ms), pause automatique lors du changement d'onglet, gestes tactiles directs sur le plateau (glisser pour déplacer/descendre, balayer vers le bas pour la chute, tapoter pour tourner, toucher **Réserve** pour échanger) avec retour haptique (`navigator.vibrate`).
- **Progressive Web App** : installable sur mobile/bureau et jouable hors ligne grâce au Service Worker ([`sw.js`](web/static/sw.js)), avec synchronisation automatique des scores en attente dès le retour de la connexion.

### Serveur & Classement ([`server/`](server/))
- Serveur HTTP statique + API REST léger en Rust ([`axum`](https://github.com/tokio-rs/axum), `tokio`, `tower-http`), compilable en binaire statique `musl` pour un conteneur `alpine:3`.
- **Classement Top 50 sans mot de passe** : un pseudo (2 à 16 caractères) est réservé contre un jeton aléatoire conservé dans le navigateur.
- Vérification de plausibilité des scores, comparaison des jetons en temps constant, limitation de débit (*rate limiting*) et persistance atomique dans un fichier JSON.

---

## Architecture du projet

```text
tetris-rs/
├── Cargo.toml                 # Crate principal (version terminal)
├── src/
│   ├── main.rs                # Boucle d'événements terminal, entrées et record local
│   ├── game.rs                # Moteur de jeu partagé (SRS, 7-bag, gravité, score)
│   └── ui.rs                  # Rendu TUI avec ratatui
├── web/
│   ├── Cargo.toml             # Crate autonome compilé en cdylib (wasm32)
│   ├── src/lib.rs             # Pont FFI WebAssembly vers src/game.rs
│   ├── static/                # Interface HTML/CSS/JS, PWA (manifest, sw.js, icônes)
│   ├── tools/make_icons.py    # Générateur d'icônes PNG sans dépendance externe
│   ├── build.sh               # Compile le WASM et le serveur statique musl
│   └── docker-compose.yml     # Déploiement conteneurisé (Alpine + serveur Rust)
├── server/
│   ├── Cargo.toml             # Serveur de fichiers statiques + API du classement
│   └── src/main.rs            # Routes Axum, validation et persistance JSON
└── docs/screenshots/          # Captures d'écran du projet
```

---

## Installation et lancement

### Prérequis
- [Rust & Cargo](https://rustup.rs/) (édition 2021)
- Pour la version Web et le serveur statique :
  ```bash
  rustup target add wasm32-unknown-unknown x86_64-unknown-linux-musl
  ```
- *(Optionnel)* Docker & Docker Compose pour le déploiement du serveur web.

### 1. Jouer dans le terminal

```bash
cargo run --release
```

> **Astuce :** le terminal doit mesurer au moins **58 × 22** caractères et prendre en charge les couleurs 24 bits (*TrueColor*).

### 2. Compiler et lancer la version Web + Classement

Le script [`web/build.sh`](web/build.sh) compile le moteur WebAssembly (`web/dist/tetris.wasm`) et le serveur statique (`web/bin/tetris-server`) :

```bash
./web/build.sh
```

#### Avec Docker Compose (recommandé en production)

```bash
cd web
docker compose up -d
```

Le jeu est ensuite accessible sur **http://localhost:5580**. Les scores sont persistés dans `web/data/leaderboard.json`.

#### En local sans Docker

```bash
STATIC_DIR=web/dist DATA_DIR=web/data HOST=127.0.0.1 PORT=8080 ./web/bin/tetris-server
```

Variables d'environnement supportées par `tetris-server` :

| Variable | Valeur par défaut | Description |
| --- | --- | --- |
| `HOST` | `0.0.0.0` | Adresse d'écoute |
| `PORT` | `8080` | Port HTTP |
| `STATIC_DIR` | `dist` | Dossier des fichiers web compilés |
| `DATA_DIR` | `data` | Dossier contenant `leaderboard.json` |

---

## Contrôles

| Action | Terminal (TUI) | Web (Clavier) | Mobile (Tactile) |
| --- | --- | --- | --- |
| Déplacer gauche / droite | `←` `→` ou `H` `L` | `←` `→` | Glisser `←` / `→` sur le plateau |
| Rotation horaire (↻) | `↑`, `X` ou `K` | `↑` ou `X` | Tapoter le plateau |
| Rotation anti-horaire (↺) | `Z` ou `W` | `Z` ou `W` | Balayer `↑` sur le plateau |
| Descente douce (*Soft drop*) | `↓` ou `J` | `↓` | Glisser doucement `↓` |
| Chute instantanée (*Hard drop*) | `Espace` | `Espace` | Balayer rapidement `↓` |
| Réserve (*Hold*) | `C` | `C`, `Shift` ou clic sur **Réserve** | Tapoter la case **Réserve** |
| Pause / Reprendre | `P` | `P` ou `Échap` | Bouton `⏸` en haut à droite |
| Rejouer (après fin de partie) | `R` | `R` ou `Entrée` | Bouton **Rejouer** |
| Quitter | `Q`, `Échap` ou `Ctrl+C` | — | — |

---

## Système de score

Le niveau augmente automatiquement **toutes les 10 lignes** effacées.

| Action | Points |
| --- | --- |
| **Descente douce** (*Soft drop*) | `1` point par case |
| **Chute instantanée** (*Hard drop*) | `2` points par case |
| **Simple** (1 ligne) | `100 × niveau` |
| **Double** (2 lignes) | `300 × niveau` |
| **Triple** (3 lignes) | `500 × niveau` |
| **Tetris** (4 lignes) | `800 × niveau` |
| **Back-to-Back Tetris** | `× 1,5` (`1200 × niveau`) |
| **Combo** (effacements consécutifs) | `+ 50 × combo × niveau` |

---

## API du classement

Le serveur [`server/src/main.rs`](server/src/main.rs) expose trois endpoints JSON :

- `GET /api/leaderboard` — Renvoie le Top 50 (`entries`) ainsi que le nombre total de joueurs classés (`players`).
- `POST /api/register` — Réserve un pseudo (`{ "name": "Pseudo" }`) et retourne `{ "name", "token" }`.
- `POST /api/scores` — Enregistre un score (`{ "name", "token", "score", "lines", "level" }`) et retourne le rang courant `{ "rank", "best", "improved" }`.

---

## Tests

Le moteur de jeu, le rendu terminal et le serveur de classement disposent de tests unitaires :

```bash
# Tests du moteur de jeu et de l'interface terminal (15 tests)
cargo test

# Tests du serveur et du classement (6 tests)
cargo test --manifest-path server/Cargo.toml
```
