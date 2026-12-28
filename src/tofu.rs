//! Confiança TLS por TOFU (spec §6, ADR-0004): a digital do
//! certificado, a store em XDG e a decisão de confiança.
//!
//! A digital, o parsing, a serialização e a decisão são
//! funções puras; a leitura e a escrita do arquivo são a casca
//! fina sobre elas. O desenho está em `docs/dev/tofu.md`.

use std::collections::BTreeMap;
use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use aws_lc_rs::digest::{SHA256, digest};

use crate::error::CaracolError;

/// A digital de um certificado: SHA-256 hexadecimal minúsculo
/// dos bytes DER.
pub fn fingerprint_hex(der: &[u8]) -> String {
    digest(&SHA256, der)
        .as_ref()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

/// A chave da store para um host e uma porta: IPv6 vai entre
/// colchetes, pra chave ser legível e não ambígua.
pub fn store_key(host: &str, port: u16) -> String {
    if host.contains(':') {
        format!("[{host}]:{port}")
    } else {
        format!("{host}:{port}")
    }
}

/// O caminho da store a partir das bases XDG: `$XDG_DATA_HOME`
/// absoluto manda; sem ele (ou com valor relativo, que a base
/// XDG manda ignorar), `$HOME/.local/share`. Nos dois casos,
/// `caracol/known_hosts` fecha o caminho.
pub fn store_path(xdg_data_home: Option<&str>, home: Option<&str>) -> PathBuf {
    if let Some(xdg) = xdg_data_home.filter(|value| !value.is_empty()) {
        let base = Path::new(xdg);
        if base.is_absolute() {
            return base.join("caracol").join("known_hosts");
        }
    }
    let base = home
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."));
    base.join(".local")
        .join("share")
        .join("caracol")
        .join("known_hosts")
}

/// O caminho da store no ambiente corrente.
pub fn default_store_path() -> PathBuf {
    store_path(
        std::env::var("XDG_DATA_HOME").ok().as_deref(),
        std::env::var("HOME").ok().as_deref(),
    )
}

/// O desfecho da consulta à store sobre uma digital apresentada.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Decision {
    /// Sem entrada: aceita e pina (depois do handshake bom).
    Pin,
    /// Entrada igual à apresentada: segue, sem tocar na store.
    Match,
    /// Entrada diferente, com aceite explícito: aceita e
    /// atualiza a entrada (depois do handshake bom).
    Update,
    /// Entrada diferente, sem aceite: recusa o handshake.
    Reject,
}

/// A tabela de decisão da TOFU — função pura.
pub fn decide(stored: Option<&str>, presented: &str, accept_cert: bool) -> Decision {
    match stored {
        None => Decision::Pin,
        Some(stored) if stored.eq_ignore_ascii_case(presented) => Decision::Match,
        Some(_) if accept_cert => Decision::Update,
        Some(_) => Decision::Reject,
    }
}

/// Uma digital válida no formato da store: 64 hexadecimais
/// (um SHA-256).
fn valid_fingerprint(text: &str) -> bool {
    text.len() == 64 && text.bytes().all(|byte| byte.is_ascii_hexdigit())
}

/// Interpreta o texto da store: uma entrada `chave <digital>`
/// por linha; linhas em branco e comentários (`#`) são
/// ignorados. Linha malformada é fail-fast nomeando a linha —
/// estado de confiança ilegível não vira "primeira visita".
pub fn parse_store(text: &str) -> Result<BTreeMap<String, String>, CaracolError> {
    let mut entries = BTreeMap::new();
    for (index, raw) in text.lines().enumerate() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let malformed = || CaracolError::Protocol {
            message: format!("store TOFU malformada na linha {}: {line}", index + 1),
        };
        let mut parts = line.split_whitespace();
        let key = parts.next().ok_or_else(malformed)?;
        let fingerprint = parts.next().ok_or_else(malformed)?;
        if parts.next().is_some() || !valid_fingerprint(fingerprint) {
            return Err(malformed());
        }
        entries.insert(key.to_string(), fingerprint.to_string());
    }
    Ok(entries)
}

/// Serializa a store: entradas ordenadas pela chave (o mapa é
/// `BTreeMap`), uma por linha.
pub fn serialize_store(entries: &BTreeMap<String, String>) -> String {
    let mut out = String::new();
    for (key, fingerprint) in entries {
        out.push_str(key);
        out.push(' ');
        out.push_str(fingerprint);
        out.push('\n');
    }
    out
}

/// A store carregada: o caminho e as entradas.
#[derive(Debug, Clone)]
pub struct Store {
    path: PathBuf,
    entries: BTreeMap<String, String>,
}

impl Store {
    /// Carrega a store do caminho; arquivo que não existe é
    /// store vazia (a primeira visita de todas). Erro de
    /// leitura ou de parsing é `ERR_PROTOCOL` com a causa.
    pub fn load(path: PathBuf) -> Result<Store, CaracolError> {
        match fs::read_to_string(&path) {
            Ok(text) => Ok(Store {
                entries: parse_store(&text)?,
                path,
            }),
            Err(error) if error.kind() == ErrorKind::NotFound => Ok(Store {
                path,
                entries: BTreeMap::new(),
            }),
            Err(error) => Err(CaracolError::Protocol {
                message: format!("falha ao ler a store TOFU em {}: {error}", path.display()),
            }),
        }
    }

    /// Nenhuma entrada carregada.
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// A digital guardada para a chave, se houver.
    pub fn get(&self, key: &str) -> Option<&str> {
        self.entries.get(key).map(String::as_str)
    }

    /// Registra (ou substitui) a digital da chave em memória;
    /// persiste com `save`.
    pub fn insert(&mut self, key: &str, fingerprint: &str) {
        self.entries
            .insert(key.to_string(), fingerprint.to_string());
    }

    /// Persiste a store: cria o diretório se faltar, escreve em
    /// arquivo temporário no mesmo diretório e renomeia por
    /// cima — uma store meio-escrita nunca é o estado lido.
    pub fn save(&self) -> Result<(), CaracolError> {
        let failure = |error: std::io::Error| CaracolError::Protocol {
            message: format!(
                "falha ao gravar a store TOFU em {}: {error}",
                self.path.display()
            ),
        };
        if let Some(parent) = self.path.parent() {
            fs::create_dir_all(parent).map_err(failure)?;
        }
        // O temporário é único por escrita (processo + contador):
        // invocações vizinhas gravando a mesma store não pisam
        // no arquivo uma da outra; o rename é a troca atômica.
        static SAVE_COUNTER: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let unique = SAVE_COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let temp = self
            .path
            .with_extension(format!("tmp-{}-{unique}", std::process::id()));
        fs::write(&temp, serialize_store(&self.entries)).map_err(failure)?;
        fs::rename(&temp, &self.path).map_err(failure)?;
        Ok(())
    }
}
