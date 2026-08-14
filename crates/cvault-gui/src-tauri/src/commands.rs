use crypto_core::{format, Decryptor, Encryptor, SecuredString};
use serde::{Deserialize, Serialize};
#[cfg(target_os = "windows")]
use std::os::windows::process::CommandExt;
use std::path::PathBuf;
use std::sync::atomic::{AtomicI64, AtomicU64, Ordering};
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};
use tauri::{AppHandle, Emitter};

fn clamp_threads(threads: Option<u32>) -> usize {
    let requested = threads.unwrap_or_else(|| num_cpus::get().max(1) as u32);
    let cpus = num_cpus::get() as u32;
    requested.max(1).min(cpus.max(1)) as usize
}

/// 单文件操作超时：默认 30 分钟（大文件容许）
const PER_FILE_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(30 * 60);

/// 整批操作超时：默认 12 小时（30 文件夹批量）
const OVERALL_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(12 * 3600);

/// 包装 future：超时返回 I/O 错误（不 panic）。
async fn with_io_timeout<F, T>(label: &str, fut: F) -> Result<T, String>
where
    F: std::future::Future<Output = Result<T, String>>,
{
    match tokio::time::timeout(PER_FILE_TIMEOUT, fut).await {
        Ok(r) => r,
        Err(_) => Err(format!(
            "{}：操作超时（>{}秒），可能磁盘 IO 卡死或密码错误",
            label,
            PER_FILE_TIMEOUT.as_secs()
        )),
    }
}

fn resolve_output_path(source: &std::path::Path, custom: Option<&str>) -> PathBuf {
    if let Some(dir) = custom {
        if !dir.is_empty() {
            let p = PathBuf::from(dir);
            if let Some(name) = source.file_name() {
                return p.join(append_cvault_suffix(name));
            }
        }
    }
    append_cvault_suffix_path(source)
}

/// 把 path 加上 `.zst` 后缀：
/// - /a/b/pos.jpg      -> /a/b/pos.jpg.zst
/// - /a/b/no_ext       -> /a/b/no_ext.zst
/// - /a/b/pos.jpg.zst (重复处理) -> /a/b/pos.jpg.zst (已带 .zst 则保持不变)
fn append_cvault_suffix_path(p: &std::path::Path) -> PathBuf {
    if let Some(file_name) = p.file_name() {
        p.with_file_name(append_cvault_suffix(file_name))
    } else {
        p.to_path_buf()
    }
}

/// 在 OsString 文件名后追加 ".zst"；若已经以 .zst / .zstd.zst 结尾则保持不变。
fn append_cvault_suffix(name: &std::ffi::OsStr) -> std::ffi::OsString {
    if let Some(s) = name.to_str() {
        let lower = s.to_ascii_lowercase();
        if lower.ends_with(".zst") || lower.ends_with(".zstd.zst") {
            return name.to_os_string();
        }
    }
    let mut s = name.to_os_string();
    s.push(".zst");
    s
}

/// 把 path 末尾的 `.zst` 去掉（用于解密）：
/// - /a/b/pos.jpg.zst      -> /a/b/pos.jpg
/// - /a/b/no_ext.zst       -> /a/b/no_ext
/// - /a/b/pos.jpg             -> /a/b/pos.jpg (无变化)
/// - /a/b/pos.jpg.zst.zst -> /a/b/pos.jpg.zst (只剥一层)
fn strip_cvault_suffix_path(p: &std::path::Path) -> PathBuf {
    if let Some(file_name) = p.file_name() {
        p.with_file_name(strip_cvault_suffix(file_name))
    } else {
        p.to_path_buf()
    }
}

/// 去掉 OsString 文件名末尾的 `.zst` / `.zstd.zst`（大小写不敏感）。
/// 仅剥最末一层后缀，保留前面可能的其它后缀。
fn strip_cvault_suffix(name: &std::ffi::OsStr) -> std::ffi::OsString {
    if let Some(s) = name.to_str() {
        let lower = s.to_ascii_lowercase();
        // ".zstd.zst" = 10 chars；".zst" = 4 chars
        const ZSTD_ZST: &str = ".zstd.zst";
        const ZST: &str = ".zst";
        if lower.ends_with(ZSTD_ZST) && s.len() > ZSTD_ZST.len() {
            return std::ffi::OsString::from(&s[..s.len() - ZSTD_ZST.len()]);
        }
        if lower.ends_with(ZST) && s.len() > ZST.len() {
            return std::ffi::OsString::from(&s[..s.len() - ZST.len()]);
        }
    }
    name.to_os_string()
}

/// 单文件进度事件 payload —— 推给前端用于表格内显示
#[derive(Serialize, Clone)]
struct FileProgress {
    phase: &'static str, // "start" | "progress" | "file_complete" | "error"
    file: String,
    path: String,
    bytes: u64,
    total: u64,
}

#[derive(Serialize, Clone)]
struct FileErrorEvent {
    file: String,
    path: String,
    error: String,
}

impl FileErrorEvent {
    fn into_progress(self) -> FileProgress {
        FileProgress {
            phase: "error",
            file: self.file,
            path: self.path,
            bytes: 0,
            total: 0,
        }
    }
}

/// 按文件维度的 ProgressCallback。每个文件任务自带的 callback 独立计数；
/// 累加 bytes_processed 后通过 emit 推送给前端。
struct FileProgressCb {
    app: AppHandle,
    event: &'static str,
    file: String,
    path: String,
    bytes: AtomicU64,
    total: u64,
    /// 最后一次 emit 的 unix epoch 毫秒。-1 表示尚未发送。
    last_emit_ms: AtomicI64,
}

impl FileProgressCb {
    fn new(
        app: AppHandle,
        event: &'static str,
        file: String,
        path: String,
        total: u64,
    ) -> Self {
        Self {
            app,
            event,
            file,
            path,
            bytes: AtomicU64::new(0),
            total,
            last_emit_ms: AtomicI64::new(-1),
        }
    }

    /// 距上次 emit 至少 50ms 才发。返回 true 表示真的发了。
    #[inline]
    fn should_emit(&self) -> bool {
        let now_ms = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_millis() as i64)
            .unwrap_or(0);
        let last = self.last_emit_ms.load(Ordering::Relaxed);
        // CAS：仅当距离上次 emit >= 50ms 才更新
        if now_ms - last >= 50 {
            self.last_emit_ms
                .compare_exchange(last, now_ms, Ordering::Relaxed, Ordering::Relaxed)
                .is_ok()
        } else {
            false
        }
    }
}

impl crypto_core::ProgressCallback for FileProgressCb {
    fn on_start(&self, _total_bytes: u64, _file_count: u32) {}
    fn on_progress(&self, bytes_processed: u64, _current_file: &str) {
        // BUG 修复：原实现 fetch_add 返回旧值后又 + bytes_processed，
        // 等于把每次增量累计了两次，导致 bytes 单调递增超过真实 total，
        // 前端百分比永远偏低。现在只 fetch_add 累加，然后读取最新值。
        let total = self.bytes.fetch_add(bytes_processed, Ordering::Relaxed) + bytes_processed;
        // 节流：避免每次 chunk 都触发 IPC。前端只需 50ms 一次的更新率。
        if !self.should_emit() {
            return;
        }
        let _ = self.app.emit(
            self.event,
            FileProgress {
                phase: "progress",
                file: self.file.clone(),
                path: self.path.clone(),
                bytes: total,
                total: self.total,
            },
        );
    }
    fn on_file_complete(&self, _file_path: &str) {
        // BUG 修复：补足到 self.total（不是清零）
        let cur = self.bytes.load(Ordering::Relaxed);
        if cur < self.total {
            self.bytes.store(self.total, Ordering::Relaxed);
        }
        // 完成事件必须立刻发，不走节流
        let _ = self.app.emit(
            self.event,
            FileProgress {
                phase: "file_complete",
                file: self.file.clone(),
                path: self.path.clone(),
                bytes: self.total,
                total: self.total,
            },
        );
    }
    fn on_complete(&self) {}
    fn on_error(&self, e: &crypto_core::VaultError) {
        let _ = self.app.emit(
            self.event,
            FileErrorEvent {
                file: self.file.clone(),
                path: self.path.clone(),
                error: e.to_string(),
            }
            .into_progress(),
        );
    }
}

fn emit_phase(app: &AppHandle, event: &'static str, file: &str, path: &str, phase: &'static str) {
    let _ = app.emit(
        event,
        FileProgress {
            phase,
            file: file.to_string(),
            path: path.to_string(),
            bytes: 0,
            total: 0,
        },
    );
}

