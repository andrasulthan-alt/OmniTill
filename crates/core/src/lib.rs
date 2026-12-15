//! The rules of the till, kept apart from the browser so they can be tested on any machine.

pub mod calc;
pub mod cart;
pub mod config;
pub mod date;
pub mod dec;
pub mod error;
pub mod lock;
pub mod model;
pub mod queue;
pub mod realtime;
pub mod rest;
pub mod session;
pub mod text;

pub use dec::Dec;
