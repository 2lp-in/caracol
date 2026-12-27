//! A porta de protocolo: o contrato `fetch` reduzido ao essencial.

use crate::core::{Request, Response};
use crate::error::CaracolError;

/// Um adaptador por esquema. Recebe o pedido e devolve status,
/// headers e o corpo em fluxo de bytes — sem seguir redirects
/// (seguir é política do núcleo, `crate::redirect`).
pub trait ProtocolPort {
    fn fetch(&self, request: &Request) -> Result<Response, CaracolError>;
}
