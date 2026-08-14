use std::path::Path;

use console::style;
use crypto_core::{Decryptor, SecuredString};

use crate::ui::{prompt_password, CliProgress};

pub async fn run(input: &str, output: Option<&str>, extract: &[String], keep_encrypted: bool, password: Option<&str>, _yes: bool) {
    let input_path = Path::new(input);

    if !input_path.exists() {
        eprintln!("{} File not found: {input}", style("Error:").red());
        return;
    }

    let password = match password {
        Some(p) => SecuredString::from(p),
        None => match prompt_password(false) {
            Some(p) => p,
            None => return,
        },
    };

    let output_path = match output {
        Some(o) => Path::new(o).to_path_buf(),
        None => {
            let stem = input_path.file_stem().unwrap_or_default();
            input_path.with_file_name(stem)
        },
    };

    let decryptor = Decryptor {
        password,
        output_dir: output_path.parent().map(|p| p.to_path_buf()),
        extract_patterns: extract.to_vec(),
        keep_encrypted,
    };

    let progress = CliProgress::new();

    match decryptor.decrypt_file(input_path, &output_path, &progress).await {
        Ok(()) => {
            let _ = eprintln!(
                "{} Decrypted: {} -> {}",
                style("✓").green(),
                input_path.display(),
                output_path.display()
            );
        }
        Err(e) => {
            eprintln!("{} Decryption failed: {e}", style("Error:").red());
        }
    }
}
