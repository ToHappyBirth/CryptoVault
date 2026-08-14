use std::path::Path;

use console::style;
use crypto_core::{Encryptor, SecuredString, progress::NoopProgress};

use crate::ui::{confirm_action, confirm_delete_source, prompt_password, CliProgress};
use crate::Cli;

pub async fn run(cli: &Cli, input: &str, output: Option<&str>, delete_source: bool, no_backup: bool, compression: u8, exclude: &[String], password: Option<&str>, yes: bool) {
    let input_path = Path::new(input);

    if !input_path.exists() {
        eprintln!("{} File not found: {input}", style("Error:").red());
        return;
    }

    let password = match password {
        Some(p) => {
            eprintln!("{}", style("Warning: Providing password on command line is insecure.").yellow());
            SecuredString::from(p)
        }
        None => match prompt_password(true) {
            Some(p) => p,
            None => return,
        },
    };

    if delete_source && !yes {
        if !confirm_delete_source() {
            eprintln!("{} Deletion cancelled.", style("Info:").cyan());
            return;
        }
    }

    let encryptor = Encryptor {
        password,
        compression_level: compression,
        delete_source,
        no_backup,
        thread_count: cli.threads,
        exclude_patterns: exclude.to_vec(),
    };

    let progress = CliProgress::new();

    if input_path.is_dir() {
        let output_dir = match output {
            Some(o) => Path::new(o).to_path_buf(),
            None => input_path.with_extension("cvault_encrypted"),
        };
        std::fs::create_dir_all(&output_dir).ok();

        let files: Vec<_> = walk_collect(input_path, exclude);
        if !yes && files.len() > 1 {
            let _ = eprintln!("{} {} file(s) will be encrypted:", style("Info:").cyan(), files.len());
            for f in &files {
                let _ = eprintln!("  - {}", f.display());
            }
            if !confirm_action("Proceed with encryption?") {
                eprintln!("{} Cancelled.", style("Info:").cyan());
                return;
            }
        }

        match encryptor.encrypt_directory(input_path, &output_dir, &progress) {
            Ok(()) => {}
            Err(e) => {
                eprintln!("{} Encryption failed: {e}", style("Error:").red());
            }
        }
    } else {
        let output_path = match output {
            Some(o) => Path::new(o).to_path_buf(),
            None => {
                let mut p = input_path.to_path_buf();
                p.set_extension("cvault");
                p
            }
        };

        match encryptor.encrypt_file(input_path, &output_path, &progress).await {
            Ok(()) => {
                let size = output_path.metadata().map(|m| m.len()).unwrap_or(0);
                let _ = eprintln!(
                    "{} Encrypted: {} -> {} ({} bytes)",
                    style("✓").green(),
                    input_path.display(),
                    output_path.display(),
                    size
                );
            }
            Err(e) => {
                eprintln!("{} Encryption failed: {e}", style("Error:").red());
            }
        }
    }
}

fn walk_collect(dir: &Path, exclude: &[String]) -> Vec<std::path::PathBuf> {
    let mut files = Vec::new();
    if let Ok(entries) = std::fs::read_dir(dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                files.extend(walk_collect(&path, exclude));
            } else if path.is_file() {
                let rel = path.strip_prefix(dir).unwrap_or(&path);
                let rel_str = rel.to_string_lossy();
                if rel_str.contains(".bak") {
                    continue;
                }
                let should_exclude = exclude.iter().any(|pat| {
                    glob::Pattern::new(pat).map(|p| p.matches(&rel_str)).unwrap_or(false)
                });
                if !should_exclude {
                    files.push(path);
                }
            }
        }
    }
    files
}
