//! Política de redirects do núcleo: seguir é do núcleo, não da porta.

use crate::core::{Method, Request, Response};
use crate::error::CaracolError;
use crate::port::ProtocolPort;

/// Status que contam como redirect **quando** há header `Location`.
const REDIRECT_STATUSES: [u16; 7] = [30, 31, 301, 302, 303, 307, 308];

/// Teto de redirects seguidos (padrão: 5, o da spec §5 pro Gemini).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RedirectPolicy {
    pub max_redirects: usize,
}

impl Default for RedirectPolicy {
    fn default() -> Self {
        RedirectPolicy { max_redirects: 5 }
    }
}

impl RedirectPolicy {
    /// Executa o pedido pela porta e segue redirects até o destino
    /// ou até estourar o teto (`ERR_TOO_MANY_REDIRECTS`).
    pub fn follow<P: ProtocolPort + ?Sized>(
        &self,
        port: &P,
        request: &Request,
    ) -> Result<Response, CaracolError> {
        let mut current = request.clone();
        let mut followed = 0usize;
        loop {
            let response = port.fetch(&current)?;
            let location = match redirect_location(&response) {
                Some(location) => location.to_string(),
                None => return Ok(response),
            };
            if followed >= self.max_redirects {
                return Err(CaracolError::TooManyRedirects {
                    max: self.max_redirects,
                });
            }
            followed += 1;
            current = next_request(&current, &location, response.status)?;
        }
    }
}

/// Monta o pedido seguinte de um redirect: 303 vira GET sem corpo;
/// os demais preservam método, headers e corpo. `pub(crate)`:
/// a política de input (`src/input.rs`) reusa as regras daqui
/// em vez de copiá-las.
pub(crate) fn next_request(
    current: &Request,
    location: &str,
    status: u16,
) -> Result<Request, CaracolError> {
    let mut next = Request::new(location)?;
    next.headers = current.headers.clone();
    if status == 303 {
        next.method = Method::Get;
        next.body = None;
    } else {
        next.method = current.method;
        next.body = current.body.clone();
    }
    Ok(next)
}

pub(crate) fn redirect_location(response: &Response) -> Option<&str> {
    if REDIRECT_STATUSES.contains(&response.status) {
        response.header("location")
    } else {
        None
    }
}
