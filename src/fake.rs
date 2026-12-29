//! Adaptador fake em memória: prova a porta sem nenhum I/O.

use std::cell::RefCell;
use std::collections::{HashMap, VecDeque};

use crate::core::{BodyStream, Request, Response};
use crate::error::CaracolError;
use crate::ipfs::{BackendContent, DirEntry, IpfsBackend};
use crate::port::ProtocolPort;

/// Resposta programável do fake.
#[derive(Debug, Clone)]
pub struct FakeResponse {
    pub status: u16,
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
}

impl FakeResponse {
    pub fn new(status: u16, headers: &[(&str, &str)], body: &[u8]) -> FakeResponse {
        FakeResponse {
            status,
            headers: headers
                .iter()
                .map(|(n, v)| (n.to_string(), v.to_string()))
                .collect(),
            body: body.to_vec(),
        }
    }
}

/// Porta falsa: rotas URL → respostas programadas (uma ou uma fila,
/// consumida em ordem com a última repetindo), corpo fatiável e
/// registro de todos os pedidos recebidos.
pub struct FakePort {
    routes: RefCell<HashMap<String, VecDeque<FakeResponse>>>,
    requests: RefCell<Vec<Request>>,
    chunk_size: usize,
}

impl Default for FakePort {
    fn default() -> Self {
        FakePort::new()
    }
}

impl FakePort {
    pub fn new() -> FakePort {
        FakePort {
            routes: RefCell::new(HashMap::new()),
            requests: RefCell::new(Vec::new()),
            chunk_size: usize::MAX,
        }
    }

    /// Fatia os corpos devolvidos em pedaços de até `n` bytes.
    pub fn with_chunk_size(mut self, n: usize) -> Self {
        self.chunk_size = n.max(1);
        self
    }

    pub fn route(&mut self, url: &str, status: u16, body: &[u8]) {
        self.route_with_headers(url, status, &[], body);
    }

    pub fn route_with_headers(
        &mut self,
        url: &str,
        status: u16,
        headers: &[(&str, &str)],
        body: &[u8],
    ) {
        self.route_queue(url, vec![FakeResponse::new(status, headers, body)]);
    }

    pub fn route_queue(&mut self, url: &str, responses: Vec<FakeResponse>) {
        self.routes
            .borrow_mut()
            .insert(url.to_string(), responses.into());
    }

    /// Todos os pedidos que este fake já recebeu, em ordem.
    pub fn requests(&self) -> Vec<Request> {
        self.requests.borrow().clone()
    }
}

impl ProtocolPort for FakePort {
    fn fetch(&self, request: &Request) -> Result<Response, CaracolError> {
        self.requests.borrow_mut().push(request.clone());
        let template = {
            let mut routes = self.routes.borrow_mut();
            match routes.get_mut(request.url.as_str()) {
                Some(queue) => {
                    if queue.len() > 1 {
                        queue.pop_front().expect("fila conferida")
                    } else {
                        match queue.front() {
                            Some(template) => template.clone(),
                            None => return Err(unprogrammed(request)),
                        }
                    }
                }
                None => return Err(unprogrammed(request)),
            }
        };
        Ok(Response::new(
            template.status,
            template.headers,
            BodyStream::from_bytes(template.body, self.chunk_size),
        ))
    }
}

fn unprogrammed(request: &Request) -> CaracolError {
    CaracolError::Protocol {
        message: format!("fake: rota não programada: {}", request.url.as_str()),
    }
}

/// Backend IPFS fake em memória: arquivos, diretórios e nomes
/// programados por tabelas. Prova a porta de backend
/// (`crate::ipfs::IpfsBackend`) sem nenhum nó — a mesma suíte
/// de contrato que prova o `embed` de verdade.
pub struct FakeIpfsBackend {
    files: HashMap<(String, String), Vec<u8>>,
    dirs: HashMap<(String, String), Vec<DirEntry>>,
    names: HashMap<String, String>,
    chunk_size: usize,
}

impl Default for FakeIpfsBackend {
    fn default() -> Self {
        FakeIpfsBackend::new()
    }
}

impl FakeIpfsBackend {
    pub fn new() -> FakeIpfsBackend {
        FakeIpfsBackend {
            files: HashMap::new(),
            dirs: HashMap::new(),
            names: HashMap::new(),
            chunk_size: usize::MAX,
        }
    }

    /// Fatia os corpos devolvidos em pedaços de até `n` bytes.
    pub fn with_chunk_size(mut self, n: usize) -> Self {
        self.chunk_size = n.max(1);
        self
    }

    /// Programa um arquivo em `/ipfs/<root>/<path...>`.
    pub fn add_file(&mut self, root: &str, path: &[&str], body: &[u8]) {
        self.files.insert(Self::key(root, path), body.to_vec());
    }

    /// Programa um diretório (as entradas da listagem crua).
    pub fn add_dir(&mut self, root: &str, path: &[&str], entries: Vec<DirEntry>) {
        self.dirs.insert(Self::key(root, path), entries);
    }

    /// Programa a resolução de um nome pro CID dado.
    pub fn add_name(&mut self, name: &str, cid: &str) {
        self.names.insert(name.to_string(), cid.to_string());
    }

    fn key(root: &str, path: &[&str]) -> (String, String) {
        (root.to_string(), path.join("/"))
    }
}

impl IpfsBackend for FakeIpfsBackend {
    fn fetch(&self, root: &str, path: &[String]) -> Result<BackendContent, CaracolError> {
        let segments: Vec<&str> = path.iter().map(String::as_str).collect();
        let key = Self::key(root, &segments);
        if let Some(body) = self.files.get(&key) {
            return Ok(BackendContent::File {
                size: Some(body.len() as u64),
                body: BodyStream::from_bytes(body.clone(), self.chunk_size),
            });
        }
        if let Some(entries) = self.dirs.get(&key) {
            return Ok(BackendContent::Directory {
                cid: root.to_string(),
                entries: entries.clone(),
            });
        }
        Err(CaracolError::NotFound {
            what: format!("/ipfs/{root}/{}", path.join("/")),
        })
    }

    fn resolve_name(&self, name: &str) -> Result<String, CaracolError> {
        self.names
            .get(name)
            .cloned()
            .ok_or_else(|| CaracolError::NotFound {
                what: name.to_string(),
            })
    }
}
