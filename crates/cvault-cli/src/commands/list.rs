use std::fs;
use std::path::Path;

use console::style;
use crypto_core::format;

pub fn run(input: &str, password: Option<&str>) {
    let input_path = Path::new(input);

    if !input_path.exists() {
        eprintln!("{} File not found: {input}", style("Error:").red());
        return;
    }

    match fs::File::open(input_path) {
        Ok(mut f) => match format::read_header(&mut f) {
            Ok(header) => {
                println!("CryptoVault Archive: {}", input_path.display());
                println!("  Version:     {}", header.version);
                println!("  Algorithm:   AES-256-GCM");
                println!(
                    "  Compression: {}",
                    match header.compression {
                        format::Compression::None => "None",
                        format::Compression::Zstd => "ZSTD",
                    }
                );
                println!("  Original size: {} bytes", header.original_size);
                println!("  Hash: {}", hex::encode(header.original_hash));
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