#[tauri::command]
pub async fn encrypt(
    path: String,
    password: String,
    compression: Option<u8>,
    threads: Option<u32>,
    delete_source: Option<bool>,
    no_backup: Option<bool>,
    exclude: Option<Vec<String>>,
    folder_password: Option<String>,
    app: AppHandle,
) -> Result<String, String> {
    let input = PathBuf::from(&path);
    let output = resolve_output_path(&input, folder_password.as_deref());
    let thread_count = clamp_threads(threads);
    let total_bytes = std::fs::metadata(&input).map(|m| m.len()).unwrap_or(0);
    let file_name = input
        .file_name()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| path.clone());

    let encryptor = Encryptor {
        password: SecuredString::from(password),
        compression_level: compression.unwrap_or(0).clamp(1, 22),
        delete_source: delete_source.unwrap_or(false),
        no_backup: no_backup.unwrap_or(false),
        thread_count,
        exclude_patterns: exclude.unwrap_or_default(),
    };

    emit_phase(&app, "encrypt-progress", &file_name, &path, "start");
    let cb = FileProgressCb::new(
        app.clone(),
        "encrypt-progress",
        file_name.clone(),
        path.clone(),
        total_bytes,
    );
    match encryptor.encrypt_file(&input, &output, &cb).await {
        Ok(_) => {
            // 确保最后推一次 file_complete（on_file_complete 已经发，这里兜底）
            emit_phase(&app, "encrypt-progress", &file_name, &path, "file_complete");
            Ok(output.to_string_lossy().to_string())
        }
        Err(e) => {
            emit_phase(&app, "encrypt-progress", &file_name, &path, "error");
            Err(e.to_string())
        }
    }
}

#[tauri::command]
pub async fn decrypt(
    path: String,
    password: String,
    output_dir: Option<String>,
    threads: Option<u32>,
    extract: Option<Vec<String>>,
    keep_encrypted: Option<bool>,
    delete_source: Option<bool>,
    app: AppHandle,
) -> Result<String, String> {
    let input = PathBuf::from(&path);

    // 如果是文件夹压缩加密包（.zstd.cvault），走专用解密流程：
    //   .zstd.cvault → 解密 → .zstd → zstd 解压 → .tar → tar 解包 → 文件夹
    //   → 对每个 .cvault 文件再解密
    if is_zstd_cvault(&input) {
        let should_delete = delete_source.unwrap_or(false);
        let res = decrypt_folder_archive(
            path.clone(),
            vec![password],  // 单文件命令用单密码
            output_dir,
            threads,
            extract.unwrap_or_default(),
            keep_encrypted.unwrap_or(true),
            should_delete,
            app,
        )
        .await;
        // 成功后根据 delete_source 删除列表中的 .zstd.cvault 源文件
        if res.is_ok() && should_delete {
            let src = PathBuf::from(&path);
            if let Err(e) = std::fs::remove_file(&src) {
                eprintln!("[warn] 删除源文件失败：{} ({})", src.display(), e);
            }
        }
        return res;
    }

    let default_output = strip_cvault_suffix_path(&input);
    let output = output_dir
        .as_deref()
        .and_then(|d| default_output.file_name().map(|n| PathBuf::from(d).join(n)))
        .unwrap_or(default_output);
    let _ = clamp_threads(threads);

    let total_bytes = std::fs::metadata(&input).map(|m| m.len()).unwrap_or(0);
    let file_name = input
        .file_name()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| path.clone());

    emit_phase(&app, "decrypt-progress", &file_name, &path, "start");
    let decryptor = Decryptor {
        password: SecuredString::from(password),
        output_dir: output.parent().map(|p| p.to_path_buf()),
        extract_patterns: extract.unwrap_or_default(),
        keep_encrypted: !(delete_source.unwrap_or(false) || !keep_encrypted.unwrap_or(true)),
    };
    let cb = FileProgressCb::new(
        app.clone(),
        "decrypt-progress",
        file_name.clone(),
        path.clone(),
        total_bytes,
    );
    match decryptor.decrypt_file(&input, &output, &cb).await {
        Ok(_) => {
            emit_phase(&app, "decrypt-progress", &file_name, &path, "file_complete");
            Ok(output.to_string_lossy().to_string())
        }
        Err(e) => {
            emit_phase(&app, "decrypt-progress", &file_name, &path, "error");
            Err(e.to_string())
        }
    }
}

/// 判断文件是否是「文件夹压缩加密」产物（.zstd.zst，大小写不敏感）
fn is_zstd_cvault(p: &std::path::Path) -> bool {
    p.file_name()
        .and_then(|n| n.to_str())
        .map(|s| s.to_ascii_lowercase().ends_with(".zstd.zst"))
        .unwrap_or(false)
}

/// 解密「文件夹压缩加密」包：
///   1. 用文件夹密码（候选列表，按序尝试）解密 .zstd.cvault → 临时 .tar 文件
///   2. tar 解包到目标目录（去掉 root <folder>/ 多余层）
///   3. 用密码池里所有密码逐个尝试解密解包出的 .cvault 文件（pass1 加密产物）
///   4. 解密成功后自动删除原 .cvault 文件
///
/// 解出的目录路径 = output_dir/<folder_name>/，或 input 父目录下 <folder_name>/
async fn decrypt_folder_archive(
    path: String,
    password_pool: Vec<String>,
    output_dir: Option<String>,
    threads: Option<u32>,
    _extract: Vec<String>,
    _keep_encrypted: bool,
    delete_source: bool,
    app: AppHandle,
) -> Result<String, String> {
    let input = PathBuf::from(&path);
    let file_name = input
        .file_name()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| path.clone());

    // 输出目录：剥掉 .zstd.cvault 得到 folder_name 作为子目录名
    let folder_name = strip_cvault_suffix(
        input
            .file_name()
            .unwrap_or_else(|| std::ffi::OsStr::new(""))
    )
    .to_string_lossy()
    .into_owned();

    let target_dir = if let Some(dir) = output_dir.as_deref().filter(|s| !s.is_empty()) {
        PathBuf::from(dir).join(&folder_name)
    } else {
        input
            .parent()
            .map(|p| p.to_path_buf())
            .unwrap_or_else(|| std::env::temp_dir())
            .join(&folder_name)
    };
    if let Err(e) = std::fs::create_dir_all(&target_dir) {
        return Err(format!("创建输出目录失败：{}", e));
    }

    // 中间临时文件
    // 注意：decrypt_file 内部已经按 chunk zstd 解压后再写入（见 stream_decrypt），
    // 所以解密 .zstd.cvault 后得到的是原始 tar 字节，不再需要再做 zstd 解压。
    let unique = format!(
        "cvault-dec-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_millis()
    );
    let tmp_tar = std::env::temp_dir().join(format!("{}.tar", unique));

    // === 第一步：用文件夹密码解密 .zstd.cvault → 临时 .tar ===
    // decrypt_file 内部会自动按 chunk 解 zstd → 写出 tar 字节
    emit_phase(&app, "decrypt-progress", &file_name, &path, "start");
    let total_bytes = std::fs::metadata(&input).map(|m| m.len()).unwrap_or(0);
    let cb = FileProgressCb::new(
        app.clone(),
        "decrypt-progress",
        file_name.clone(),
        path.clone(),
        total_bytes,
    );
    // Step 1：用密码池逐个尝试解密 .zstd.cvault（命中即可）
    let mut outer_decoded = false;
    let mut last_outer_err: Option<String> = None;
    for pwd in &password_pool {
        if pwd.is_empty() {
            continue;
        }
        let decryptor = Decryptor {
            password: SecuredString::from(pwd.as_str()),
            output_dir: tmp_tar.parent().map(|p| p.to_path_buf()),
            extract_patterns: vec![],
            keep_encrypted: true,
        };
        match decryptor.decrypt_file(&input, &tmp_tar, &cb).await {
            Ok(_) => {
                outer_decoded = true;
                break;
            }
            Err(e) => {
                last_outer_err = Some(e.to_string());
                let estr = e.to_string();
                // 密码错误继续试下一个；其它错误直接退出
                if !estr.contains("密码") && !estr.contains("WrongPassword") && !estr.contains("password") {
                    break;
                }
            }
        }
    }
    if !outer_decoded {
        emit_phase(&app, "decrypt-progress", &file_name, &path, "error");
        return Err(format!(
            "解密 .zstd.cvault 失败：{}",
            last_outer_err.unwrap_or_else(|| "所有候选密码都失败".to_string())
        ));
    }

    // === 第二步：tar 解包 → 平铺到 target_dir（去掉多余的一层 <folder>/） ===
    //
    // tar 包内根条目是 "<folder_name>/"（来自 encrypt_folder_archive 的 tar_directory），
    // archive.unpack 会创建 target_dir/<folder_name>/子目录，导致目录层级比加密前多一层。
    // 这里采取策略：先解到 target_dir/<folder_name>/，再把所有内容上移一层到 target_dir/。
    {
        let tar_file = match std::fs::File::open(&tmp_tar) {
            Ok(f) => f,
            Err(e) => {
                emit_phase(&app, "decrypt-progress", &file_name, &path, "error");
                return Err(format!("打开临时 .tar 失败：{}", e));
            }
        };
        let mut archive = tar::Archive::new(std::io::BufReader::new(tar_file));
        if let Err(e) = archive.unpack(&target_dir) {
            emit_phase(&app, "decrypt-progress", &file_name, &path, "error");
            return Err(format!("tar 解包失败：{}", e));
        }
    }
    let _ = std::fs::remove_file(&tmp_tar);

    // 平铺：把 target_dir/<folder_name>/ 内的所有条目上移到 target_dir/
    let inner_root = target_dir.join(&folder_name);
    if inner_root.is_dir() {
        if let Err(e) = flatten_dir(&inner_root, &target_dir) {
            emit_phase(&app, "decrypt-progress", &file_name, &path, "error");
            return Err(format!("平铺目录失败：{}", e));
        }
        // 删除空的 inner_root
        let _ = std::fs::remove_dir_all(&inner_root);
    }

    // === 第四步：用文件夹密码尝试解密解包出的 .cvault 文件 ===
    // 流程假设：用户给同一个密码用于文件密码 + 文件夹密码（最常见）；
    // 若用户使用了不同密码，解密单个 .cvault 文件时仍会用文件密码。
    let cvault_files = collect_cvault_files(&target_dir);
    if cvault_files.is_empty() {
        emit_phase(&app, "decrypt-progress", &file_name, &path, "file_complete");
        return Ok(target_dir.to_string_lossy().to_string());
    }

    let thread_count = clamp_threads(threads);
    let items: Vec<BatchItem> = cvault_files
        .iter()
        .map(|p| BatchItem {
            path: p.to_string_lossy().to_string(),
            size: Some(std::fs::metadata(p).map(|m| m.len()).unwrap_or(0)),
        })
        .collect();

    let app_for_inner = app.clone();
    let inner_results = run_batch(
        "decrypt-progress",
        thread_count,
        items,
        move |item, app| {
            let input = PathBuf::from(&item.path);
            let output = strip_cvault_suffix_path(&input);
            let file_name_inner = input
                .file_name()
                .map(|s| s.to_string_lossy().into_owned())
                .unwrap_or_else(|| item.path.clone());
            let total_bytes = item
                .size
                .unwrap_or_else(|| std::fs::metadata(&input).map(|m| m.len()).unwrap_or(0));
            let cb = FileProgressCb::new(
                app.clone(),
                "decrypt-progress",
                file_name_inner,
                item.path.clone(),
                total_bytes,
            );
            // 用密码池逐个尝试解密；命中后根据 delete_source 决定是否删除 .cvault 副本
            let pool_inner = password_pool.clone();
            let delete_source_inner = delete_source;
            async move {
                let mut last_err: Option<String> = None;
                for pwd in &pool_inner {
                    if pwd.is_empty() {
                        continue;
                    }
                    let decryptor = Decryptor {
                        password: SecuredString::from(pwd.as_str()),
                        output_dir: output.parent().map(|p| p.to_path_buf()),
                        extract_patterns: vec![],
                        keep_encrypted: true,
                    };
                    match decryptor.decrypt_file(&input, &output, &cb).await {
                        Ok(_) => {
                            // 解密成功；若勾选删除源文件，删除 .cvault 副本
                            if delete_source_inner {
                                let _ = std::fs::remove_file(&input);
                            }
                            return Ok(output.to_string_lossy().to_string());
                        }
                        Err(e) => {
                            last_err = Some(e.to_string());
                            let estr = e.to_string();
                            if !estr.contains("密码") && !estr.contains("WrongPassword") && !estr.contains("password") {
                                break;
                            }
                        }
                    }
                }
                Err(last_err.unwrap_or_else(|| "所有候选密码都失败".to_string()))
            }
        },
        app_for_inner,
    )
    .await;

    let failed_paths: Vec<String> = inner_results
        .iter()
        .filter(|r| r.error.is_some())
        .map(|r| r.path.clone())
        .collect();
    if !failed_paths.is_empty() {
        // 部分文件用密码池里所有密码都失败 → 把残留 .cvault 文件交给前端继续处理
        let _ = app.emit(
            "decrypt-folder-archive-partial",
            serde_json::json!({
                "source": path,
                "targetDir": target_dir.to_string_lossy().to_string(),
                "failedFiles": failed_paths,
            }),
        );
    }
    emit_phase(&app, "decrypt-progress", &file_name, &path, "file_complete");
    Ok(target_dir.to_string_lossy().to_string())
}

