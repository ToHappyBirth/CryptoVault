use console::{style, Term};
use crypto_core::SecuredString;
use std::io::Write;

pub fn prompt_password(confirm: bool) -> Option<SecuredString> {
    let mut term = Term::stdout();

    // 防御：最多重试 3 次，避免 EOF 时死循环
    const MAX_ATTEMPTS: u32 = 3;
    let mut attempts = 0;
    loop {
        attempts += 1;
        let password = match rpassword::prompt_password("Password: ") {
            Ok(p) => p,
            Err(_) => {
                if attempts >= MAX_ATTEMPTS {
                    eprintln!("错误：密码输入失败次数过多");
                    return None;
                }
                continue;
            }
        };

        check_password_strength(&password);

        if confirm {
            let confirm_password = match rpassword::prompt_password("Confirm password: ") {
                Ok(p) => p,
                Err(_) => {
                    if attempts >= MAX_ATTEMPTS {
                        return None;
                    }
                    continue;
                }
            };
            if password != confirm_password {
                let _ = writeln!(
                    term,
                    "{}",
                    style("Passwords do not match. Please try again.").red()
                );
                if attempts >= MAX_ATTEMPTS {
                    return None;
                }
                continue;
            }
        }

        return Some(SecuredString::from(password));
    }
}

pub fn check_password_strength(password: &str) {
    let len = password.len();
    let has_upper = password.chars().any(|c| c.is_uppercase());
    let has_lower = password.chars().any(|c| c.is_lowercase());
    let has_digit = password.chars().any(|c| c.is_ascii_digit());
    let has_special = password.chars().any(|c| !c.is_alphanumeric());

    let score = [has_upper, has_lower, has_digit, has_special]
        .iter()
        .filter(|&&x| x)
        .count();

    if len < 8 || score < 2 {
        let _ = writeln!(
            Term::stderr(),
            "{}",
            style("Warning: Weak password. Use at least 8 characters with mixed case, digits, and symbols.")
                .yellow()
        );
    }
}

pub fn confirm_action(prompt: &str) -> bool {
    let mut term = Term::stdout();
    let _ = write!(term, "{} [y/N]: ", style(prompt).red());
    let _ = term.flush();

    let mut input = String::new();
    if std::io::stdin().read_line(&mut input).is_ok() {
        let trimmed = input.trim().to_lowercase();
        trimmed == "y" || trimmed == "yes"
    } else {
        false
    }
}

pub fn confirm_delete_source() -> bool {
    let mut term = Term::stdout();
    let _ = writeln!(
        term,
        "{}",
        style("DANGER: You are about to delete original files after encryption!")
            .red()
            .bold()
    );
    let _ = writeln!(
        term,
        "{}",
        style("This action is irreversible. Type 'DELETE' to confirm:")
            .red()
    );
    let _ = term.flush();

    let mut input = String::new();
    if std::io::stdin().read_line(&mut input).is_ok() {
        input.trim() == "DELETE"
    } else {
        false
    }
}

use crypto_core::progress::ProgressCallback;
use crypto_core::VaultError;
use indicatif::{ProgressBar, ProgressStyle};
use std::sync::{Arc, Mutex};
use std::time::Instant;

pub struct CliProgress {
    bar: Arc<Mutex<Option<ProgressBar>>>,
    start_time: Instant,
}

impl CliProgress {
    pub fn new() -> Self {
        Self {
            bar: Arc::new(Mutex::new(None)),
            start_time: Instant::now(),
        }
    }
}

impl ProgressCallback for CliProgress {
    fn on_start(&self, total_bytes: u64, file_count: u32) {
        let bar = ProgressBar::new(total_bytes);
        bar.set_style(
            ProgressStyle::default_bar()
                .template("{spinner:.green} [{elapsed_precise}] [{bar:40.cyan/blue}] {bytes}/{total_bytes} ({bytes_per_sec}, {eta})")
                .unwrap()
                .progress_chars("#>-"),
        );
        let _ = writeln!(Term::stderr(), "Processing {} file(s)...", style(file_count).cyan());
        *self.bar.lock().unwrap() = Some(bar);
    }

    fn on_progress(&self, bytes_processed: u64, _current_file: &str) {
        if let Some(ref bar) = *self.bar.lock().unwrap() {
            bar.set_position(bytes_processed);
        }
    }

    fn on_file_complete(&self, file_path: &str) {
        let _ = writeln!(
            Term::stderr(),
            "  {} {}",
            style("✓").green(),
            style(file_path).dim()
        );
    }

    fn on_complete(&self) {
        if let Some(ref bar) = *self.bar.lock().unwrap() {
            bar.finish_with_message("Done");
        }
        let elapsed = self.start_time.elapsed();
        let _ = writeln!(
            Term::stderr(),
            "{} Completed in {:.2}s",
            style("✓").green(),
            elapsed.as_secs_f64()
        );
    }

    fn on_error(&self, error: &VaultError) {
        let _ = writeln!(
            Term::stderr(),
            "{} {error}",
            style("✗").red()
        );
    }
}
