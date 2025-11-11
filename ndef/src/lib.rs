#![cfg_attr(not(feature = "std"), no_std)]

#[cfg(not(feature = "std"))]
extern crate alloc;

pub mod record;
pub mod payload;
pub mod message;
pub mod tag;
pub mod error;
mod consts;


pub use consts::*;

pub type Result<T> = core::result::Result<T, error::NdefError>;

pub use record::NdefRecord;
pub use message::NdefMessage;
