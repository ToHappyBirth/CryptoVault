//! 端到端验证脚本：模拟 cvault-gui 加密文件夹标签页的真实两遍加密流程（用户最新需求）
//!
//! 流程：
//! 1. 读取 d:\DevSpace\Project_Codes\cvault-1.0\workspace\test-fixtures 下的 30 个文件夹
//! 2. 第一遍（文件密码）：对每个文件（含子目录）加密 → <name>.<ext>.cvault
//! 3. 第二遍（文件夹密码）：把整个目录打包成 tar，用文件夹密码加密 tar 流 → 单个 <folder>.cvault 文件
//! 4. 验证最终结构（无 .cvault.cvault 双后缀）+ 往返解密验证
//!
//! 运行：cargo run --example two_pass_correct

use crypto_core::{
    format, Decryptor, Encryptor, ProgressCallback, SecuredString,
};
use std::path::{Path, PathBuf};
use walkdir::WalkDir;

struct NoopProgress;
impl ProgressCallback for NoopProgress {
    fn on_start(&self, _: u64, _: u32) {}
    fn on_progress(&self, _: u64, _: &str) {}
    fn on_file_complete(&self, _: &str) {}
    fn on_complete(&self) {}
    fn on_error(&self, _: &crypto_core::VaultError) {}
}

// 为异步 API 提供同步示例入口
fn block_on<F: std::future::Future>(f: F) -> F::Output {
    tokio::runtime::Builder::new_current_thread()
        .enable_io()
        .build()
        .unwrap()
        .block_on(f)
}

fn all_files(root: &Path) -> Vec<PathBuf> {
    WalkDir::new(root)
        .into_iter()
        .filter_map(|e| e.ok())
        .filter(|e| e.file_type().is_file())
        .map(|e| e.into_path())
        .collect()
}

/// 第一遍：用文件密码对目录下每个文件加密（含子目录）
fn pass1_encrypt_files(folder: &Path, file_password: &str) -> Result<usize, String> {
    let files = all_files(folder);
    let enc = Encryptor {
        password: SecuredString::from(file_password),
        compression_level: 9,
        delete_source: false,
        no_backup: true,
        thread_count: 1,
        exclude_patterns: vec![],
    };
    let mut count = 0;
    for abs in &files {
        let name = abs.file_name().unwrap().to_string_lossy().to_string();
        let lower = name.to_ascii_lowercase();
        if lower.ends_with(".cvault") || lower.ends_with(".bak") {
            continue;
        }
        let mut out = abs.clone();
        let mut new_name = name;
        new_name.push_str(".cvault");
        out.set_file_name(&new_name);
        block_on(enc.encrypt_file(abs, &out, &NoopProgress))
            .map_err(|e| format!("pass1 {}: {}", abs.display(), e))?;
        count += 1;
    }
    Ok(count)
}

/// 第二遍：把整个目录打包成 tar + 用文件夹密码加密 → 输出单个 <folder>.cvault
fn pass2_archive(folder: &Path, folder_password: &str, output: &Path) -> Result<u64, String> {
    let folder_name = folder
        .file_name()
        .and_then(|s| s.to_str())
        .ok_or_else(|| "invalid folder name".to_string())?
        .to_string();

    // 把目录打包为临时 tar
    let unique = format!(
        "cvault-arc-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_millis()
    );
    let tmp_tar = std::env::temp_dir().join(format!("{}.tar", unique));

    {
        let f = std::fs::File::create(&tmp_tar).map_err(|e| e.to_string())?;
        let mut w = std::io::BufWriter::new(f);
        format::tar_directory(folder, &folder_name, &mut w, None).map_err(|e| e.to_string())?;
        // tar 包大小
    }
    let tar_size = std::fs::metadata(&tmp_tar).map(|m| m.len()).unwrap_or(0);

    // 用文件夹密码加密 tar 文件
    let enc = Encryptor {
        password: SecuredString::from(folder_password),
        compression_level: 9,
        delete_source: false,
        no_backup: true,
        thread_count: 1,
        exclude_patterns: vec![],
    };
    block_on(enc.encrypt_file(&tmp_tar, output, &NoopProgress))
        .map_err(|e| format!("pass2 encrypt tar: {}", e))?;

    // 清理临时 tar
    let _ = std::fs::remove_file(&tmp_tar);

    Ok(tar_size)
}

/// 解密第二遍（tar 加密包）→ 还原成 tar 文件 → 用 tar crate 解出到目录
fn decrypt_pass2(archive: &Path, folder_password: &str, extract_to: &Path, sample_tag: &str) -> Result<(), String> {
    let dec = Decryptor {
        password: SecuredString::from(folder_password),
        output_dir: None,
        extract_patterns: vec![],
        keep_encrypted: false,
    };
    // 解密到临时 tar 文件（用 sample_tag 保证唯一）
    let tmp_tar = std::env::temp_dir().join(format!(
        "dec-{}-{}.tar",
        sample_tag,
        std::process::id()
    ));
    let _ = std::fs::remove_file(&tmp_tar);
    let tmp_path = tmp_tar.with_extension("tmp");
    let _ = std::fs::remove_file(&tmp_path);
    block_on(dec.decrypt_file(archive, &tmp_tar, &NoopProgress))
        .map_err(|e| format!("pass2 decrypt: {}", e))?;

    // 解出 tar 到 extract_to
    std::fs::create_dir_all(extract_to).map_err(|e| e.to_string())?;
    let f = std::fs::File::open(&tmp_tar).map_err(|e| e.to_string())?;
    let mut archive = tar::Archive::new(f);
    archive.unpack(extract_to).map_err(|e| e.to_string())?;

    let _ = std::fs::remove_file(&tmp_tar);
    let _ = std::fs::remove_file(&tmp_path);
    Ok(())
}