/// 递归收集目录下所有 .cvault 文件路径
fn collect_cvault_files(root: &std::path::Path) -> Vec<std::path::PathBuf> {
    let mut out = Vec::new();
    if let Ok(rd) = std::fs::read_dir(root) {
        for entry in rd.flatten() {
            let path = entry.path();
            if path.is_dir() {
                out.extend(collect_cvault_files(&path));
            } else if let Some(name) = path.file_name().and_then(|n| n.to_str()) {
                if name.to_ascii_lowercase().ends_with(".zst") {
                    out.push(path);
                }
            }
        }
    }
    out
}

/// 把 src_dir 内的所有条目平铺（移动）到 dst_dir。
/// 若 dst_dir 里已有同名条目，先 rename 让位（避免覆盖用户已有的数据）。
/// src_dir 内可能还有子目录，递归处理。
fn flatten_dir(src_dir: &std::path::Path, dst_dir: &std::path::Path) -> std::io::Result<()> {
    for entry in std::fs::read_dir(src_dir)? {
        let entry = entry?;
        let file_name = entry.file_name();
        let src_path = entry.path();
        let dst_path = dst_dir.join(&file_name);

        if src_path.is_dir() {
            // 目标已有同名目录：递归把 src_path 内的条目并入 dst_path
            if dst_path.exists() && dst_path.is_dir() {
                flatten_dir(&src_path, &dst_path)?;
                // src_path 应该空了，删除
                let _ = std::fs::remove_dir(&src_path);
            } else {
                // 直接把整个目录移过去
                if let Err(e) = std::fs::rename(&src_path, &dst_path) {
                    // 跨卷 rename 失败时退化为 copy + remove
                    std::fs::create_dir_all(&dst_path)?;
                    flatten_dir(&src_path, &dst_path)?;
                    let _ = std::fs::remove_dir_all(&src_path);
                    let _ = e;
                }
            }
        } else {
            // 普通文件：若目标已有同名，先把目标改名让位
            if dst_path.exists() {
                let backup = dst_path.with_extension(
                    dst_path
                        .extension()
                        .map(|e| format!("{}.bak", e.to_string_lossy()))
                        .unwrap_or_else(|| "bak".to_string()),
                );
                let _ = std::fs::rename(&dst_path, &backup);
            }
            if let Err(e) = std::fs::rename(&src_path, &dst_path) {
                std::fs::copy(&src_path, &dst_path)?;
                let _ = std::fs::remove_file(&src_path);
                let _ = e;
            }
        }
    }
    Ok(())
}

