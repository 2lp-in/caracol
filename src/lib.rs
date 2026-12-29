//! caracol — um curl para a web distribuída.
//!
//! Núcleo puro (sem I/O): tipos, porta de protocolo, registro de
//! esquemas, políticas de redirects e de input, e modelo de
//! erros. Sobre a
//! porta, os adaptadores com I/O de verdade (`gemini`, o primeiro
//! deles). Os desenhos estão em `docs/dev/`; a norma, em
//! `docs/dev/spec-v1.md`.

pub mod cli;
pub mod contract;
pub mod core;
pub mod error;
pub mod fake;
pub mod gemini;
pub mod input;
pub mod ipfs;
pub mod port;
pub mod redirect;
pub mod registry;
pub mod tofu;

pub const VERSION: &str = env!("CARGO_PKG_VERSION");

pub fn hello() -> &'static str {
    "Hello, Gosplan!"
}