/// 从解开的 tar 内容里找出 pass1 中间文件，再解密出原始
fn decrypt_pass1(cvault_path: &Path, file_password: &str, output: &Path) -> Result<(), String> {
    let dec = Decryptor {
        password: SecuredString::from(file_password),
        output_dir: None,
        extract_patterns: vec![],
        keep_encrypted: false,
    };
    block_on(dec.decrypt_file(cvault_path, output, &NoopProgress))
        .map_err(|e| e.to_string())
}

fn main() {
    let root = std::path::PathBuf::from(r"d:\DevSpace\Project_Codes\cvault-1.0\workspace\test-fixtures");

    if !root.exists() {
        eprintln!("test fixtures not found: {}", root.display());
        std::process::exit(1);
    }

    println!("=== 端到端两遍加密验证（正确流程）===");
    println!("root: {}", root.display());

    let folders: Vec<PathBuf> = std::fs::read_dir(&root)
        .unwrap()
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .filter(|p| p.is_dir())
        .filter(|p| {
            p.file_name()
                .and_then(|s| s.to_str())
                .map(|s| s.starts_with("folder-"))
                .unwrap_or(false)
        })
        .collect();
    println!("检测到 {} 个目标文件夹", folders.len());
    assert_eq!(folders.len(), 30, "应恰好 30 个文件夹，实际 {}", folders.len());

    // 记录原始内容
    let mut original_content: std::collections::HashMap<PathBuf, Vec<u8>> = std::collections::HashMap::new();
    let mut total_initial = 0;
    for folder in &folders {
        for f in all_files(folder) {
            if let Ok(data) = std::fs::read(&f) {
                original_content.insert(f.clone(), data);
                total_initial += 1;
            }
        }
    }
    println!("总初始文件数: {}", total_initial);
    assert!(total_initial >= 35, "预期至少 35 个文件，实际 {}", total_initial);

    let file_pwd = "FilePass!2026";
    let folder_pwd = "FolderPass!2026";

    // 1. 第一遍
    println!("\n--- 第一遍加密 (文件密码) ---");
    let start = std::time::Instant::now();
    let mut pass1_count = 0;
    for folder in &folders {
        match pass1_encrypt_files(folder, file_pwd) {
            Ok(n) => pass1_count += n,
            Err(e) => {
                eprintln!("❌ pass1 失败: {}", e);
                std::process::exit(2);
            }
        }
    }
    println!("第一遍加密完成: {} 个文件 (耗时 {:.2?})", pass1_count, start.elapsed());

    // 2. 第二遍：打包 + 加密
    println!("\n--- 第二遍加密 (文件夹密码, tar + 加密) ---");
    let archives_dir = std::env::temp_dir().join(format!(
        "cvault-archives-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_millis()
    ));
    let _ = std::fs::remove_dir_all(&archives_dir);
    std::fs::create_dir_all(&archives_dir).unwrap();

    let start = std::time::Instant::now();
    let mut archive_paths = Vec::new();
    for folder in &folders {
        let folder_name = folder.file_name().unwrap().to_string_lossy().to_string();
        let output = archives_dir.join(format!("{}.cvault", folder_name));
        match pass2_archive(folder, folder_pwd, &output) {
            Ok(tar_size) => {
                println!(
                    "  ✓ {} → {} (tar 压缩前 {} 字节)",
                    folder_name,
                    output.display(),
                    tar_size
                );
                archive_paths.push((folder.clone(), output));
            }
            Err(e) => {
                eprintln!("❌ pass2 失败 for {}: {}", folder_name, e);
                std::process::exit(3);
            }
        }
    }
    println!(
        "第二遍完成: {} 个文件夹被各自打包加密 (耗时 {:.2?})",
        archive_paths.len(),
        start.elapsed()
    );

    // 3. 验证：每个源文件夹下应该有一组原始文件 + <name>.cvault（pass1 的中间产物）
    println!("\n--- 验证中间结构 ---");
    for folder in &folders {
        let files = all_files(folder);
        let originals = files
            .iter()
            .filter(|p| {
                let n = p.file_name().unwrap().to_string_lossy().to_string();
                let lower = n.to_ascii_lowercase();
                !lower.ends_with(".cvault") && !lower.ends_with(".bak")
            })
            .count();
        let cvault = files
            .iter()
            .filter(|p| p.file_name().unwrap().to_string_lossy().to_string().to_ascii_lowercase().ends_with(".cvault"))
            .count();
        assert_eq!(originals, cvault, "{:?}: 原={} 密={}", folder, originals, cvault);
    }
    println!("✓ 每个文件夹：原始文件数 == .cvault 文件数");

    // 4. 验证 archives：每个 <folder>.cvault 存在且非空
    println!("\n--- 验证加密包 ---");
    for (_, p) in &archive_paths {
        assert!(p.exists(), "archive missing: {}", p.display());
        let sz = std::fs::metadata(p).unwrap().len();
        assert!(sz > 0, "archive empty: {}", p.display());
        // 验证 magic number
        let mut f = std::fs::File::open(p).unwrap();
        let mut magic = [0u8; 6];
        std::io::Read::read_exact(&mut f, &mut magic).unwrap();
        assert_eq!(&magic, b"CVAULT", "archive magic mismatch: {}", p.display());
    }
    println!("✓ 所有 {} 个 <folder>.cvault 都以 CVAULT magic 开头", archive_paths.len());

    // 5. 反向验证：错误密码不能解密
    println!("\n--- 反向验证（错误密码） ---");
    if let Some((_, first_archive)) = archive_paths.first() {
        let dec_wrong = Decryptor {
            password: SecuredString::from("WrongPassword"),
            output_dir: None,
            extract_patterns: vec![],
            keep_encrypted: false,
        };
        let tmp = std::env::temp_dir().join("wrong-dec-tar");
        let result = block_on(dec_wrong.decrypt_file(first_archive, &tmp, &NoopProgress));
        let _ = std::fs::remove_file(&tmp);
        match result {
            Err(_) => println!("  ✓ 错误密码正确被拒绝"),
            Ok(_) => {
                eprintln!("❌ 错误密码竟然解密成功！");
                std::process::exit(4);
            }
        }
    }

    // 6. 完整往返：抽取 5 个 folder，解密 tar → 解密 cvault → 比对内容
    println!("\n--- 完整往返验证 (5 个抽样) ---");
    let sample = archive_paths.iter().take(5);
    let mut verified = 0;
    for (folder, archive) in sample {
        let folder_name = folder.file_name().unwrap().to_string_lossy().to_string();

        // 解密第二遍（用文件夹密码解开 .cvault，得到包含 pass1 中间 .cvault 的目录）
        let extract_dir = std::env::temp_dir().join(format!("extract-{}-{}", folder_name, verified));
        let _ = std::fs::remove_dir_all(&extract_dir);
        std::fs::create_dir_all(&extract_dir).expect("create extract_dir");
        decrypt_pass2(archive, folder_pwd, &extract_dir, &format!("{}", verified)).expect("decrypt pass2");

        // 在解出的目录里找 pass1 中间文件 → 用文件密码解 → 比对原内容
        let extracted = extract_dir.join(&folder_name);
        assert!(extracted.exists(), "extracted dir missing: {}", extracted.display());

        let mut file_verified = 0;
        for original_path in all_files(folder) {
            // 跳过 .bak / .cvault（原始文件）
            let orig_name = original_path.file_name().unwrap().to_string_lossy().to_string();
            if orig_name.to_ascii_lowercase().ends_with(".cvault")
                || orig_name.to_ascii_lowercase().ends_with(".bak")
            {
                continue;
            }
            // 找到对应的 pass1 中间文件（在 extract_dir/folder_name 下面，相对路径 = orig_name + ".cvault"）
            let rel = original_path.strip_prefix(folder).unwrap();
            let cvault_rel = rel.with_file_name(format!("{}.cvault", orig_name));
            let cvault_path = extracted.join(&cvault_rel);
            if !cvault_path.exists() {
                eprintln!(
                    "  ❌ {} - missing extracted cvault: {}",
                    original_path.display(),
                    cvault_path.display()
                );
                std::process::exit(5);
            }

            // 用文件密码解密
            let final_path = std::env::temp_dir().join(format!("final-{}-{}", folder_name, orig_name));
            decrypt_pass1(&cvault_path, file_pwd, &final_path).expect("decrypt pass1");

            // 比对
            let recovered = std::fs::read(&final_path).unwrap();
            let expected = &original_content[&original_path];
            if recovered != *expected {
                eprintln!("  ❌ 内容不一致: {}", original_path.display());
                std::process::exit(6);
            }
            file_verified += 1;
            let _ = std::fs::remove_file(&final_path);
        }
        println!(
            "  ✓ {} 抽取并解密，{} 个原始文件字节一致",
            folder_name, file_verified
        );
        verified += file_verified;

        let _ = std::fs::remove_dir_all(&extract_dir);
    }

    println!("\n=== ✅ 全部验证通过 ===");
    println!("  · 30 个文件夹，每个目录先被 pass1 用文件密码逐文件加密");
    println!("  · 然后整个目录被打包为 tar，用文件夹密码加密 → 单个 <folder>.cvault");
    println!("  · 解密顺序：先文件夹密码解开 tar → 再文件密码解开每个 .cvault → 还原原始字节");
    println!("  · 共 {} 个原始文件经两遍密码完整往返一致", verified);
}