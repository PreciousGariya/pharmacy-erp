mod app;
pub mod config;
mod console;
mod errors;
pub mod modules;
pub mod routes;
#[path = "../database/seeders/mod.rs"]
pub mod seeders;
pub mod shared;
pub mod testing;

pub use app::{configure, create};
