use tokio::fs::File;
use tokio::io::{AsyncReadExt, AsyncWriteExt, BufReader};

use crate::compress;
use crate::crypto::{decrypt_chunk, encrypt_chunk};
use crate::error::VaultError;
use crate::format as fmt;
use crate::kdf::{derive_key, KEY_SIZE};
use crate::progress::ProgressCallback;

pub async fn stream_encrypt(
    input_path: &std::path::Path,
    output_path: &std::path::Path,
    password: &[u8],
    salt: &[u8; 16],
    compression: fmt::Compression,
    compression_level: u8,
    compression_threads: u32,
    original_hash: &[u8; 32],
    original_size: u64,
    progress: &dyn ProgressCallback,
) -> Result<(), VaultError> {
    let key = derive_key(password, salt);

    let input = File::open(input_path).await?;
    let metadata = input.metadata().await?;
    let file_size = metadata.len();
    progress.on_start(file_size, 1);

    let mut reader = BufReader::with_capacity(fmt::CHUNK_SIZE, input);

    let tmp_path = output_path.with_extension("tmp");
    let mut writer = File::create(&tmp_path).await?;

    let header = fmt::VaultHeader {
        version: 1,
        algorithm: fmt::Algorithm::Aes256Gcm,
        compression,
        salt: *salt,
        password_verifier: crate::kdf::generate_password_verifier(&key),
        original_hash: *original_hash,
        original_size,
    };
    let mut header_buf = Vec::with_capacity(fmt::HEADER_SIZE);
    fmt::write_header(&mut header_buf, &header)?;
    writer.write_all(&header_buf).await?;

    let mut processed = 0u64;
    let mut buf = vec![0u8; fmt::CHUNK_SIZE];

    loop {
        let n = reader.read(&mut buf).await?;
        if n == 0 {
            break;
        }

        let chunk = &buf[..n];

        let data = match compression {
            fmt::Compression::Zstd => compress::compress(chunk, compression_level, compression_threads)?,
            fmt::Compression::None => chunk.to_vec(),
        };

        let encrypted = encrypt_chunk(&key, &data)?;

        let size_prefix = (encrypted.len() as u32).to_le_bytes();
        writer.write_all(&size_prefix).await?;
        writer.write_all(&encrypted).await?;

        processed += n as u64;
        progress.on_progress(processed, &input_path.to_string_lossy());
    }

    writer.flush().await?;
    drop(writer);

    tokio::fs::rename(&tmp_path, output_path).await?;

    progress.on_file_complete(&input_path.to_string_lossy());
    progress.on_complete();

    Ok(())
}

pub async fn stream_decrypt(
    input_path: &std::path::Path,
    output_path: &std::path::Path,
    key: &[u8; KEY_SIZE],
    compression: fmt::Compression,
    _original_size: u64,
    progress: &dyn ProgressCallback,
) -> Result<(), VaultError> {
    let mut input = File::open(input_path).await?;
    let metadata = input.metadata().await?;
    let file_size = metadata.len();
    progress.on_start(file_size, 1);

    let mut header_buf = vec![0u8; fmt::HEADER_SIZE];
    input.read_exact(&mut header_buf).await?;

    let mut reader = BufReader::with_capacity(fmt::CHUNK_SIZE, input);

    let tmp_path = output_path.with_extension("tmp");
    let mut writer = File::create(&tmp_path).await?;

    let mut processed = 0u64;

    loop {
        let mut size_buf = [0u8; 4];
        match reader.read_exact(&mut size_buf).await {
            Ok(_) => {}
            Err(e) if e.kind() == std::io::ErrorKind::UnexpectedEof => break,
            Err(e) => return Err(VaultError::Io(e)),
        }
        let chunk_size = u32::from_le_bytes(size_buf) as usize;
        // 防御：单个 chunk 解密后大小不能超过 CHUNK_SIZE 的 2 倍（zstd 极端压缩比 ~2x）
        // 防止恶意/损坏文件触发 GB 级内存分配
        if chunk_size > fmt::CHUNK_SIZE * 2 + 4096 {
            return Err(VaultError::Compression(format!(
                "chunk size {} 超过安全上限 {}（文件损坏？）",
                chunk_size,
                fmt::CHUNK_SIZE * 2 + 4096
            )));
        }

        let mut encrypted = vec![0u8; chunk_size];
        reader.read_exact(&mut encrypted).await?;

        let decrypted = decrypt_chunk(key, &encrypted)?;

        let data = match compression {
            fmt::Compression::Zstd => compress::decompress(&decrypted)?,
            fmt::Compression::None => decrypted,
        };

        writer.write_all(&data).await?;
        processed += data.len() as u64;
        progress.on_progress(processed, &input_path.to_string_lossy());
    }

    writer.flush().await?;
    drop(writer);

    tokio::fs::rename(&tmp_path, output_path).await?;

    progress.on_file_complete(&input_path.to_string_lossy());
    progress.on_complete();

    Ok(())
}
