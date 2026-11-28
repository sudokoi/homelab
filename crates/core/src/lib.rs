pub mod caddy;
pub mod config;
pub mod controller;
pub mod inspect;
pub mod recipe;
pub mod ssh;

pub fn now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}
