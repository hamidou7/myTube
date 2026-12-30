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
- Playlists lues en entier, « Suivant » passe à la piste suivante de la playlist. Une piste illisible est sautée automatiquement (arrêt après 3 échecs de suite).
- Volume, répétition et file d'attente retrouvés au lancement suivant (`session.json`, à côté des favoris).
- Raccourcis : `Espace` lecture / pause, `⌘`/`Ctrl` + `←` `→` piste précédente / suivante, `Tab` pour naviguer au clavier.
- Fermer la fenêtre la masque en arrière-plan ; seul **Quitter** arrête la lecture et `mpv`.

## Prérequis

- **macOS** : `brew install rust mpv yt-dlp`
- **Windows** : Rust (`rustup`), `mpv` et `yt-dlp` dans le `PATH` (ex. `scoop bucket add extras` puis `scoop install mpv yt-dlp`). Attention : `mpv.net` ne convient pas, il ne fournit pas `mpv.exe`.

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

Les tests d'intégration pilotent le vrai `mpv` : `mpv` et `yt-dlp` doivent être installés.

## En cas de problème

Le journal `mytube.log`, dans le même dossier que `favorites.json`, contient les erreurs de `mpv` et de `yt-dlp`. Un `favorites.json` illisible n'est jamais écrasé : il est renommé en `favorites.corrupt-….json`.

## Mettre à jour `yt-dlp` si YouTube bloque un flux

- macOS (Homebrew) : `brew upgrade yt-dlp`
- Windows : `yt-dlp -U`
