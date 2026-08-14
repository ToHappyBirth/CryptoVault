use std::fs;
use std::path::Path;

use console::style;
use crypto_core::format;

pub fn run(input: &str) {
    let input_path = Path::new(input);

    if !input_path.exists() {
        eprintln!("{} File not found: {input}", style("Error:").red());
        return;
    }

    match fs::File::open(input_path) {
        Ok(mut f) => match format::read_header(&mut f) {
            Ok(header) => {
                let _ = println!(
                    "{} File format is valid.",
                    style("✓").green()
                );
                let _ = println!("  Magic:      CVAULT");
                let _ = println!("  Version:    {}", header.version);
                let _ = println!("  Algorithm:  AES-256-GCM");
                let _ = println!("  Size:       {} bytes", header.original_size);
            }
            Err(e) => {
                eprintln!("{} {e}", style("Error:").red());
            }
        },
        Err(e) => {
            eprintln!("{} Cannot open file: {e}", style("Error:").red());
        }
    }
}
