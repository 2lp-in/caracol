//! Modelo de erros do núcleo: enum fechado, código nomeado em todos.

use std::fmt;

/// Erro do Caracol. Todo erro tem um código `ERR_*` estável
/// (`code()`) e o `Display` começa pelo código — fail-fast nomeado,
/// como manda a spec §4.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CaracolError {
    /// Esquema fora da tabela de classificação do registro.
    UnknownScheme { scheme: String },
    /// Esquema conhecido, mas fora da V1 (nomeia a fase em que entra).
    NotInV1 { scheme: String, phase: u8 },
    /// Esquema da V1 sem adaptador registrado.
    NoAdapter { scheme: String },
    /// URL malformada (sem `esquema://` ou esquema inválido).
    InvalidUrl(String),
    /// Método (ou corpo) que o esquema não suporta: os esquemas da
    /// V1 são somente leitura (spec §§3 e 5).
    UnsupportedMethod { scheme: String, method: String },
    /// O certificado apresentado por um host diverge do que a
    /// store TOFU guardou na primeira visita (ticket #7): a
    /// digital guardada e a apresentada vão na variante, pra
    /// mensagem as nomear. Aceitar é ato explícito
    /// (`--accept-cert` ou remover a entrada), nunca automático.
    CertChanged {
        host: String,
        stored: String,
        presented: String,
    },
    /// O servidor pediu input (status 10/11 do Gemini) e esta
    /// invocação não tem resposta: responder é com `--input`
    /// (ticket #6). `prompt` é o pedido do servidor; `sensitive`
    /// marca o status 11, cujo valor respondido nunca é ecoado.
    InputRequired { prompt: String, sensitive: bool },
    /// A URL respondida ao status 10/11 (a mesma URL + `?` + o
    /// valor codificado) passaria do teto que o protocolo
    /// Gemini impõe à URL do pedido (ticket #6). O valor nunca
    /// aparece aqui — só os tamanhos.
    InputTooLong { len: usize, max: usize },
    /// Cadeia de redirects além do teto da política.
    TooManyRedirects { max: usize },
    /// A raiz de um `ipfs://` (ou o destino de um nome resolvido)
    /// não é um CID válido (ticket #9): a validação é pura e
    /// acontece antes de qualquer nó nascer.
    InvalidCid { input: String },
    /// Conteúdo, componente de caminho ou nome sem destino na
    /// rede (ticket #9): `what` nomeia o que foi procurado.
    NotFound { what: String },
    /// A operação estourou o prazo do backend (ticket #9).
    Timeout { what: String },
    /// Erro devolvido por um adaptador de protocolo.
    Protocol { message: String },
}

impl CaracolError {
    /// Código nomeado e estável do erro.
    pub fn code(&self) -> &'static str {
        match self {
            CaracolError::UnknownScheme { .. } => "ERR_UNKNOWN_SCHEME",
            CaracolError::NotInV1 { .. } => "ERR_NOT_IN_V1",
            CaracolError::NoAdapter { .. } => "ERR_NO_ADAPTER",
            CaracolError::InvalidUrl(_) => "ERR_INVALID_URL",
            CaracolError::UnsupportedMethod { .. } => "ERR_UNSUPPORTED_METHOD",
            CaracolError::CertChanged { .. } => "ERR_CERT_CHANGED",
            CaracolError::InputRequired { .. } => "ERR_INPUT_REQUIRED",
            CaracolError::InputTooLong { .. } => "ERR_INPUT_TOO_LONG",
            CaracolError::TooManyRedirects { .. } => "ERR_TOO_MANY_REDIRECTS",
            CaracolError::InvalidCid { .. } => "ERR_INVALID_CID",
            CaracolError::NotFound { .. } => "ERR_NOT_FOUND",
            CaracolError::Timeout { .. } => "ERR_TIMEOUT",
            CaracolError::Protocol { .. } => "ERR_PROTOCOL",
        }
    }
}

impl fmt::Display for CaracolError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            CaracolError::UnknownScheme { scheme } => {
                write!(f, "ERR_UNKNOWN_SCHEME: esquema desconhecido: {scheme}")
            }
            CaracolError::NotInV1 { scheme, phase } => {
                write!(
                    f,
                    "ERR_NOT_IN_V1: esquema {scheme} fora da V1 (entra na fase {phase})"
                )
            }
            CaracolError::NoAdapter { scheme } => {
                write!(
                    f,
                    "ERR_NO_ADAPTER: nenhum adaptador registrado para {scheme}"
                )
            }
            CaracolError::InvalidUrl(input) => {
                write!(f, "ERR_INVALID_URL: URL malformada: {input}")
            }
            CaracolError::UnsupportedMethod { scheme, method } => {
                write!(
                    f,
                    "ERR_UNSUPPORTED_METHOD: método {method} não suportado por {scheme} na V1 (somente leitura)"
                )
            }
            CaracolError::CertChanged {
                host,
                stored,
                presented,
            } => {
                write!(
                    f,
                    "ERR_CERT_CHANGED: o certificado de {host} mudou: digital guardada {stored}, apresentada {presented} (se a troca for legítima, repita com --accept-cert ou remova a entrada de {host} da store TOFU)"
                )
            }
            CaracolError::InputRequired { prompt, sensitive } => {
                if *sensitive {
                    write!(
                        f,
                        "ERR_INPUT_REQUIRED: o servidor pediu input sensível: {prompt} (responda com --input <texto>)"
                    )
                } else {
                    write!(
                        f,
                        "ERR_INPUT_REQUIRED: o servidor pediu input: {prompt} (responda com --input <texto>)"
                    )
                }
            }
            CaracolError::InputTooLong { len, max } => {
                write!(
                    f,
                    "ERR_INPUT_TOO_LONG: a URL respondida teria {len} bytes, além do teto de {max} do protocolo"
                )
            }
            CaracolError::TooManyRedirects { max } => {
                write!(f, "ERR_TOO_MANY_REDIRECTS: mais de {max} redirects")
            }
            CaracolError::InvalidCid { input } => {
                write!(f, "ERR_INVALID_CID: CID inválido: {input}")
            }
            CaracolError::NotFound { what } => {
                write!(f, "ERR_NOT_FOUND: conteúdo não encontrado: {what}")
            }
            CaracolError::Timeout { what } => {
                write!(f, "ERR_TIMEOUT: prazo esgotado em {what}")
            }
            CaracolError::Protocol { message } => {
                write!(f, "ERR_PROTOCOL: {message}")
            }
        }
    }
}

impl std::error::Error for CaracolError {}
