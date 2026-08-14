use std::io::{Read, Write};

use crate::error::VaultError;

pub const MAGIC: &[u8; 6] = b"CVAULT";
pub const HEADER_SIZE: usize = 98;
pub const CHUNK_SIZE: usize = 1024 * 1024;

#[repr(u8)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Algorithm {
    Aes256Gcm = 0x01,
}

impl Algorithm {
    pub fn from_u8(v: u8) -> Result<Self, VaultError> {
        match v {
            0x01 => Ok(Algorithm::Aes256Gcm),
            _ => Err(VaultError::InvalidFormat(format!(
                "unknown algorithm: {v:#04x}"
            ))),
        }
    }
}

#[repr(u8)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Compression {
    None = 0x00,
    Zstd = 0x01,
}

impl Compression {
    pub fn from_u8(v: u8) -> Result<Self, VaultError> {
        match v {
            0x00 => Ok(Compression::None),
            0x01 => Ok(Compression::Zstd),
            _ => Err(VaultError::InvalidFormat(format!(
                "unknown compression: {v:#04x}"
            ))),
        }
    }
}

#[derive(Debug, Clone)]
pub struct VaultHeader {
    pub version: u16,
    pub algorithm: Algorithm,
    pub compression: Compression,
    pub salt: [u8; 16],
    pub password_verifier: [u8; 32],
    pub original_hash: [u8; 32],
    pub original_size: u64,
}

#[derive(Debug, Clone)]
pub struct ArchiveEntry {
    pub path: String,
    pub original_size: u64,
    pub encrypted_offset: u64,
    pub encrypted_size: u64,
    pub hash: [u8; 32],
}

#[derive(Debug, Clone)]
pub struct ArchiveIndex {
    pub entries: Vec<ArchiveEntry>,
}

pub fn write_header<W: Write>(writer: &mut W, header: &VaultHeader) -> Result<(), VaultError> {
    writer.write_all(MAGIC.as_slice())?;
    writer.write_all(&header.version.to_le_bytes())?;
    writer.write_all(&[header.algorithm as u8])?;
    writer.write_all(&[header.compression as u8])?;
    writer.write_all(&header.salt)?;
    writer.write_all(&header.password_verifier)?;
    writer.write_all(&header.original_hash)?;
    writer.write_all(&header.original_size.to_le_bytes())?;
    Ok(())
}

pub fn read_header<R: Read>(reader: &mut R) -> Result<VaultHeader, VaultError> {
    let mut magic = [0u8; 6];
    reader.read_exact(&mut magic)?;
    if &magic != MAGIC {
        return Err(VaultError::InvalidFormat(
            "invalid magic number, not a CryptoVault file".into(),
        ));
    }

    let mut version_buf = [0u8; 2];
    reader.read_exact(&mut version_buf)?;
    let version = u16::from_le_bytes(version_buf);
    if version != 1 {
        return Err(VaultError::UnsupportedVersion(version));
    }

    let mut algo_buf = [0u8; 1];
    reader.read_exact(&mut algo_buf)?;
    let algorithm = Algorithm::from_u8(algo_buf[0])?;

    let mut comp_buf = [0u8; 1];
    reader.read_exact(&mut comp_buf)?;
    let compression = Compression::from_u8(comp_buf[0])?;

    let mut salt = [0u8; 16];
    reader.read_exact(&mut salt)?;

    let mut password_verifier = [0u8; 32];
    reader.read_exact(&mut password_verifier)?;

    let mut original_hash = [0u8; 32];
    reader.read_exact(&mut original_hash)?;

    let mut size_buf = [0u8; 8];
    reader.read_exact(&mut size_buf)?;
    let original_size = u64::from_le_bytes(size_buf);

    Ok(VaultHeader {
        version,
        algorithm,
        compression,
        salt,
        password_verifier,
        original_hash,
        original_size,
    })
}

pub fn is_vault_file(path: &std::path::Path) -> bool {
    if path.extension().map_or(false, |e| e == "zst") {
        if let Ok(mut f) = std::fs::File::open(path) {
            let mut magic = [0u8; 6];
            if f.read_exact(&mut magic).is_ok() {
                return &magic == MAGIC;
            }
        }
    }
    false
}

pub fn scan_vault_files(dir: &std::path::Path, recursive: bool) -> Vec<std::path::PathBuf> {
    let mut result = Vec::new();
    if let Ok(entries) = std::fs::read_dir(dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() && recursive {
                result.extend(scan_vault_files(&path, recursive));
            } else if path.is_file() && is_vault_file(&path) {
                result.push(path);
            }
        }
    }
    result
}

