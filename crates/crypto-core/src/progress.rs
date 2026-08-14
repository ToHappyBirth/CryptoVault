use crate::error::VaultError;

pub trait ProgressCallback: Send + Sync {
    fn on_start(&self, total_bytes: u64, file_count: u32);

    fn on_progress(&self, bytes_processed: u64, current_file: &str);

    fn on_file_complete(&self, file_path: &str);

    fn on_complete(&self);

    fn on_error(&self, error: &VaultError);
}

pub struct NoopProgress;

impl ProgressCallback for NoopProgress {
    fn on_start(&self, _total_bytes: u64, _file_count: u32) {}

    fn on_progress(&self, _bytes_processed: u64, _current_file: &str) {}

    fn on_file_complete(&self, _file_path: &str) {}

    fn on_complete(&self) {}

    fn on_error(&self, _error: &VaultError) {}
}
