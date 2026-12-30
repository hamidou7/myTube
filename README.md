# myTube

Lecteur radio YouTube en arrière-plan pour **macOS** et **Windows**, écrit en Rust.

## Fonctionnalités

- Lecture audio YouTube sans ouvrir le navigateur (vidéos, lives et playlists) via `mpv` + `yt-dlp`.
- Icône dans la barre de menu (macOS) / zone de notification (Windows) :
  - Afficher / masquer la fenêtre sans couper le son
  - Coller et lire directement un lien YouTube depuis le presse-papiers
  - Lecture / Pause, Suivant, Stop, Quitter
- Petite fenêtre native (`egui` / `eframe`) : champ de lien, titre en cours, barre de progression / seek, volume, mute, boucle, file d'attente.
- **Favoris / stations radio sauvegardés** : sauvegarde locale en JSON (`~/Library/Application Support/myTube/favorites.json` sur macOS, `%APPDATA%\myTube\favorites.json` sur Windows) et lancement en 1 clic.
- Contrôle natif par les touches média du clavier et les écouteurs/AirPods (`souvlaki`).
- Fermer la fenêtre la masque en arrière-plan ; seul **Quitter** arrête la lecture et `mpv`.

## Prérequis

- **macOS** : `brew install rust mpv yt-dlp`
- **Windows** : Rust (`rustup`), `mpv` et `yt-dlp` dans le `PATH` (ex. `winget install mpv.net yt-dlp.yt-dlp` ou `scoop install mpv yt-dlp`).

## Lancer en développement

```bash
cargo run
```

## Installer `myTube.app` dans `/Applications` (macOS)

```bash
./scripts/package_macos.sh --install
```

Tu peux ensuite lancer **myTube** directement depuis Spotlight, le Launchpad ou le Dock.

## Releases automatiques (macOS + Windows)

Les workflows GitHub Actions dans `.github/workflows/` vérifient les tests et `clippy` sur macOS et Windows à chaque push sur `main`. Pour publier une release avec les binaires macOS et Windows :

```bash
git tag v0.1.0
git push origin v0.1.0
```

## Tests

```bash
cargo test
```

## Mettre à jour `yt-dlp` si YouTube bloque un flux

- macOS (Homebrew) : `brew upgrade yt-dlp`
- Windows : `yt-dlp -U`
