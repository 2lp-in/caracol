//! Tipos puros do núcleo: URL, método, pedido e resposta.

use crate::error::CaracolError;

/// URL mínima do núcleo: `esquema://resto`. O restante é opaco —
/// quem o interpreta é o adaptador do esquema.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Url {
    original: String,
    scheme: String,
    rest: String,
}

impl Url {
    pub fn parse(input: &str) -> Result<Url, CaracolError> {
        let invalid = || CaracolError::InvalidUrl(input.to_string());
        let (scheme, rest) = input.split_once("://").ok_or_else(invalid)?;
        let mut chars = scheme.chars();
        let first_ok = chars.next().is_some_and(|c| c.is_ascii_lowercase());
        let rest_ok = chars
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, '+' | '-' | '.'));
        if !first_ok || !rest_ok {
            return Err(invalid());
        }
        Ok(Url {
            original: input.to_string(),
            scheme: scheme.to_string(),
            rest: rest.to_string(),
        })
    }

    pub fn scheme(&self) -> &str {
        &self.scheme
    }

    pub fn rest(&self) -> &str {
        &self.rest
    }

    pub fn as_str(&self) -> &str {
        &self.original
    }
}

/// Método do pedido, no formato do fio.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Method {
    Get,
    Head,
    Post,
    Put,
    Delete,
}

impl Method {
    pub fn as_str(&self) -> &'static str {
        match self {
            Method::Get => "GET",
            Method::Head => "HEAD",
            Method::Post => "POST",
            Method::Put => "PUT",
            Method::Delete => "DELETE",
        }
    }
}

/// Pedido que atravessa a porta de protocolo.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Request {
    pub url: Url,
    pub method: Method,
    pub headers: Vec<(String, String)>,
    pub body: Option<Vec<u8>>,
}

impl Request {
    /// GET sem corpo a partir da URL textual.
    pub fn new(url: &str) -> Result<Request, CaracolError> {
        Ok(Request {
            url: Url::parse(url)?,
            method: Method::Get,
            headers: Vec::new(),
            body: None,
        })
    }

    pub fn with_method(mut self, method: Method) -> Self {
        self.method = method;
        self
    }

    pub fn with_header(mut self, name: &str, value: &str) -> Self {
        self.headers.push((name.to_string(), value.to_string()));
        self
    }

    pub fn with_body(mut self, body: Vec<u8>) -> Self {
        self.body = Some(body);
        self
    }

    /// Header pelo nome, sem distinguir maiúsculas.
    pub fn header(&self, name: &str) -> Option<&str> {
        find_header(&self.headers, name)
    }
}

/// Busca de header sem distinguir maiúsculas, compartilhada por
/// `Request` e `Response`.
pub(crate) fn find_header<'a>(headers: &'a [(String, String)], name: &str) -> Option<&'a str> {
    headers
        .iter()
        .find(|(n, _)| n.eq_ignore_ascii_case(name))
        .map(|(_, v)| v.as_str())
}

/// Fluxo de bytes do corpo da resposta: pedaços que podem falhar.
pub struct BodyStream {
    inner: Box<dyn Iterator<Item = Result<Vec<u8>, CaracolError>>>,
}

impl std::fmt::Debug for BodyStream {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("BodyStream(..)")
    }
}

impl BodyStream {
    pub fn empty() -> BodyStream {
        BodyStream::from_chunks(Vec::new())
    }

    pub fn from_chunks(chunks: Vec<Result<Vec<u8>, CaracolError>>) -> BodyStream {
        BodyStream {
            inner: Box::new(chunks.into_iter()),
        }
    }

    /// Fluxo preguiçoso sobre um iterador de pedaços qualquer —
    /// é como os adaptadores reais (#5 Gemini, #9 IPFS) entregam
    /// o corpo sem bufferizar a resposta inteira.
    pub fn from_iterator<I>(iter: I) -> BodyStream
    where
        I: Iterator<Item = Result<Vec<u8>, CaracolError>> + 'static,
    {
        BodyStream {
            inner: Box::new(iter),
        }
    }

    /// Corpo inteiro, fatiado em pedaços de até `chunk_size` bytes.
    pub fn from_bytes(bytes: Vec<u8>, chunk_size: usize) -> BodyStream {
        let size = chunk_size.max(1);
        let chunks: Vec<Result<Vec<u8>, CaracolError>> =
            bytes.chunks(size).map(|c| Ok(c.to_vec())).collect();
        BodyStream::from_chunks(chunks)
    }

    pub fn next_chunk(&mut self) -> Option<Result<Vec<u8>, CaracolError>> {
        self.inner.next()
    }

    /// Concatena todos os pedaços; o primeiro erro interrompe.
    pub fn collect(&mut self) -> Result<Vec<u8>, CaracolError> {
        let mut out = Vec::new();
        for chunk in self.inner.by_ref() {
            out.extend_from_slice(&chunk?);
        }
        Ok(out)
    }
}

/// Resposta que atravessa a porta de protocolo.
#[derive(Debug)]
pub struct Response {
    pub status: u16,
    pub headers: Vec<(String, String)>,
    pub body: BodyStream,
}

impl Response {
    pub fn new(status: u16, headers: Vec<(String, String)>, body: BodyStream) -> Response {
        Response {
            status,
            headers,
            body,
        }
    }

    /// Header pelo nome, sem distinguir maiúsculas.
    pub fn header(&self, name: &str) -> Option<&str> {
        find_header(&self.headers, name)
    }
}
