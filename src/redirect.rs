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
        drive(port, request, self.max_redirects, None)
    }
}

/// O laço de sessão do núcleo, compartilhado pelas políticas de
/// redirects e de input (`src/input.rs`): busca pela porta,
/// segue redirects até o teto e — quando `input` traz o valor
/// da `--input` — responde ao primeiro `ERR_INPUT_REQUIRED`
/// com o pedido respondido, uma única vez. Sem valor, é
/// exatamente a política de redirects.
///
/// Os degraus são um `for` sobre `0..=max_redirects` (o pedido
/// inicial e um por redirect seguido), sem contador com
/// aritmética própria: a rodada de mutação do #6 mostrou que
/// um `+=` mutado pra `*=` transformava o laço em espera
/// infinita (timeout), e a forma estrutural some com a classe.
pub(crate) fn drive<P: ProtocolPort + ?Sized>(
    port: &P,
    request: &Request,
    max_redirects: usize,
    input: Option<&str>,
) -> Result<Response, CaracolError> {
    let mut current = request.clone();
    let mut answered = false;
    for _ in 0..=max_redirects {
        let response = fetch_maybe_answered(port, &mut current, input, &mut answered)?;
        match redirect_location(&response) {
            Some(location) => {
                let location = location.to_string();
                current = next_request(&current, &location, response.status)?;
            }
            None => return Ok(response),
        }
    }
    Err(CaracolError::TooManyRedirects { max: max_redirects })
}

/// Busca o pedido corrente pela porta; se a porta pedir input
/// e houver valor ainda não respondido, monta o pedido
/// respondido e busca de novo. A resposta acontece no máximo
/// uma vez e não consome degrau de redirect.
fn fetch_maybe_answered<P: ProtocolPort + ?Sized>(
    port: &P,
    current: &mut Request,
    input: Option<&str>,
    answered: &mut bool,
) -> Result<Response, CaracolError> {
    loop {
        match port.fetch(current) {
            Ok(response) => return Ok(response),
            Err(error) => {
                if !*answered
                    && let Some(value) = input
                    && matches!(error, CaracolError::InputRequired { .. })
                {
                    *answered = true;
                    *current = crate::input::answered_request(current, value)?;
                    continue;
                }
                return Err(error);
            }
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
