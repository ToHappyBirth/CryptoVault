// 多线程压缩 micro-benchmark
// 对比 50 MB 可压缩数据（重复字节）和不可压缩数据（伪随机）
use crypto_core::compress;
use std::time::Instant;

fn main() {
    // 50 MB 可压缩数据（重复字节）
    let compressible = vec![0xAAu8; 50 * 1024 * 1024];

    // 50 MB 不可压缩数据（伪随机）
    let incompressible: Vec<u8> = (0..50u32).flat_map(|i| {
        let mut buf = Vec::with_capacity(1024 * 1024);
        let mut x = i.wrapping_mul(2654435761);
        for _ in 0..(1024 * 1024 / 4) {
            x = x.wrapping_add(0x9E3779B9);
            buf.extend_from_slice(&x.to_le_bytes());
        }
        buf
    }).collect();

    println!("=== 可压缩数据 (50 MB 全 0xAA) ===");
    for &threads in &[1u32, 2, 4, 8] {
        let start = Instant::now();
        let compressed = compress::compress(&compressible, 6, threads).unwrap();
        let elapsed = start.elapsed();
        println!(
            "level=6 threads={} | 耗时={:7.2} ms | 输出={:8.2} KB | 吞吐={:.1} MB/s",
            threads,
            elapsed.as_secs_f64() * 1000.0,
            compressed.len() as f64 / 1024.0,
            compressible.len() as f64 / 1024.0 / 1024.0 / elapsed.as_secs_f64(),
        );
    }

    println!("\n=== 不可压缩数据 (50 MB 伪随机) ===");
    for &threads in &[1u32, 2, 4, 8] {
        let start = Instant::now();
        let compressed = compress::compress(&incompressible, 6, threads).unwrap();
        let elapsed = start.elapsed();
        println!(
            "level=6 threads={} | 耗时={:7.2} ms | 输出={:.2} MB | 吞吐={:.1} MB/s",
            threads,
            elapsed.as_secs_f64() * 1000.0,
            compressed.len() as f64 / 1024.0 / 1024.0,
            incompressible.len() as f64 / 1024.0 / 1024.0 / elapsed.as_secs_f64(),
        );
    }
}