#[tauri::command]
pub fn scan_vault_files(dir: String) -> Result<Vec<String>, String> {
    let files = format::scan_vault_files(std::path::Path::new(&dir), true);
    Ok(files.iter().map(|f| f.to_string_lossy().to_string()).collect())
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FolderScanInfo {
    pub file_count: u32,
    pub total_size: u64,
    pub files: Vec<String>,
}

/// 递归枚举目录下所有普通文件（含子目录）
fn walk_all_files(root: &std::path::Path) -> Vec<std::path::PathBuf> {
    let mut out = Vec::new();
    for entry in walkdir::WalkDir::new(root).follow_links(false) {
        if let Ok(e) = entry {
            if e.file_type().is_file() {
                out.push(e.into_path());
            }
        }
    }
    out
}

/// BUG #10 / 真实 BUG：扫描目录并返回文件总数与所有文件大小之和（含子目录）。
/// 该命令用于加密文件夹标签页：用户选择文件夹后，立刻展示列表中
/// 「文件数」与「大小」两列的真实数值。
///
/// 关键：必须枚举目录下**所有**文件（不限 .cvault 后缀），否则对真实
/// 业务目录（如 Captures、Documents）会返回 fileCount=0 / size=0。
#[tauri::command]
pub fn scan_folder_info(dir: String) -> Result<FolderScanInfo, String> {
    let p = std::path::Path::new(&dir);
    if !p.exists() {
        return Err(format!("path not found: {}", p.display()));
    }
    let files = walk_all_files(p);
    let mut total_size: u64 = 0;
    for f in &files {
        if let Ok(meta) = std::fs::metadata(f) {
            total_size = total_size.saturating_add(meta.len());
        }
    }
    Ok(FolderScanInfo {
        file_count: files.len() as u32,
        total_size,
        files: files.iter().map(|f| f.to_string_lossy().to_string()).collect(),
    })
}

/// BUG 修复：历史记录行可点击 → 在资源管理器中打开文件所在目录并定位该文件。
///
/// Windows 使用 `explorer /select,"<path>"`；macOS 使用 `open -R`；Linux 用 `xdg-open`。
/// 如果文件不存在，只打开父目录；如果父目录也不存在则返回错误。
#[tauri::command]
pub fn open_in_explorer(path: String) -> Result<(), String> {
    let p = std::path::PathBuf::from(&path);
    let target = if p.exists() {
        p.clone()
    } else {
        // 文件可能已被删除/移动，但目录也许还在；回退到父目录
        p.parent().map(|x| x.to_path_buf()).unwrap_or_else(|| p.clone())
    };
    if !target.exists() {
        return Err(format!("path not found: {}", target.display()));
    }

    #[cfg(target_os = "windows")]
    {
        // explorer.exe /select,"<path>" 会定位到具体文件
        // 若仅给目录，则只是打开目录
        let arg = if target == p {
            format!("/select,\"{}\"", target.display())
        } else {
            format!("\"{}\"", target.display())
        };
        let cmd = which::which("explorer").unwrap_or_else(|_| std::path::PathBuf::from("explorer.exe"));
        std::process::Command::new(cmd).raw_arg(&arg).spawn().map_err(|e| e.to_string())?;
        return Ok(());
    }

    #[cfg(target_os = "macos")]
    {
        let cmd = which::which("open").map_err(|e| e.to_string())?;
        if target == p {
            std::process::Command::new(cmd).arg("-R").arg(&target).spawn().map_err(|e| e.to_string())?;
        } else {
            std::process::Command::new(cmd).arg(&target).spawn().map_err(|e| e.to_string())?;
        }
        return Ok(());
    }

    #[cfg(all(unix, not(target_os = "macos")))]
    {
        let cmd = which::which("xdg-open").map_err(|e| e.to_string())?;
        std::process::Command::new(cmd).arg(&target).spawn().map_err(|e| e.to_string())?;
        return Ok(());
    }
}

/// 递归删除目录（含其下所有文件）或单个文件。
/// 用于加密完成后自动删除用户选择的源文件夹。
#[tauri::command]
pub fn remove_path_recursive(path: String) -> Result<(), String> {
    let p = std::path::PathBuf::from(&path);
    if !p.exists() {
        return Ok(()); // 不存在视为成功
    }
    if p.is_dir() {
        std::fs::remove_dir_all(&p).map_err(|e| format!("删除目录 {} 失败：{}", p.display(), e))?;
    } else {
        std::fs::remove_file(&p).map_err(|e| format!("删除文件 {} 失败：{}", p.display(), e))?;
    }
    Ok(())
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FileMeta {
    pub size: u64,
    pub is_dir: bool,
}

#[tauri::command]
pub fn get_file_meta(path: String) -> Result<FileMeta, String> {
    let p = std::path::Path::new(&path);
    let meta = std::fs::metadata(p).map_err(|e| e.to_string())?;
    Ok(FileMeta { size: meta.len(), is_dir: meta.is_dir() })
}

#[derive(Deserialize)]
pub struct BatchItem {
    pub path: String,
    #[serde(default)]
    pub size: Option<u64>,
}

#[derive(Serialize)]
pub struct BatchItemResult {
    pub path: String,
    pub output: Option<String>,
    pub error: Option<String>,
}

/// 并行批量调度，限流到 thread_count。
/// `event` 用于上报进度（encrypt/decrypt 不同）。
/// 异步版：使用 tokio::sync::Semaphore，避免在 sync 闭包里调用 async API 导致 runtime panic。
async fn run_batch<F, Fut>(
    event: &'static str,
    thread_count: usize,
    files: Vec<BatchItem>,
    work: F,
    app: AppHandle,
) -> Vec<BatchItemResult>
where
    F: Fn(BatchItem, AppHandle) -> Fut + Send + Sync + 'static,
    Fut: std::future::Future<Output = Result<String, String>> + Send,
{
    let sem = Arc::new(tokio::sync::Semaphore::new(thread_count.max(1)));
    let work = Arc::new(work);
    let results_arc: Arc<tokio::sync::Mutex<Vec<BatchItemResult>>> =
        Arc::new(tokio::sync::Mutex::new(Vec::with_capacity(files.len())));

    let mut tasks = Vec::with_capacity(files.len());
    for item in files.into_iter() {
        let sem = sem.clone();
        let work = work.clone();
        let app = app.clone();
        let results_arc = results_arc.clone();
        tasks.push(tokio::spawn(async move {
            // 信号量超时：避免 task 永远等信号量
            let _permit = match tokio::time::timeout(
                OVERALL_TIMEOUT,
                sem.acquire_owned(),
            )
            .await
            {
                Ok(Ok(p)) => p,
                Ok(Err(_)) => return, // semaphore 关闭
                Err(_) => return,    // 信号量超时，丢弃任务
            };
            let path = item.path.clone();
            let file_name = std::path::Path::new(&path)
                .file_name()
                .map(|s| s.to_string_lossy().into_owned())
                .unwrap_or_else(|| path.clone());

            emit_phase(&app, event, &file_name, &path, "start");
            // 单文件操作超时包装：避免单个文件卡死整个批次
            let res = with_io_timeout(&file_name, work(item, app.clone())).await;
            let result = match res {
                Ok(out) => {
                    emit_phase(&app, event, &file_name, &path, "file_complete");
                    BatchItemResult { path: path.clone(), output: Some(out), error: None }
                }
                Err(e) => {
                    let _ = app.emit(
                        event,
                        FileErrorEvent {
                            file: file_name.clone(),
                            path: path.clone(),
                            error: e.clone(),
                        }
                        .into_progress(),
                    );
                    BatchItemResult { path: path.clone(), output: None, error: Some(e) }
                }
            };
            results_arc.lock().await.push(result);
        }));
    }
    // 等所有 task 时也加超时：超时则放弃剩余任务并返回当前结果
    let join_all = futures::future::join_all(tasks);
    let _ = tokio::time::timeout(OVERALL_TIMEOUT, join_all).await;

    let mut v = Arc::try_unwrap(results_arc)
        .ok()
        .and_then(|m| Some(m.into_inner()))
        .unwrap_or_default();
    v.sort_by(|a, b| a.path.cmp(&b.path));
    v
}

#[tauri::command]
pub async fn encrypt_files_batch(
    files: Vec<BatchItem>,
    password: String,
    threads: Option<u32>,
    delete_source: Option<bool>,
    output_dir: Option<String>,
    app: AppHandle,
) -> Result<Vec<BatchItemResult>, String> {
    let thread_count = clamp_threads(threads);
    let delete_source_flag = delete_source.unwrap_or(false);
    let output_dir_flag = output_dir
        .as_deref()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());

    let app_for_task = app.clone();
    let result = run_batch(
        "encrypt-progress",
        thread_count,
        files,
        move |item, app| {
            let input = PathBuf::from(&item.path);
            let output = match &output_dir_flag {
                Some(dir) => {
                    let name = input
                        .file_name()
                        .map(|s| append_cvault_suffix(s))
                        .unwrap_or_else(|| std::ffi::OsString::from("output.zst"));
                    let mut out = PathBuf::from(dir);
                    out.push(name);
                    out
                }
                None => append_cvault_suffix_path(&input),
            };
            let total_bytes = item
                .size
                .unwrap_or_else(|| std::fs::metadata(&input).map(|m| m.len()).unwrap_or(0));
            let file_name = input
                .file_name()
                .map(|s| s.to_string_lossy().into_owned())
                .unwrap_or_else(|| item.path.clone());
            let cb = FileProgressCb::new(
                app.clone(),
                "encrypt-progress",
                file_name,
                item.path.clone(),
                total_bytes,
            );
            let encryptor = Encryptor {
                // SecuredString 没有 Clone API；cipher 实际是 zeroize-on-drop，
                // 每次新建确保 ownership 干净。
                password: SecuredString::from(password.as_str()),
                compression_level: 0,
                delete_source: delete_source_flag,
                no_backup: true, // 不在源目录残留 .bak 文件
                thread_count,    // 多线程压缩（设置标签页里设的线程数）
                exclude_patterns: vec![],
            };
            async move {
                encryptor
                    .encrypt_file(&input, &output, &cb)
                    .await
                    .map(|_| output.to_string_lossy().to_string())
                    .map_err(|e| e.to_string())
            }
        },
        app_for_task,
    )
    .await;
    Ok(result)
}

#[tauri::command]
pub async fn decrypt_files_batch(
    files: Vec<BatchItem>,
    // 候选密码列表（来自密码池），按顺序尝试；
    // 也兼容旧的单个 `password` 字段以保证 API 向后兼容。
    passwords: Option<Vec<String>>,
    password: Option<String>,
    threads: Option<u32>,
    delete_source: Option<bool>,
    output_dir: Option<String>,
    app: AppHandle,
) -> Result<Vec<BatchItemResult>, String> {
    let thread_count = clamp_threads(threads);
    let delete_source_flag = delete_source.unwrap_or(false);
    let output_dir_flag = output_dir
        .as_deref()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());

    // 构造候选密码列表：优先 passwords；回退 password（兼容旧调用）
    let mut candidates: Vec<String> = if let Some(list) = passwords {
        list.into_iter().filter(|s| !s.is_empty()).collect()
    } else {
        Vec::new()
    };
    if let Some(p) = password {
        if !p.is_empty() && !candidates.iter().any(|c| c == &p) {
            candidates.insert(0, p);
        }
    }
    if candidates.is_empty() {
        return Err("密码池为空".to_string());
    }

    // 文件夹压缩加密包（.zstd.cvault）走专用解密流程：
    //   .zstd.cvault → 解密 → .zstd → zstd 解压 → .tar → tar 解包 → 文件夹
    //   → 对每个 .cvault 文件再用候选密码尝试解密
    // 先把这些特殊文件预先处理，普通 .cvault 文件继续走原有批量解密
    // 同时检测压缩包（zip/rar/7z）和加密压缩包（.zip.cvault 等）
    let mut archive_results: Vec<BatchItemResult> = Vec::new();
    let mut normal_files: Vec<BatchItem> = Vec::new();
    for item in files.into_iter() {
        let input = PathBuf::from(&item.path);
        if is_zstd_cvault(&input) {
            // decrypt_folder_archive 内部会用密码池逐个尝试
            let res = decrypt_folder_archive(
                item.path.clone(),
                candidates.clone(),
                output_dir_flag.clone(),
                Some(threads.unwrap_or(0)),
                vec![],
                true,  // keep_encrypted（内层 .cvault 由内层 delete_source_flag 控制）
                delete_source_flag,
                app.clone(),
            )
            .await;
            // 成功后根据 delete_source_flag 删除列表中的 .zstd.cvault 源文件
            if res.is_ok() && delete_source_flag {
                let src = PathBuf::from(&item.path);
                if let Err(e) = std::fs::remove_file(&src) {
                    eprintln!("[warn] 删除源文件失败：{} ({})", src.display(), e);
                }
            }
            // 解出的目录路径作为 output，让前端能正确计入"成功"
            let out_path = match &res {
                Ok(p) => Some(p.clone()),
                Err(_) => None,
            };
            match res {
                Ok(_) => archive_results.push(BatchItemResult {
                    path: item.path.clone(),
                    output: out_path,
                    error: None,
                }),
                Err(e) => archive_results.push(BatchItemResult {
                    path: item.path.clone(),
                    output: None,
                    error: Some(e),
                }),
            }
        } else if let Some(arc_type) = detect_archive_type(&input) {
            // 原生压缩包（zip/rar/7z）：直接用密码池轮询解压
            let file_name = input
                .file_name()
                .map(|s| s.to_string_lossy().into_owned())
                .unwrap_or_else(|| item.path.clone());
            emit_phase(&app, "decrypt-progress", &file_name, &item.path, "start");

            // 输出目录：output_dir/<archive_name_without_ext>/
            let base_name = input
                .file_stem()
                .map(|s| s.to_string_lossy().into_owned())
                .unwrap_or_else(|| "output".to_string());
            let target_dir = match &output_dir_flag {
                Some(dir) => PathBuf::from(dir).join(&base_name),
                None => input
                    .parent()
                    .map(|p| p.join(&base_name))
                    .unwrap_or_else(|| PathBuf::from(&base_name)),
            };

            let res = extract_archive_with_password_pool(
                &input,
                arc_type,
                &candidates,
                &target_dir,
            )
            .await;

            // 成功后根据 delete_source_flag 删除源压缩包
            if res.is_ok() && delete_source_flag {
                let _ = std::fs::remove_file(&input);
            }

            let out_path = match &res {
                Ok(p) => Some(p.clone()),
                Err(_) => None,
            };
            match res {
                Ok(_) => {
                    emit_phase(&app, "decrypt-progress", &file_name, &item.path, "file_complete");
                    archive_results.push(BatchItemResult {
                        path: item.path.clone(),
                        output: out_path,
                        error: None,
                    });
                }
                Err(e) => {
                    emit_phase(&app, "decrypt-progress", &file_name, &item.path, "error");
                    archive_results.push(BatchItemResult {
                        path: item.path.clone(),
                        output: None,
                        error: Some(e),
                    });
                }
            }
        } else if let Some(arc_type) = detect_encrypted_archive(&input) {
            // 加密压缩包（.zip.cvault 等）：先解密 .cvault 外层，再解压
            let file_name = input
                .file_name()
                .map(|s| s.to_string_lossy().into_owned())
                .unwrap_or_else(|| item.path.clone());

            // 输出目录：output_dir/<archive_name_without_exts>/
            let base_name = strip_cvault_suffix_os(
                input
                    .file_name()
                    .unwrap_or_else(|| std::ffi::OsStr::new("")),
            );
            let base_name = PathBuf::from(base_name)
                .file_stem()
                .map(|s| s.to_string_lossy().into_owned())
                .unwrap_or_else(|| "output".to_string());
            let target_dir = match &output_dir_flag {
                Some(dir) => PathBuf::from(dir).join(&base_name),
                None => input
                    .parent()
                    .map(|p| p.join(&base_name))
                    .unwrap_or_else(|| PathBuf::from(&base_name)),
            };

            let res = decrypt_and_extract_archive(
                &input,
                arc_type,
                &candidates,
                &target_dir,
                delete_source_flag,
                &app,
                &file_name,
                &item.path,
            )
            .await;

            let out_path = match &res {
                Ok(p) => Some(p.clone()),
                Err(_) => None,
            };
            match res {
                Ok(_) => archive_results.push(BatchItemResult {
                    path: item.path.clone(),
                    output: out_path,
                    error: None,
                }),
                Err(e) => archive_results.push(BatchItemResult {
                    path: item.path.clone(),
                    output: None,
                    error: Some(e),
                }),
            }
        } else {
            normal_files.push(item);
        }
    }
    let files = normal_files;
    // 若没有普通文件，直接返回归档的结果
    if files.is_empty() {
        return Ok(archive_results);
    }

    let app_for_task = app.clone();
    let result = run_batch(
        "decrypt-progress",
        thread_count,
        files,
        move |item, app| {
            let input = PathBuf::from(&item.path);
            let output = match &output_dir_flag {
                Some(dir) => {
                    let default_output = strip_cvault_suffix_path(&input);
                    let name = default_output.file_name().unwrap_or_default();
                    let mut out = PathBuf::from(dir);
                    out.push(name);
                    out
                }
                None => strip_cvault_suffix_path(&input),
            };
            let total_bytes = item
                .size
                .unwrap_or_else(|| std::fs::metadata(&input).map(|m| m.len()).unwrap_or(0));
            let file_name = input
                .file_name()
                .map(|s| s.to_string_lossy().into_owned())
                .unwrap_or_else(|| item.path.clone());
            let cb = FileProgressCb::new(
                app.clone(),
                "decrypt-progress",
                file_name,
                item.path.clone(),
                total_bytes,
            );
            // 自动尝试候选密码：每个文件从池中按顺序试，命中即可
            let candidates = candidates.clone();
            async move {
                let mut last_err: Option<String> = None;
                for pwd in &candidates {
                    let decryptor = Decryptor {
                        password: SecuredString::from(pwd.as_str()),
                        output_dir: output.parent().map(|p| p.to_path_buf()),
                        extract_patterns: vec![],
                        keep_encrypted: !delete_source_flag,
                    };
                    match decryptor.decrypt_file(&input, &output, &cb).await {
                        Ok(_) => {
                            return Ok(output.to_string_lossy().to_string());
                        }
                        Err(e) => {
                            last_err = Some(e.to_string());
                            // 密码错误时继续试下一个；其它错误（如文件不存在）直接退出
                            let estr = e.to_string();
                            if !estr.contains("密码") && !estr.contains("WrongPassword") && !estr.contains("password") {
                                break;
                            }
                        }
                    }
                }
                Err(last_err.unwrap_or_else(|| "所有候选密码都失败".to_string()))
            }
        },
        app_for_task,
    )
    .await;
    // 把文件夹压缩加密包的结果合并到普通 .cvault 解密结果后返回
    let mut merged = archive_results;
    merged.extend(result);
    Ok(merged)
}

