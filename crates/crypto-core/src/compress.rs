use crate::error::VaultError;

/// 多线程压缩：`threads > 0` 时启用 zstdmt 多线程压缩。
/// 启用后，zstd 会并行压缩独立块（每个块最多 128 KB），
/// 多核 CPU 上压缩吞吐量随线程数近似线性增长。
pub fn compress(data: &[u8], level: u8, threads: u32) -> Result<Vec<u8>, VaultError> {
    let level = level.clamp(1, 22) as i32;
    if threads <= 1 {
        // 单线程
        zstd::encode_all(data, level).map_err(|e| VaultError::Compression(e.to_string()))
    } else {
        // 多线程：使用 zstdmt 编码器
        let mut encoder = zstd::Encoder::new(Vec::new(), level)
            .map_err(|e| VaultError::Compression(e.to_string()))?;
        encoder
            .multithread(threads)
            .map_err(|e| VaultError::Compression(e.to_string()))?;
        use std::io::Write;
        encoder
            .write_all(data)
            .map_err(|e| VaultError::Compression(e.to_string()))?;
        encoder
            .finish()
            .map_err(|e| VaultError::Compression(e.to_string()))
    }
}

pub fn decompress(data: &[u8]) -> Result<Vec<u8>, VaultError> {
    zstd::decode_all(data).map_err(|e| VaultError::Compression(e.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_compress_decompress_roundtrip() {
        let data = b"Hello, ZSTD compression test!";
        let compressed = compress(data, 3, 1).unwrap();
        let decompressed = decompress(&compressed).unwrap();
        assert_eq!(decompressed, data);
    }

    #[test]
    fn test_compress_empty() {
        let compressed = compress(b"", 3, 1).unwrap();
        let decompressed = decompress(&compressed).unwrap();
        assert!(decompressed.is_empty());
    }

    #[test]
    fn test_compress_levels() {
        let data = vec![0xAA; 4096];
        for level in [1, 3, 10, 22] {
            let compressed = compress(&data, level, 1).unwrap();
            let decompressed = decompress(&compressed).unwrap();
            assert_eq!(decompressed, data, "failed at level {level}");
        }
    }

    #[test]
    fn test_bad_decompress() {
        let result = decompress(b"not valid zstd data");
        assert!(result.is_err());
    }
}
