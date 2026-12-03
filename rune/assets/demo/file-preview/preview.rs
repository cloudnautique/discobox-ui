use std::path::Path;

/// Describes a file without opening it for writing.
fn describe(path: &Path) -> std::io::Result<String> {
    let bytes = path.metadata()?.len();
    let name = path.file_name().and_then(|name| name.to_str());
    Ok(format!("{} ({bytes} bytes)", name.unwrap_or("Untitled")))
}

fn main() -> std::io::Result<()> {
    let file = Path::new("Preview.md");
    println!("{}", describe(file)?);
    Ok(())
}
