pub mod align;
pub mod audio;
pub mod decode;
pub mod embed;
pub mod engine;
pub mod group;
pub mod hashing;
pub mod imagesig;
pub mod level;
pub mod matcher;
pub mod model;
pub mod pool;
pub mod prio;
pub mod scan;
pub mod seqindex;
pub mod store;
pub mod video;

pub use engine::{Engine, RunConfig, Status};

pub fn version() -> &'static str {
    env!("CARGO_PKG_VERSION")
}
