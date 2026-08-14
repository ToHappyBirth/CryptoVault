use std::path::Path;

use console::style;
use crypto_core::backup;

pub fn run(path: &str) {
    let dir = Path::new(path);

    if !dir.exists() {
        eprintln!("{} Directory not found: {path}", style("Error:").red());
        return;
    }

    let backups = backup::scan_backups(dir);

    if backups.is_empty() {
        println!("{} No backup files found in {}", style("Info:").cyan(), dir.display());
        return;
    }

    println!("Found {} backup file(s):", backups.len());
    for b in &backups {
        let metadata = std::fs::metadata(b).ok();
        let size = metadata.map(|m| m.len()).unwrap_or(0);
        let _ = println!("  {} ({} bytes)", b.display(), size);
    }

    println!("\nRestore with: mv <backup_file> <original_file>");
}
