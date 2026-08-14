pub mod backup;
pub mod compress;
pub mod crypto;
pub mod error;
pub mod format;
pub mod kdf;
pub mod progress;
pub mod secure;
pub mod stream;

use std::fs;
use std::path::{Path, PathBuf};

use sha2::{Digest, Sha256};

pub use error::VaultError;
pub use format::{scan_vault_files, ArchiveEntry, ArchiveIndex, Compression, VaultHeader};
pub use kdf::{
    derive_key, generate_password_verifier, generate_salt, verify_password_verifier, KEY_SIZE,
};
pub use progress::{NoopProgress, ProgressCallback};
pub use secure::SecuredString;

pub struct Encryptor {
    pub password: SecuredString,
    pub compression_level: u8,
    pub delete_source: bool,
    pub no_backup: bool,
    pub thread_count: usize,
    pub exclude_patterns: Vec<String>,
}

impl Encryptor {
    pub async fn encrypt_file(
        &self,
        input: &Path,
        output: &Path,
        progress: &dyn ProgressCallback,
    ) -> Result<(), VaultError> {
        if !input.exists() {
            return Err(VaultError::FileNotFound(input.to_path_buf()));
        }
        if !input.is_file() {
            return Err(VaultError::InvalidFormat(format!(
                "not a file: {}",
                input.display()
            )));
        }

        let compression = if self.compression_level > 0 {
            Compression::Zstd
        } else {
            Compression::None
        };

        let original_size = input.metadata()?.len();

        let mut hasher = Sha256::new();
        let mut f = fs::File::open(input)?;
        std::io::copy(&mut f, &mut hasher)?;
        let hash: [u8; 32] = hasher.finalize().into();

        let backup_path = if !self.no_backup {
            Some(backup::create_backup(input)?)
        } else {
            None
        };

        let salt = generate_salt();

        // BUG 修复：原实现试图在已有 tokio runtime 内部构建新的 current_thread runtime，
        // 会触发 panic "Cannot start a runtime from within a runtime"，
        // 导致加密阶段静默卡死、UI 永远 0%。
        // 改为直接 await（复用调用者的 tokio runtime）。
        let result = stream::stream_encrypt(
            input,
            output,
            self.password.as_bytes(),
            &salt,
            compression,
            self.compression_level,
            self.thread_count as u32,
            &hash,
            original_size,
            progress,
        )
        .await;

        match &result {
            Ok(_) => {
                if self.delete_source {
                    fs::remove_file(input)?;
                }
            }
            Err(e) => {
                progress.on_error(e);
                if let Some(ref bp) = backup_path {
                    if bp.exists() {
                        backup::restore_backup(bp, input)?;
                    }
                }
            }
        }

        result
    }

    pub async fn encrypt_directory(
        &self,
        input: &Path,
        output_dir: &Path,
        progress: &dyn ProgressCallback,
    ) -> Result<(), VaultError> {
        if !input.exists() || !input.is_dir() {
            return Err(VaultError::InvalidFormat(format!(
                "not a directory: {}",
                input.display()
            )));
        }

        let mut files = Vec::new();
        collect_files(input, input, &self.exclude_patterns, &mut files)?;

        if files.is_empty() {
            return Ok(());
        }

        let total_bytes: u64 = files.iter().map(|(_, _, s)| s).sum();
        progress.on_start(total_bytes, files.len() as u32);

        // BUG 修复：原来用 rayon par_iter 同步闭包调用 .encrypt_file()，
        // 每次都会 panic "Cannot start a runtime from within a runtime"。
        // 改为 futures::stream::iter + for_each_concurrent（限并发数 = thread_count）。
        use futures::stream::StreamExt;

        let concurrency = self.thread_count.max(1);
        let password_bytes = self.password.as_bytes().to_vec();
        let compression_level = self.compression_level;
        let no_backup = self.no_backup;

        let results: Vec<Result<(), VaultError>> = futures::stream::iter(files.iter().cloned())
            .map(|(rel_path, abs_path, _size)| {
                let rel_str = rel_path.to_string_lossy().into_owned();
                let output = output_dir.join(format!("{rel_str}.zst"));
                let abs = abs_path.clone();
                let pwd = password_bytes.clone();
                async move {
                    if let Some(parent) = output.parent() {
                        let _ = fs::create_dir_all(parent);
                    }
                    let file_progress = FileProgress {
                        _path: rel_str,
                    };
                    Encryptor {
                        password: SecuredString::from_bytes(pwd),
                        compression_level,
                        delete_source: false,
                        no_backup,
                        thread_count: 1,
                        exclude_patterns: Vec::new(),
                    }
                    .encrypt_file(&abs, &output, &file_progress)
                    .await
                }
            })
            .buffer_unordered(concurrency)
            .collect()
            .await;

        let mut errors = Vec::new();
        for result in &results {
            if let Err(e) = result {
                progress.on_error(e);
                errors.push(format!("{e}"));
            }
        }

        if !errors.is_empty() {
            return Err(VaultError::Encryption(format!(
                "{} file(s) failed: {}",
                errors.len(),
                errors.join("; ")
            )));
        }

        progress.on_complete();
        Ok(())
    }
}