/// 把目录（含子目录）打包为 tar 流，写入 `out`。
///
/// tar 内每个文件以 `src_dir_name/<relative_path>` 形式存档，根目录条目由 caller 添加。
/// `progress` 在每个文件写入 tar 时被调用，参数为已写入的字节总数。
pub fn tar_directory(
    src_dir: &std::path::Path,
    src_dir_name: &str,
    out: &mut dyn Write,
    mut progress: Option<&mut dyn FnMut(u64)>,
) -> Result<u64, VaultError> {
    use std::fs;
    let mut builder = tar::Builder::new(out);
    let base = src_dir;
    let mut written: u64 = 0;
    fn visit(
        builder: &mut tar::Builder<&mut dyn Write>,
        dir: &std::path::Path,
        rel_prefix: &str,
        written: &mut u64,
        progress: &mut Option<&mut dyn FnMut(u64)>,
    ) -> Result<(), VaultError> {
        for entry in fs::read_dir(dir).map_err(|e| VaultError::IoWithPath {
            path: dir.to_path_buf(),
            source: e,
        })? {
            let entry = entry.map_err(VaultError::Io)?;
            let path = entry.path();
            let file_name = entry.file_name().to_string_lossy().into_owned();
            let rel = if rel_prefix.is_empty() {
                file_name.clone()
            } else {
                format!("{}/{}", rel_prefix, file_name)
            };
            let meta = entry.metadata().map_err(VaultError::Io)?;
            if meta.is_dir() {
                builder
                    .append_dir(&rel, &path)
                    .map_err(|e| VaultError::Compression(e.to_string()))?;
                visit(builder, &path, &rel, written, progress)?;
            } else if meta.is_file() {
                let mut f = fs::File::open(&path).map_err(|e| VaultError::IoWithPath {
                    path: path.clone(),
                    source: e,
                })?;
                builder
                    .append_file(&rel, &mut f)
                    .map_err(|e| VaultError::Compression(e.to_string()))?;
                // tar::Builder::append_file 会消费 f，这里重新读 size
                if let Ok(m) = fs::metadata(&path) {
                    *written += m.len();
                }
                if let Some(cb) = progress.as_deref_mut() {
                    cb(*written);
                }
            }
        }
        Ok(())
    }
    // 添加根目录条目
    let root_rel = src_dir_name.to_string();
    builder
        .append_dir(&root_rel, base)
        .map_err(|e| VaultError::Compression(e.to_string()))?;
    visit(&mut builder, base, &root_rel, &mut written, &mut progress)?;
    builder.finish().map_err(|e| VaultError::Compression(e.to_string()))?;
    Ok(written)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    #[test]
    fn test_write_read_header_roundtrip() {
        let header = VaultHeader {
            version: 1,
            algorithm: Algorithm::Aes256Gcm,
            compression: Compression::Zstd,
            salt: [0xAA; 16],
            password_verifier: [0xBB; 32],
            original_hash: [0xCC; 32],
            original_size: 12345,
        };

        let mut buf = Vec::new();
        write_header(&mut buf, &header).unwrap();
        assert_eq!(buf.len(), HEADER_SIZE);

        let mut cursor = Cursor::new(&buf);
        let parsed = read_header(&mut cursor).unwrap();
        assert_eq!(parsed.version, 1);
        assert_eq!(parsed.algorithm, Algorithm::Aes256Gcm);
        assert_eq!(parsed.compression, Compression::Zstd);
        assert_eq!(parsed.salt, [0xAA; 16]);
        assert_eq!(parsed.password_verifier, [0xBB; 32]);
        assert_eq!(parsed.original_hash, [0xCC; 32]);
        assert_eq!(parsed.original_size, 12345);
    }

    #[test]
    fn test_invalid_magic() {
        let buf = vec![0u8; 100];
        let mut cursor = Cursor::new(&buf);
        let result = read_header(&mut cursor);
        assert!(result.is_err());
        match result {
            Err(VaultError::InvalidFormat(msg)) => {
                assert!(msg.contains("magic"));
            }
            _ => panic!("expected InvalidFormat error"),
        }
    }

    #[test]
    fn test_unsupported_version() {
        let mut buf = Vec::new();
        buf.extend_from_slice(b"CVAULT");
        buf.extend_from_slice(&99u16.to_le_bytes());
        buf.resize(HEADER_SIZE, 0);

        let mut cursor = Cursor::new(&buf);
        let result = read_header(&mut cursor);
        match result {
            Err(VaultError::UnsupportedVersion(99)) => {}
            _ => panic!("expected UnsupportedVersion error"),
        }
    }

    #[test]
    fn test_algorithm_serialization() {
        assert_eq!(Algorithm::Aes256Gcm as u8, 0x01);
        assert!(Algorithm::from_u8(0x01).is_ok());
        assert!(Algorithm::from_u8(0xFF).is_err());
    }

    #[test]
    fn test_compression_serialization() {
        assert_eq!(Compression::None as u8, 0x00);
        assert_eq!(Compression::Zstd as u8, 0x01);
        assert!(Compression::from_u8(0x00).is_ok());
        assert!(Compression::from_u8(0x01).is_ok());
        assert!(Compression::from_u8(0xFF).is_err());
    }
}
