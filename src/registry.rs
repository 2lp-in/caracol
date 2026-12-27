//! Registro de esquemas: classificação e despacho pela porta.

use std::collections::HashMap;

use crate::core::{Request, Response};
use crate::error::CaracolError;
use crate::port::ProtocolPort;

/// Classe de um esquema na tabela da V1.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SchemeClass {
    /// Entra na V1.
    V1,
    /// Conhecido, mas de uma fase futura (nomeada).
    Future { phase: u8 },
    /// Fora da tabela.
    Unknown,
}

/// Classifica um esquema pelo nome.
pub fn classify(scheme: &str) -> SchemeClass {
    match scheme {
        "gemini" | "ipfs" | "ipns" => SchemeClass::V1,
        "hyper" => SchemeClass::Future { phase: 2 },
        _ => SchemeClass::Unknown,
    }
}

/// Associa esquemas da V1 aos seus adaptadores e despacha pedidos.
/// A classificação acontece **antes** do despacho: esquema
/// desconhecido ou de fase futura nem chega a procurar adaptador.
#[derive(Default)]
pub struct Registry {
    ports: HashMap<String, Box<dyn ProtocolPort>>,
}

impl Registry {
    pub fn new() -> Registry {
        Registry {
            ports: HashMap::new(),
        }
    }

    pub fn register(&mut self, scheme: &str, port: Box<dyn ProtocolPort>) {
        self.ports.insert(scheme.to_string(), port);
    }

    pub fn dispatch(&self, request: &Request) -> Result<Response, CaracolError> {
        let scheme = request.url.scheme();
        match classify(scheme) {
            SchemeClass::Unknown => Err(CaracolError::UnknownScheme {
                scheme: scheme.to_string(),
            }),
            SchemeClass::Future { phase } => Err(CaracolError::NotInV1 {
                scheme: scheme.to_string(),
                phase,
            }),
            SchemeClass::V1 => match self.ports.get(scheme) {
                Some(port) => port.fetch(request),
                None => Err(CaracolError::NoAdapter {
                    scheme: scheme.to_string(),
                }),
            },
        }
    }
}

/// O registro inteiro como uma porta: delega a `dispatch`, para a
/// política de redirects do núcleo rodar sobre o registro sem
/// conhecer o despacho por esquema.
impl ProtocolPort for Registry {
    fn fetch(&self, request: &Request) -> Result<Response, CaracolError> {
        self.dispatch(request)
    }
}