// 单次文件夹加密（保留旧签名/调用，仅文件级别进度）
#[tauri::command]
pub async fn encrypt_folder(
    folder_path: String,
    password: String,
    compression: Option<u8>,
    threads: Option<u32>,
    delete_source: Option<bool>,
    folder_password: Option<String>,
    app: AppHandle,
) -> Result<String, String> {
    let input = PathBuf::from(&folder_path);
    let thread_count = clamp_threads(threads);
    let _ = folder_password;
    let output = append_cvault_suffix_path(&input);

    // 文件夹尺寸（取目录估算）
    let total_bytes = walk_dir_size(&input);
    let file_name = input
        .file_name()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| folder_path.clone());

    emit_phase(&app, "encrypt-progress", &file_name, &folder_path, "start");
    let encryptor = Encryptor {
        password: SecuredString::from(password),
        compression_level: compression.unwrap_or(9).clamp(1, 22),
        delete_source: delete_source.unwrap_or(false),
        no_backup: true, // 不在源目录残留 .bak 文件
        thread_count,
        exclude_patterns: vec![],
    };
    let cb = FileProgressCb::new(
        app.clone(),
        "encrypt-progress",
        file_name.clone(),
        folder_path.clone(),
        total_bytes,
    );
    match encryptor.encrypt_file(&input, &output, &cb).await {
        Ok(_) => {
            emit_phase(&app, "encrypt-progress", &file_name, &folder_path, "file_complete");
            Ok(output.to_string_lossy().to_string())
        }
        Err(e) => {
            emit_phase(&app, "encrypt-progress", &file_name, &folder_path, "error");
            Err(e.to_string())
        }
    }
}

