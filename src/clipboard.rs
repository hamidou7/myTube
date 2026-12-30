pub fn read_text() -> Result<String, String> {
    let mut clipboard = arboard::Clipboard::new()
        .map_err(|e| format!("Impossible d'accéder au presse-papiers : {e}"))?;
    clipboard
        .get_text()
        .map_err(|_| "Le presse-papiers ne contient pas de texte.".to_owned())
}
