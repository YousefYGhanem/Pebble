//! Pebble Native's health tools: Diagnostics (Check now, Copy report), the Windows self-test,
//! Report a problem (a prefilled GitHub form link; nothing is sent) and crash bookkeeping.
pub mod crash;
pub mod diag;
pub mod report;
mod selftest;

pub use diag::{Line, checks, report_text};
