//! 端到端验证脚本：模拟 cvault-gui 加密文件夹标签页的真实两遍加密流程
//!
//! 流程：
//! 1. 读取 d:\DevSpace\Project_Codes\cvault-1.0\workspace\test-fixtures 下的 30 个文件夹
//! 2. 第一遍：用文件密码对每个文件加密（含子目录）→ 每个文件产出 <name>.<ext>.cvault
//! 3. 第二遍：用文件夹密码对所有 .cvault 文件原地加密 → 保留 <name>.cvault 后缀
//! 4. 验证最终结构（无 .cvault.cvault 双后缀）+ 往返解密验证
//!
//! 运行：cargo run --example two_pass_cli

use crypto_core::{Decryptor, Encryptor, ProgressCallback, SecuredString};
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

/// 第一遍：模拟 `encrypt_folder_batch(folder, filePwd, overwriteInPlace=false)`
fn pass1(folder: &Path, password: &str) -> Result<usize, String> {
    let files = all_files(folder);
    let enc = Encryptor {
        password: SecuredString::from(password),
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

/// 第二遍：模拟 `encrypt_folder_batch(folder, folderPwd, overwriteInPlace=true)`
fn pass2(folder: &Path, password: &str) -> Result<usize, String> {
    let files = all_files(folder);
    let enc = Encryptor {
        password: SecuredString::from(password),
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
        if !lower.ends_with(".cvault") || lower.ends_with(".bak") {
            continue;
        }
        block_on(enc.encrypt_file(abs, abs, &NoopProgress))
            .map_err(|e| format!("pass2 {}: {}", abs.display(), e))?;
        count += 1;
    }
    Ok(count)
}

fn main() {
    let root = std::path::PathBuf::from(r"d:\DevSpace\Project_Codes\cvault-1.0\workspace\test-fixtures");

    if !root.exists() {
        eprintln!("test fixtures not found: {}", root.display());
        std::process::exit(1);
    }

    println!("=== 端到端两遍加密验证 ===");
    println!("root: {}", root.display());

    // 1. 准备阶段：枚举所有要加密的文件夹
    let folders: Vec<PathBuf> = std::fs::read_dir(&root)
        .unwrap()
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .filter(|p| p.is_dir())
        .filter(|p| {
            // 跳过不是 folder-N 命名的（防止污染）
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

    // 2. 第一遍
    println!("\n--- 第一遍加密 (文件密码) ---");
    let start = std::time::Instant::now();
    let mut pass1_count = 0;
    for folder in &folders {
        match pass1(folder, file_pwd) {
            Ok(n) => pass1_count += n,
            Err(e) => {
                eprintln!("❌ pass1 失败: {}", e);
                std::process::exit(2);
            }
        }
    }
    println!("第一遍加密完成: {} 个文件 (耗时 {:.2?})", pass1_count, start.elapsed());
    assert_eq!(pass1_count, total_initial);

    // 3. 第二遍
    println!("\n--- 第二遍加密 (文件夹密码, 原地覆盖) ---");
    let start = std::time::Instant::now();
    let mut pass2_count = 0;
    for folder in &folders {
        match pass2(folder, folder_pwd) {
            Ok(n) => pass2_count += n,
            Err(e) => {
                eprintln!("❌ pass2 失败: {}", e);
                std::process::exit(3);
            }
        }
    }
    println!("第二遍加密完成: {} 个文件 (耗时 {:.2?})", pass2_count, start.elapsed());
    assert_eq!(pass2_count, total_initial);

    // 4. 验证最终结构
    println!("\n--- 验证最终结构 ---");
    let mut total_cvault = 0;
    let mut total_originals = 0;
    for folder in &folders {
        let files = all_files(folder);
        for f in &files {
            let name = f.file_name().unwrap().to_string_lossy().to_string();
            let lower = name.to_ascii_lowercase();
            if lower.ends_with(".bak") {
                continue;
            }
            if lower.ends_with(".cvault") {
                total_cvault += 1;
                if lower.ends_with(".cvault.cvault") {
                    eprintln!("❌ 双后缀泄漏: {}", f.display());
                    std::process::exit(4);
                }
            } else {
                total_originals += 1;
            }
        }
    }
    println!("最终结构: {} 个原始文件 + {} 个 .cvault", total_originals, total_cvault);
    assert_eq!(total_cvault, total_initial, "cvault 文件数应等于初始文件数");
    assert_eq!(total_originals, total_initial, "原始文件应保留 (delete_source=false)");

    // 5. 展示样例文件夹结构
    println!("\n--- 样例 folder-1 最终文件 ---");
    for f in all_files(&root.join("folder-1")) {
        let name = f.file_name().unwrap().to_string_lossy().to_string();
        let size = std::fs::metadata(&f).map(|m| m.len()).unwrap_or(0);
        let tag = if name.to_ascii_lowercase().ends_with(".cvault") { "[密]" } else { "[源]" };
        println!("  {} {} ({} 字节)", tag, name, size);
    }
    println!("\n--- 样例 folder-5 (含子目录) 最终文件 ---");
    for f in all_files(&root.join("folder-5")) {
        let name = f.file_name().unwrap().to_string_lossy().to_string();
        let rel = f.strip_prefix(&root.join("folder-5")).unwrap().to_string_lossy().to_string();
        let size = std::fs::metadata(&f).map(|m| m.len()).unwrap_or(0);
        let tag = if name.to_ascii_lowercase().ends_with(".cvault") { "[密]" } else { "[源]" };
        println!("  {} {} ({} 字节)", tag, rel, size);
    }

    // 6. 往返解密验证：随机抽 3 个文件，文件夹密码解密 → 文件密码解密 → 比对
    println!("\n--- 往返解密验证 ---");
    let dec2 = Decryptor {
        password: SecuredString::from(folder_pwd),
        output_dir: None,
        extract_patterns: vec![],
        keep_encrypted: true,
    };
    let dec1 = Decryptor {
        password: SecuredString::from(file_pwd),
        output_dir: None,
        extract_patterns: vec![],
        keep_encrypted: false,
    };
    let mut verified = 0;
    let mut sampled = 0;
    for (original_path, expected_bytes) in &original_content {
        // 取前 5 个做完整验证
        if sampled >= 5 { break; }
        sampled += 1;

        // 找到对应的 .cvault 文件
        let mut cvault_path = original_path.clone();
        let new_name = format!(
            "{}.cvault",
            original_path.file_name().unwrap().to_string_lossy()
        );
        cvault_path.set_file_name(&new_name);

        if !cvault_path.exists() {
            eprintln!("❌ 缺失 cvault 输出: {}", cvault_path.display());
            std::process::exit(5);
        }

        // 第一步：用文件夹密码解密 → 得到 pass1 中间文件（仍是 .cvault 后缀）
        let intermediate = std::env::temp_dir().join(format!("inter-{}-{}", std::process::id(), new_name));
        block_on(dec2.decrypt_file(&cvault_path, &intermediate, &NoopProgress))
            .expect("folder-password decrypt");

        // 第二步：用文件密码解密 → 还原原始
        let final_path = std::env::temp_dir().join(format!("final-{}-{}", std::process::id(), original_path.file_name().unwrap().to_string_lossy()));
        block_on(dec1.decrypt_file(&intermediate, &final_path, &NoopProgress))
            .expect("file-password decrypt");

        let recovered = std::fs::read(&final_path).expect("read final");
        if recovered != *expected_bytes {
            eprintln!("❌ 内容不一致: {}", original_path.display());
            std::process::exit(6);
        }
        println!(
            "  ✓ {} ({} 字节) 两遍密码解密后字节一致",
            original_path.strip_prefix(&root).unwrap().display(),
            recovered.len()
        );
        verified += 1;

        // 清理
        let _ = std::fs::remove_file(&intermediate);
        let _ = std::fs::remove_file(&final_path);
    }
    assert_eq!(verified, sampled, "所有采样文件必须验证一致");

    // 7. 反向验证：用错误密码应该解密失败
    println!("\n--- 反向验证（错误密码） ---");
    let dec_wrong = Decryptor {
        password: SecuredString::from("WrongPassword"),
        output_dir: None,
        extract_patterns: vec![],
        keep_encrypted: false,
    };
    let first_original = original_content.keys().next().unwrap();
    let first_cvault = first_original.with_file_name(format!(
        "{}.cvault",
        first_original.file_name().unwrap().to_string_lossy()
    ));
    let result = block_on(dec_wrong.decrypt_file(&first_cvault, &std::env::temp_dir().join("wrong-dec"), &NoopProgress));
    match result {
        Err(_) => println!("  ✓ 错误密码正确被拒绝"),
        Ok(_) => {
            eprintln!("❌ 错误密码竟然解密成功！");
            std::process::exit(7);
        }
    }

    println!("\n=== ✅ 全部验证通过 ===");
    println!("  · 30 个文件夹，{} 个文件，全部完成两遍加密", total_initial);
    println!("  · 文件名后缀：源文件保留 + <name>.cvault (单后缀，无 .cvault.cvault)");
    println!("  · 第一遍用文件密码 (FilePass!2026)");
    println!("  · 第二遍用文件夹密码 (FolderPass!2026) 原地覆盖");
    println!("  · 解密顺序：先文件夹密码 → 后文件密码 → 还原原始字节");
    println!("  · 错误密码被正确拒绝");
}