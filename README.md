# myTube

Lecteur radio YouTube en arrière-plan pour **macOS** et **Windows**, écrit en Rust.

## Fonctionnalités

- Lecture audio YouTube sans ouvrir le navigateur (vidéos, lives et playlists) via `mpv` + `yt-dlp`.
- Icône dans la barre de menu (macOS) / zone de notification (Windows) :
  - Afficher / masquer la fenêtre sans couper le son
  - Coller et lire directement un lien YouTube depuis le presse-papiers
  - Lecture / Pause, Suivant, Stop, Quitter
- Petite fenêtre native (`egui` / `eframe`) : champ de lien, titre en cours, barre de progression / seek, volume, mute, boucle, file d'attente.
- Contrôle natif par les touches média du clavier et les écouteurs/AirPods (`souvlaki`).
- Fermer la fenêtre la masque en arrière-plan ; seul **Quitter** arrête la lecture et `mpv`.

## Prérequis

- **macOS** : `brew install rust mpv yt-dlp`
- **Windows** : Rust (`rustup`), `mpv` et `yt-dlp` dans le `PATH` (ex. `winget install mpv.net yt-dlp.yt-dlp` ou `scoop install mpv yt-dlp`).

## Lancer en développement

```bash
cargo run
```

## Compiler en release (binaire optimisé)

```bash
cargo build --release
./target/release/mytube
```

## Tests

```bash
cargo test
```

## Mettre à jour `yt-dlp` si YouTube bloque un flux

- macOS (Homebrew) : `brew upgrade yt-dlp`
- Windows : `yt-dlp -U`