#[derive(Serialize)]
pub struct FolderItemResult {
    pub path: String,
    pub output: Option<String>,
    pub error: Option<String>,
    pub file_count: u32,
}

/// 文件夹级别进度聚合器：累加所有文件的 bytes_processed，
/// 周期性发出以「文件夹路径」为 key 的 progress 事件给前端，
/// 使前端列表（按 folder path 索引）能正确显示进度。
struct FolderProgressAggregator {
    app: AppHandle,
    folder_path: String,
    folder_name: String,
    total: u64,
    bytes: AtomicU64,
}

impl FolderProgressAggregator {
    fn new(app: AppHandle, folder_path: String, folder_name: String, total: u64) -> Self {
        Self {
            app,
            folder_path,
            folder_name,
            total,
            bytes: AtomicU64::new(0),
        }
    }
    fn add(&self, n: u64) {
        if n == 0 { return; }
        // BUG 修复：只 fetch_add 一次，不重复相加
        self.bytes.fetch_add(n, Ordering::Relaxed);
        let b = self.bytes.load(Ordering::Relaxed);
        let _ = self.app.emit(
            "encrypt-progress",
            FileProgress {
                phase: "progress",
                file: self.folder_name.clone(),
                path: self.folder_path.clone(),
                bytes: b,
                total: self.total,
            },
        );
    }
}

/// 加密文件夹：扫描所有文件，并行（thread_count 任务）加密每个；
/// 文件夹作为一个整体事件提交，最终上报 start / file_complete / error。
///
/// `overwrite_in_place` 为 true 时：每个文件直接被加密覆盖到原路径（output == input），
/// 实现"二次加密"——文件仍以同名存在，但内容已被新密码重新加密。
/// 这是用户 BUG #2 的两遍加密实现中第二遍所需：保留 `<name>.cvault` 单后缀。
#[tauri::command]
pub async fn encrypt_folder_batch(
    folder_path: String,
    password: String,
    compression: Option<u8>,
    threads: Option<u32>,
    delete_source: Option<bool>,
    output_dir: Option<String>,
    overwrite_in_place: Option<bool>,
    app: AppHandle,
) -> Result<FolderItemResult, String> {
    let thread_count = clamp_threads(threads);
    let delete_source_flag = delete_source.unwrap_or(false);
    let compression_level = compression.unwrap_or(9).clamp(1, 22);
    let password_str = password.clone();
    let output_dir_flag = output_dir
        .as_deref()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());
    let overwrite = overwrite_in_place.unwrap_or(false);

    let folder_pb = std::path::PathBuf::from(&folder_path);
    let folder_name = folder_pb
        .file_name()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| folder_path.clone());

    emit_phase(&app, "encrypt-progress", &folder_name, &folder_path, "start");

    let files: Vec<BatchItem> = match tokio::task::spawn_blocking({
        let p = folder_pb.clone();
        move || -> Result<Vec<BatchItem>, String> {
            // BUG 修复：必须枚举目录下**所有**文件（含任意后缀），
            // 不能只找 .cvault，否则对真实业务目录会扫描出 0 个文件，
            // 加密进度一直卡在 0%。
            let scan = walk_all_files(&p);
            let mut items = Vec::with_capacity(scan.len());
            for f in scan {
                let sz = std::fs::metadata(&f).map(|m| m.len()).unwrap_or(0);
                items.push(BatchItem { path: f.to_string_lossy().to_string(), size: Some(sz) });
            }
            Ok(items)
        }
    })
    .await
    .map_err(|e| format!("scan join: {e}"))?
    {
        Ok(v) => v,
        Err(e) => {
            emit_phase(&app, "encrypt-progress", &folder_name, &folder_path, "error");
            return Err(e);
        }
    };

    let file_count = files.len() as u32;

    // 计算文件夹总字节数（用于进度条）
    let folder_total_bytes: u64 = files.iter().map(|f| f.size.unwrap_or(0)).sum();

    let app_for_task = app.clone();
    let folder_name_inner = folder_name.clone();
    let folder_path_inner = folder_path.clone();
    // 文件夹级进度聚合器：所有文件并行加密时，累加 bytes 并 emit 给前端
    let aggregator = Arc::new(FolderProgressAggregator::new(
        app_for_task.clone(),
        folder_path_inner.clone(),
        folder_name_inner.clone(),
        folder_total_bytes,
    ));
    let agg_for_closure = aggregator.clone();
    let results = run_batch(
        "encrypt-progress",
        thread_count,
        files,
        move |item, app| {
            let input = PathBuf::from(&item.path);
            let output = if overwrite {
                // 二次加密：覆盖原路径，保留 `<name>.cvault` 单后缀
                input.clone()
            } else {
                match &output_dir_flag {
                    Some(dir) => {
                        let name = input
                            .file_name()
                            .map(|s| append_cvault_suffix(s))
                            .unwrap_or_else(|| std::ffi::OsString::from("output.zst"));
                        let mut out = PathBuf::from(dir);
                        out.push(name);
                        out
                    }
                    None => append_cvault_suffix_path(&input),
                }
            };
            let total_bytes = item
                .size
                .unwrap_or_else(|| std::fs::metadata(&input).map(|m| m.len()).unwrap_or(0));
            let file_name = input
                .file_name()
                .map(|s| s.to_string_lossy().into_owned())
                .unwrap_or_else(|| item.path.clone());
            let cb = FileProgressCb::new(
                app.clone(),
                "encrypt-progress",
                file_name,
                item.path.clone(),
                total_bytes,
            );
            let agg = agg_for_closure.clone();
            // 复合回调：把单个文件的 on_progress 累加到文件夹级聚合器
            struct FolderFileCb {
                inner: FileProgressCb,
                agg: Arc<FolderProgressAggregator>,
            }
            impl crypto_core::ProgressCallback for FolderFileCb {
                fn on_start(&self, total: u64, files: u32) { self.inner.on_start(total, files); }
                fn on_progress(&self, bytes: u64, cur: &str) {
                    self.agg.add(bytes);
                    self.inner.on_progress(bytes, cur);
                }
                fn on_file_complete(&self, f: &str) { self.inner.on_file_complete(f); }
                fn on_complete(&self) { self.inner.on_complete(); }
                fn on_error(&self, e: &crypto_core::VaultError) { self.inner.on_error(e); }
            }
            let cb = FolderFileCb { inner: cb, agg };
            let encryptor = Encryptor {
                password: SecuredString::from(password_str.as_str()),
                compression_level,
                delete_source: delete_source_flag,
                no_backup: true, // 不在文件夹内残留 .bak 文件
                thread_count,    // 多线程压缩（设置标签页里设的线程数）
                exclude_patterns: vec![],
            };
            async move {
                encryptor
                    .encrypt_file(&input, &output, &cb)
                    .await
                    .map(|_| output.to_string_lossy().to_string())
                    .map_err(|e| format!("加密文件 {} 失败：{}", input.display(), e))
            }
        },
        app_for_task,
    )
    .await;

    let any_err = results.iter().find_map(|r| r.error.clone());
    if let Some(e) = any_err {
        emit_phase(&app, "encrypt-progress", &folder_name_inner, &folder_path_inner, "error");
        return Ok(FolderItemResult { path: folder_path, output: None, error: Some(e), file_count });
    }
    emit_phase(&app, "encrypt-progress", &folder_name_inner, &folder_path_inner, "file_complete");
    let output_path = if overwrite {
        // 二次加密：输出路径 = 输入文件夹（已被原地加密）
        folder_path.clone()
    } else {
        append_cvault_suffix_path(std::path::Path::new(&folder_path_inner))
            .to_string_lossy()
            .into_owned()
    };
    Ok(FolderItemResult {
        path: folder_path,
        output: Some(output_path),
        error: None,
        file_count,
    })
}

