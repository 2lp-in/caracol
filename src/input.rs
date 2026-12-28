//! Política de input do núcleo: a resposta ao status 10/11 do
//! Gemini (spec §6, ADR-0004).
//!
//! O adaptador devolve `ERR_INPUT_REQUIRED` — ele não conhece
//! a flag `--input`, e a porta pode ser chamada sem a CLI. Quem
//! responde é esta política, irmã da de redirects: com o valor
//! presente, o pedido que recebeu o 10/11 é refeito uma única
//! vez com o valor como query; sem o valor, ou com o pedido
//! repetido depois da resposta, o erro nomeado propaga. O
//! desenho está em `docs/dev/input.md`.

use crate::core::{Request, Response, Url};
use crate::error::CaracolError;
use crate::port::ProtocolPort;
use crate::redirect::{RedirectPolicy, next_request, redirect_location};

/// Teto da URL respondida, em bytes: o teto que o protocolo
/// Gemini impõe à URL de qualquer pedido.
pub const MAX_URL_BYTES: usize = 1024;

const HEX: &[u8; 16] = b"0123456789ABCDEF";

/// Percent-encoding estrito (RFC 3986) do valor que vira a
/// query da URL respondida: passam crus só os não-reservados
/// (`A–Z`, `a–z`, `0–9`, `-`, `.`, `_`, `~`); todo o resto vira
/// `%XX` maiúsculo dos bytes UTF-8. Espaço é `%20`, nunca `+` —
/// query de Gemini não é corpo de formulário.
pub fn percent_encode_query(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for byte in value.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' => {
                out.push(byte as char)
            }
            _ => {
                out.push('%');
                out.push(HEX[(byte >> 4) as usize] as char);
                out.push(HEX[(byte & 0x0F) as usize] as char);
            }
        }
    }
    out
}

/// A URL respondida: a mesma URL + `?` + o valor codificado.
/// Além do teto do protocolo, `ERR_INPUT_TOO_LONG` — antes de
/// qualquer pedido novo sair.
pub fn answered_url(url: &Url, value: &str) -> Result<String, CaracolError> {
    let answered = format!("{}?{}", url.as_str(), percent_encode_query(value));
    if answered.len() > MAX_URL_BYTES {
        return Err(CaracolError::InputTooLong {
            len: answered.len(),
            max: MAX_URL_BYTES,
        });
    }
    Ok(answered)
}

/// A política de input: segue redirects pelas regras do #3 e
/// responde ao 10/11 quando há valor (`--input`), uma única vez.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InputPolicy {
    /// O valor da resposta, quando a invocação o traz.
    pub input: Option<String>,
    /// A política de redirects que governa a invocação inteira.
    pub redirects: RedirectPolicy,
}

impl InputPolicy {
    /// Executa o pedido pela porta: redirects seguem até o
    /// destino ou até estourar o teto (`ERR_TOO_MANY_REDIRECTS`,
    /// contador único — a resposta não o zera); o primeiro
    /// `ERR_INPUT_REQUIRED` com valor presente vira o pedido
    /// respondido; qualquer outro erro propaga como veio.
    pub fn follow<P: ProtocolPort + ?Sized>(
        &self,
        port: &P,
        request: &Request,
    ) -> Result<Response, CaracolError> {
        let mut current = request.clone();
        let mut followed = 0usize;
        let mut answered = false;
        loop {
            match port.fetch(&current) {
                Ok(response) => {
                    let location = match redirect_location(&response) {
                        Some(location) => location.to_string(),
                        None => return Ok(response),
                    };
                    if followed >= self.redirects.max_redirects {
                        return Err(CaracolError::TooManyRedirects {
                            max: self.redirects.max_redirects,
                        });
                    }
                    followed += 1;
                    current = next_request(&current, &location, response.status)?;
                }
                Err(error) => {
                    if !answered
                        && let Some(value) = &self.input
                        && matches!(error, CaracolError::InputRequired { .. })
                    {
                        answered = true;
                        current = answered_request(&current, value)?;
                        continue;
                    }
                    return Err(error);
                }
            }
        }
    }
}

/// Monta o pedido respondido a partir do pedido corrente — a
/// URL que de fato recebeu o 10/11, mesmo depois de redirects —
/// preservando método, headers e corpo. A URL respondida nunca
/// entra em mensagem de erro: se a remontagem falhar, o erro
/// não a carrega (o valor de um 11 não vaza nem codificado).
fn answered_request(current: &Request, value: &str) -> Result<Request, CaracolError> {
    let url = answered_url(&current.url, value)?;
    let mut next = Request::new(&url).map_err(|_| CaracolError::Protocol {
        message: "a URL respondida não pôde ser remontada".to_string(),
    })?;
    next.method = current.method;
    next.headers = current.headers.clone();
    next.body = current.body.clone();
    Ok(next)
}
