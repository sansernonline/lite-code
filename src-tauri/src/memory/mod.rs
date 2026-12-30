//! Memory that a person can read, change and delete (FR-MEM). What is kept is in `store/memory.rs`;
//! what Mini Brain writes is in `brain/memory.rs`.
pub mod command;
mod order;
mod sensitive;
mod text_file;

pub use order::order_in;
pub use sensitive::{is_key, is_sensitive};
use text_file::EditFile;

#[cfg(test)]
mod tests;
