mod scan;
pub mod session;

#[cfg(windows)]
pub mod win;

pub use session::AppMemory;
