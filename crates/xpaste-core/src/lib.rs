//! xPaste 核心逻辑：类型识别、采集、存储。不依赖 Tauri 和系统接口。

pub mod autoscroll;
pub mod capture;
pub mod collage;
pub mod detect;
pub mod error;
pub mod expand;
pub mod health;
pub mod model;
pub mod orient;
pub mod pinyin;
pub mod split;
pub mod stitch;
#[cfg(feature = "store")]
pub mod store;
pub mod textfile;
pub mod translate;

pub use error::CoreError;
pub use model::*;
#[cfg(feature = "store")]
pub use store::Store;