pub struct Decryptor {
    pub password: SecuredString,
    pub output_dir: Option<PathBuf>,
    pub extract_patterns: Vec<String>,
    pub keep_encrypted: bool,
}

impl Decryptor {
    pub async fn decrypt_file(
        &self,
        input: &Path,
        output: &Path,
        progress: &dyn ProgressCallback,
    ) -> Result<(), VaultError> {
        if !input.exists() {
            return Err(VaultError::FileNotFound(input.to_path_buf()));
        }

        let mut f = fs::File::open(input)?;
        let header = format::read_header(&mut f)?;

        let key = derive_key(self.password.as_bytes(), &header.salt);

        if !verify_password_verifier(&key, &header.password_verifier) {
            return Err(VaultError::WrongPassword);
        }

        drop(f);

        // BUG 修复：复用调用者 tokio runtime（见 Encryptor::encrypt_file）
        let _result = stream::stream_decrypt(
            input,
            output,
            &key,
            header.compression,
            header.original_size,
            progress,
        )
        .await?;

        let mut hasher = Sha256::new();
        let mut out_f = fs::File::open(output)?;
        std::io::copy(&mut out_f, &mut hasher)?;
        let actual_hash: [u8; 32] = hasher.finalize().into();

        if actual_hash != header.original_hash {
            return Err(VaultError::IntegrityMismatch {
                expected: hex::encode(header.original_hash),
                actual: hex::encode(actual_hash),
            });
        }

        if !self.keep_encrypted {
            let _ = fs::remove_file(input);
        }

        Ok(())
    }
}

fn collect_files(
    base: &Path,
    current: &Path,
    exclude_patterns: &[String],
    files: &mut Vec<(PathBuf, PathBuf, u64)>,
) -> Result<(), VaultError> {
    for entry in fs::read_dir(current)? {
        let entry = entry?;
        let path = entry.path();
        let rel_path = path.strip_prefix(base).unwrap().to_path_buf();

        let rel_str = rel_path.to_string_lossy();
        if rel_str.contains(".bak") || rel_str.starts_with('.') {
            continue;
        }

        let should_exclude = exclude_patterns.iter().any(|pat| {
            glob::Pattern::new(pat)
                .map(|p| p.matches(&rel_str))
                .unwrap_or(false)
        });
        if should_exclude {
            continue;
        }

        if path.is_dir() {
            collect_files(base, &path, exclude_patterns, files)?;
        } else if path.is_file() {
            let size = entry.metadata()?.len();
            files.push((rel_path, path, size));
        }
    }
    Ok(())
}

struct FileProgress {
    _path: String,
}

impl ProgressCallback for FileProgress {
    fn on_start(&self, _total_bytes: u64, _file_count: u32) {}

    fn on_progress(&self, _bytes_processed: u64, _current_file: &str) {}

    fn on_file_complete(&self, _file_path: &str) {}

    fn on_complete(&self) {}

    fn on_error(&self, _error: &VaultError) {}
}
