pub mod caddy;
pub mod config;
pub mod controller;
pub mod health;
pub mod history;
pub mod inspect;
pub mod monitor;
pub mod plan;
pub mod provision;
pub mod recipe;
pub mod self_update;
pub mod ssh;
pub mod updates;
pub mod verify;

pub fn now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}