/// 加密文件夹 → 打包为 tar → 用 folder-password 加密 tar 包 → 输出单个 `<folder>.cvault`。
///
/// 这是 BUG #10 / 用户最新需求的两遍流程中的第二遍：
/// 1. 把 `folder_path`（含子目录，已含 pass1 加密后的 `.cvault` 文件）打包为 tar 流
/// 2. 用 `password`（文件夹密码）加密 tar 流
/// 3. 输出到 `output_path`（通常是 `<folder>.cvault`）
///
/// 与 `encrypt_folder_batch` 的区别：本命令产生**单个文件**输出，
/// 而不是 N 个 `<name>.cvault` 文件。
#[tauri::command]
pub async fn encrypt_folder_archive(
    folder_path: String,
    password: String,
    output_path: Option<String>,
    output_dir: Option<String>,
    compression_level: Option<u8>,
    threads: Option<u32>,
    app: AppHandle,
) -> Result<String, String> {
    let folder_pb = std::path::PathBuf::from(&folder_path);
    if !folder_pb.is_dir() {
        return Err(format!("not a directory: {}", folder_pb.display()));
    }
    let folder_name = folder_pb
        .file_name()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| folder_path.clone());

    // 输出路径：
    //   优先 output_path（绝对路径含文件名）
    //   再 output_dir（仅目录）+ <folder>.zstd.cvault
    //   最后默认到 <folder>.zstd.cvault（与选择文件夹同目录）
    //
    // 使用 .zstd.cvault 双后缀是为了：
    //   - .cvault 标识加密格式
    //   - .zstd 标识内部是 zstd 压缩后的 tar 归档；
    //     解密后得到 <folder>.zstd 文件，可被 7-Zip 等压缩程序识别
    let output = if let Some(p) = output_path.filter(|s| !s.is_empty()) {
        PathBuf::from(p)
    } else if let Some(dir) = output_dir.filter(|s| !s.is_empty()) {
        let mut out = PathBuf::from(dir);
        out.push(format!("{}.zstd.zst", folder_name));
        out
    } else {
        let mut out = folder_pb.clone();
        out.set_file_name(format!("{}.zstd.zst", folder_name));
        out
    };

    // 1. 计算源目录总大小（用于进度）
    let total_bytes = walk_dir_size(&folder_pb);

    // 2. 用 tmp 文件中转：tar → Encryptor::encrypt_file
    let unique = format!(
        "cvault-archive-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_millis()
    );
    let tmp_tar = std::env::temp_dir().join(format!("{}.tar", unique));

    let folder_for_tar = folder_pb.clone();
    let folder_name_for_tar = folder_name.clone();
    let tar_path = tmp_tar.clone();
    let app_for_tar_progress = app.clone();
    let folder_path_for_progress = folder_path.clone();
    let folder_name_for_progress = folder_name.clone();
    let total_bytes_for_progress = total_bytes;
    // 用 std::sync::mpsc 把 tar 进度从同步线程传到 async 上下文，emit 给前端
    let (tx, rx) = std::sync::mpsc::channel::<u64>();
    let tar_app = app_for_tar_progress.clone();
    let tar_folder_name = folder_name_for_progress.clone();
    let tar_folder_path = folder_path_for_progress.clone();
    let tar_total = total_bytes_for_progress;
    let progress_task = tokio::spawn(async move {
        let mut last: u64 = 0;
        let mut last_emit = std::time::Instant::now() - std::time::Duration::from_millis(100);
        while let Ok(written) = rx.recv() {
            if written > last { last = written; }
            // 节流：50ms 才发一次 emit；避免 1000 文件夹的 UI 风暴
            if last_emit.elapsed().as_millis() < 50 { continue; }
            last_emit = std::time::Instant::now();
            let _ = tar_app.emit(
                "encrypt-progress",
                FileProgress {
                    phase: "progress",
                    file: tar_folder_name.clone(),
                    path: tar_folder_path.clone(),
                    bytes: last,
                    total: tar_total,
                },
            );
        }
        // 最终一次：确保 tar 阶段结束时进度 = total（视觉上从 0% 跳到 100%）
        let _ = tar_app.emit(
            "encrypt-progress",
            FileProgress {
                phase: "progress",
                file: tar_folder_name.clone(),
                path: tar_folder_path.clone(),
                bytes: tar_total,
                total: tar_total,
            },
        );
    });
    let tar_result = tokio::time::timeout(
        OVERALL_TIMEOUT,
        tokio::task::spawn_blocking(move || -> Result<u64, String> {
            let f = std::fs::File::create(&tar_path).map_err(|e| e.to_string())?;
            let mut progress_cb = |written: u64| {
                let _ = tx.send(written);
            };
            crypto_core::format::tar_directory(
                &folder_for_tar,
                &folder_name_for_tar,
                &mut std::io::BufWriter::new(f),
                Some(&mut progress_cb),
            )
            .map_err(|e| e.to_string())?;
            let _ = progress_cb; // 关闭 channel
            let sz = std::fs::metadata(&tar_path).map(|m| m.len()).unwrap_or(0);
            Ok(sz)
        }),
    )
    .await
    .map_err(|_| "tar 打包超时（>12小时），目录过大或磁盘 IO 卡死".to_string())?
    .map_err(|e| format!("tar join: {}", e))?;
    let _ = progress_task.await;

    let tar_size = match tar_result {
        Ok(s) => s,
        Err(e) => {
            let _ = std::fs::remove_file(&tmp_tar);
            emit_phase(&app, "encrypt-progress", &folder_name, &folder_path, "error");
            return Err(e);
        }
    };
    println!(
        "[encrypt_folder_archive] {}: tar={} bytes (total source={} bytes), encrypting with folder-password…",
        folder_name, tar_size, total_bytes
    );

    emit_phase(&app, "encrypt-progress", &folder_name, &folder_path, "start");
    // 用源目录总字节数作为分母，让 tar 阶段（写满 total_bytes）
    // 与加密阶段（写满 total_bytes）的百分比连续，不会跳变。
    let cb = FileProgressCb::new(
        app.clone(),
        "encrypt-progress",
        folder_name.clone(),
        folder_path.clone(),
        total_bytes, // 不是 tar_size；保持和 tar 阶段一致的分母
    );
    let enc = Encryptor {
        password: SecuredString::from(password.as_str()),
        compression_level: compression_level.unwrap_or(9).clamp(1, 22),
        delete_source: false,
        no_backup: true,
        thread_count: clamp_threads(threads), // 多线程压缩（设置标签页里设的线程数）
        exclude_patterns: vec![],
    };
    let encrypt_result = with_io_timeout(&folder_name, async {
        enc.encrypt_file(&tmp_tar, &output, &cb)
            .await
            .map_err(|e| e.to_string())
    })
    .await;

    // 3. 清理 tmp
    let _ = std::fs::remove_file(&tmp_tar);

    match encrypt_result {
        Ok(_) => {
            emit_phase(&app, "encrypt-progress", &folder_name, &folder_path, "file_complete");
            Ok(output.to_string_lossy().to_string())
        }
        Err(e) => {
            emit_phase(&app, "encrypt-progress", &folder_name, &folder_path, "error");
            Err(e.to_string())
        }
    }
}

fn walk_dir_size(p: &std::path::Path) -> u64 {
    let mut total = 0u64;
    if let Ok(rd) = std::fs::read_dir(p) {
        for entry in rd.flatten() {
            let path = entry.path();
            if path.is_dir() {
                total += walk_dir_size(&path);
            } else if let Ok(meta) = entry.metadata() {
                total += meta.len();
            }
        }
    }
    total
}

// ============================================================
// 压缩包格式检测与密码轮询解压
// ============================================================

/// 压缩包格式类型
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ArchiveType {
    Zip,
    Rar,
    SevenZ,
}

/// 检测文件是否为支持的压缩包格式（无 .cvault 后缀的原始压缩包）
/// 返回 Some(ArchiveType) 表示是压缩包，None 表示不是
fn detect_archive_type(path: &std::path::Path) -> Option<ArchiveType> {
    let ext = path.extension()?.to_str()?.to_ascii_lowercase();
    match ext.as_str() {
        "zip" => Some(ArchiveType::Zip),
        "rar" => Some(ArchiveType::Rar),
        "7z" => Some(ArchiveType::SevenZ),
        _ => None,
    }
}

/// 检测文件是否为 .zst 加密的压缩包
/// 例如 photos.zip.zst → Some(ArchiveType::Zip)
fn detect_encrypted_archive(path: &std::path::Path) -> Option<ArchiveType> {
    let name = path.file_name()?.to_str()?;
    let lower = name.to_ascii_lowercase();
    if !lower.ends_with(".zst") {
        return None;
    }
    // 去掉 .zst 后缀，检测原始扩展名
    let base = &lower[..lower.len() - 4]; // 去掉 ".zst"
    if base.ends_with(".zip") {
        Some(ArchiveType::Zip)
    } else if base.ends_with(".rar") {
        Some(ArchiveType::Rar)
    } else if base.ends_with(".7z") {
        Some(ArchiveType::SevenZ)
    } else {
        None
    }
}

