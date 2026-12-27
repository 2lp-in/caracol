//! caracol — um curl para a web distribuída.
//!
//! Núcleo puro (sem I/O): tipos, porta de protocolo, registro de
//! esquemas, política de redirects e modelo de erros. O desenho
//! está em `docs/dev/nucleo-e-porta.md`; a norma, em
//! `docs/dev/spec-v1.md`.

pub mod cli;
pub mod contract;
pub mod core;
pub mod error;
pub mod fake;
pub mod port;
pub mod redirect;
pub mod registry;

pub const VERSION: &str = env!("CARGO_PKG_VERSION");

pub fn hello() -> &'static str {
    "Hello, Gosplan!"
}
