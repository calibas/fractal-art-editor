//! The Fractal File Converter's tables (docs/projects/fractal-file-converter.md):
//! every shipped variation's names, aliases, parameters and `.flame` unit
//! conversions, without shaders (`fae::curated::converter_table`). The
//! converter vendors the file; regenerate it with each release of this app.
//!
//! ```text
//! cargo run --release --bin export_converter_tables -- [OUT_DIR]
//! ```
//!
//! Writes `OUT_DIR/variations.json`, `output/converter/` by default
//! (gitignored); point it at the converter's `vendor/` to update its copy.

fn main() {
    let dir = std::path::PathBuf::from(std::env::args().nth(1).unwrap_or_else(|| "output/converter".to_string()));
    if let Err(e) = std::fs::create_dir_all(&dir) {
        eprintln!("Error: cannot create `{}`: {e}", dir.display());
        std::process::exit(1);
    }
    let table = fae::curated::converter_table();
    let path = dir.join("variations.json");
    let mut json = serde_json::to_string_pretty(&table).expect("serialize the table");
    json.push('\n');
    if let Err(e) = std::fs::write(&path, &json) {
        eprintln!("Error: cannot write `{}`: {e}", path.display());
        std::process::exit(1);
    }
    eprintln!("Wrote {} -- {} variations, {:.0} KB", path.display(), table["count"], json.len() as f64 / 1e3);
}