/// 剥掉文件名末尾的 .zst 后缀（大小写不敏感），返回新的 OsString
fn strip_cvault_suffix_os(name: &std::ffi::OsStr) -> std::ffi::OsString {
    if let Some(s) = name.to_str() {
        let lower = s.to_ascii_lowercase();
        if lower.ends_with(".zst") && s.len() > 4 {
            return std::ffi::OsString::from(&s[..s.len() - 4]);
        }
    }
    name.to_os_string()
}

/// 用密码池轮询尝试解压压缩包到目标目录
/// 成功返回 Ok(目标目录路径)，所有密码都失败返回 Err
async fn extract_archive_with_password_pool(
    archive_path: &std::path::Path,
    archive_type: ArchiveType,
    passwords: &[String],
    output_dir: &std::path::Path,
) -> Result<String, String> {
    if passwords.is_empty() {
        return Err("密码池为空".to_string());
    }
    if let Err(e) = std::fs::create_dir_all(output_dir) {
        return Err(format!("创建输出目录失败：{}", e));
    }

    let mut last_err: Option<String> = None;
    for pwd in passwords {
        if pwd.is_empty() {
            continue;
        }
        let result = match archive_type {
            ArchiveType::Zip => extract_zip_with_password(archive_path, pwd, output_dir),
            ArchiveType::Rar => extract_rar_with_password(archive_path, pwd, output_dir),
            ArchiveType::SevenZ => extract_7z_with_password(archive_path, pwd, output_dir),
        };
        match result {
            Ok(_) => return Ok(output_dir.to_string_lossy().to_string()),
            Err(e) => {
                last_err = Some(e);
            }
        }
    }
    Err(last_err.unwrap_or_else(|| "所有候选密码都失败".to_string()))
}

/// 用密码解压 ZIP 文件
fn extract_zip_with_password(
    archive_path: &std::path::Path,
    password: &str,
    output_dir: &std::path::Path,
) -> Result<(), String> {
    let file = std::fs::File::open(archive_path)
        .map_err(|e| format!("打开 ZIP 文件失败：{}", e))?;
    let mut archive = zip::ZipArchive::new(file)
        .map_err(|e| format!("读取 ZIP 归档失败：{}", e))?;

    for i in 0..archive.len() {
        let mut entry = archive.by_index_decrypt(i, password.as_bytes())
            .map_err(|e| {
                // 密码错误 → 统一为密码错误信息
                let estr = e.to_string();
                if estr.contains("password") || estr.contains("Password") {
                    "密码错误".to_string()
                } else {
                    estr
                }
            })?;
        let name = entry.name().to_string();
        let outpath = output_dir.join(&name);
        if entry.is_dir() {
            std::fs::create_dir_all(&outpath)
                .map_err(|e| format!("创建目录 {} 失败：{}", outpath.display(), e))?;
        } else {
            if let Some(parent) = outpath.parent() {
                std::fs::create_dir_all(parent)
                    .map_err(|e| format!("创建父目录失败：{}", e))?;
            }
            let mut outfile = std::fs::File::create(&outpath)
                .map_err(|e| format!("创建文件 {} 失败：{}", outpath.display(), e))?;
            std::io::copy(&mut entry, &mut outfile)
                .map_err(|e| format!("写入文件 {} 失败：{}", outpath.display(), e))?;
        }
    }
    Ok(())
}

/// 用密码解压 RAR 文件（支持 RAR4 和 RAR5）
fn extract_rar_with_password(
    archive_path: &std::path::Path,
    password: &str,
    output_dir: &std::path::Path,
) -> Result<(), String> {
    let archive = unrar_ng::Archive::with_password(archive_path, password.as_bytes());
    let open_archive = archive
        .open_for_processing()
        .map_err(|e| format!("打开 RAR 归档失败：{}", e))?;
    open_archive
        .extract_all(output_dir)
        .map_err(|e| {
            let estr = e.to_string();
            if estr.contains("password") || estr.contains("Password")
                || estr.contains("EREC_MISSING") || estr.contains("BROKEN")
            {
                "密码错误".to_string()
            } else {
                estr
            }
        })?;
    Ok(())
}

/// 用密码解压 7Z 文件
fn extract_7z_with_password(
    archive_path: &std::path::Path,
    password: &str,
    output_dir: &std::path::Path,
) -> Result<(), String> {
    let pwd = sevenz_rust::Password::from(password);
    let mut sz = sevenz_rust::SevenZReader::open(archive_path, pwd)
        .map_err(|e| {
            let estr = e.to_string();
            if estr.contains("password") || estr.contains("Password")
                || estr.contains("key") || estr.contains("Wrong")
            {
                "密码错误".to_string()
            } else {
                format!("打开 7Z 归档失败：{}", estr)
            }
        })?;
    sz.for_each_entries(|entry, reader| {
        let name = entry.name();
        let outpath = output_dir.join(name);
        if entry.is_directory() {
            std::fs::create_dir_all(&outpath)
                .map_err(|e| sevenz_rust::Error::Other(format!("创建目录失败：{}", e).into()))?;
        } else {
            if let Some(parent) = outpath.parent() {
                std::fs::create_dir_all(parent)
                    .map_err(|e| sevenz_rust::Error::Other(format!("创建父目录失败：{}", e).into()))?;
            }
            let mut outfile = std::fs::File::create(&outpath)
                .map_err(|e| sevenz_rust::Error::Other(format!("创建文件失败：{}", e).into()))?;
            std::io::copy(reader, &mut outfile)
                .map_err(|e| sevenz_rust::Error::Other(format!("写入文件失败：{}", e).into()))?;
        }
        Ok(true)
    })
    .map_err(|e| format!("解压 7Z 失败：{}", e))?;
    Ok(())
}

/// 解密 .cvault 加密的压缩包并解压
/// 流程：先用密码池解密 .cvault 外层 → 得到临时压缩包 → 再用密码池尝试解压
async fn decrypt_and_extract_archive(
    encrypted_path: &std::path::Path,
    archive_type: ArchiveType,
    passwords: &[String],
    output_dir: &std::path::Path,
    delete_source: bool,
    app: &AppHandle,
    file_name: &str,
    path_str: &str,
) -> Result<String, String> {
    // 临时文件路径
    let unique = format!(
        "cvault-arc-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_millis()
    );
    let ext = match archive_type {
        ArchiveType::Zip => "zip",
        ArchiveType::Rar => "rar",
        ArchiveType::SevenZ => "7z",
    };
    let tmp_archive = std::env::temp_dir().join(format!("{}.{}", unique, ext));

    // 第一步：用密码池解密 .zst 外层
    emit_phase(app, "decrypt-progress", file_name, path_str, "start");
    let total_bytes = std::fs::metadata(encrypted_path).map(|m| m.len()).unwrap_or(0);
    let cb = FileProgressCb::new(
        app.clone(),
        "decrypt-progress",
        file_name.to_string(),
        path_str.to_string(),
        total_bytes,
    );

    let mut outer_decoded = false;
    let mut last_outer_err: Option<String> = None;
    for pwd in passwords {
        if pwd.is_empty() {
            continue;
        }
        let decryptor = Decryptor {
            password: SecuredString::from(pwd.as_str()),
            output_dir: tmp_archive.parent().map(|p| p.to_path_buf()),
            extract_patterns: vec![],
            keep_encrypted: true,
        };
        match decryptor.decrypt_file(encrypted_path, &tmp_archive, &cb).await {
            Ok(_) => {
                outer_decoded = true;
                break;
            }
            Err(e) => {
                last_outer_err = Some(e.to_string());
                let estr = e.to_string();
                if !estr.contains("密码") && !estr.contains("WrongPassword") && !estr.contains("password") {
                    break;
                }
            }
        }
    }
    if !outer_decoded {
        emit_phase(app, "decrypt-progress", file_name, path_str, "error");
        let _ = std::fs::remove_file(&tmp_archive);
        return Err(format!(
            "解密 .zst 外层失败：{}",
            last_outer_err.unwrap_or_else(|| "所有候选密码都失败".to_string())
        ));
    }

    // 第二步：用密码池尝试解压临时压缩包
    let result = extract_archive_with_password_pool(&tmp_archive, archive_type, passwords, output_dir).await;

    // 清理临时文件
    let _ = std::fs::remove_file(&tmp_archive);

    match result {
        Ok(out) => {
            emit_phase(app, "decrypt-progress", file_name, path_str, "file_complete");
            // 删除源文件
            if delete_source {
                let _ = std::fs::remove_file(encrypted_path);
            }
            Ok(out)
        }
        Err(e) => {
            emit_phase(app, "decrypt-progress", file_name, path_str, "error");
            Err(format!("解压压缩包失败：{}", e))
        }
    }
}
