#[cfg(feature = "mimalloc")]
pub mod alloc;
pub mod discord_cache;
pub mod idle;
pub mod logging;
#[cfg(feature = "memprof")]
pub mod memprof;
pub mod memory;
pub use phoenix_api::net;
pub mod paths;
pub mod perf;
pub mod prefs;
pub mod web_client;

pub const APP_ID: &str = "discord-phoenix";
