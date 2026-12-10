// Embarque le manifeste Windows: l'exe demande l'élévation administrateur (UAC) au lancement.
fn main() {
    if std::env::var("CARGO_CFG_WINDOWS").is_ok() {
        embed_resource::compile("optirust.rc", embed_resource::NONE)
            .manifest_required()
            .unwrap();
    }
}
