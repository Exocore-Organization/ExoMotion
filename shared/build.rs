use std::env;
use std::error::Error;
use std::fs;
use std::path::PathBuf;

fn main() -> Result<(), Box<dyn Error>> {
    let manifest_dir =
        PathBuf::from(env::var_os("CARGO_MANIFEST_DIR").ok_or("missing manifest dir")?);
    let effects_dir = manifest_dir.join("assets/effects");
    let index_path = effects_dir.join("index.json");
    println!("cargo:rerun-if-changed={}", index_path.display());

    let keys: Vec<String> = serde_json::from_slice(&fs::read(&index_path)?)?;
    let mut generated = String::from("pub const BUNDLED_EFFECTS: &[(&str, &str)] = &[\n");
    let mut aliases = String::from("pub fn resolve_key(id: &str) -> &str { match id {\n");
    for key in keys {
        if key.contains('/') || key.contains("..") {
            return Err(format!("unsafe effect key in bundled catalog: {key}").into());
        }
        let path = effects_dir.join(format!("{key}.json"));
        println!("cargo:rerun-if-changed={}", path.display());
        if !path.is_file() {
            return Err(format!("missing bundled effect definition: {}", path.display()).into());
        }
        let def: serde_json::Value = serde_json::from_slice(&fs::read(&path)?)?;
        if def["id"] != key {
            return Err(format!("catalog ID mismatch for {key}").into());
        }
        if let Some(id) = def["canonical"].as_str() {
            aliases.push_str(&format!("{id:?} => {key:?},\n"));
        }
        generated.push_str(&format!(
            "    ({key:?}, include_str!({:?})),\n",
            path.to_string_lossy()
        ));
    }
    generated.push_str("];\n");

    generated.push_str(&aliases);
    generated.push_str("_ => id.strip_prefix(\"absent.\").unwrap_or(id), } }\n");
    let output = PathBuf::from(env::var_os("OUT_DIR").ok_or("missing OUT_DIR")?)
        .join("effect_catalog_data.rs");
    fs::write(output, generated)?;
    Ok(())
}
