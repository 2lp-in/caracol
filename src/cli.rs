//! A lógica da CLI: parsing no modelo do curl, montagem do pedido,
//! recusa explícita onde o protocolo não cabe e despacho pelo
//! registro com a política de redirects.
//!
//! Nada aqui toca em argv nem em descritores reais: o parsing é
//! puro, e a execução escreve em destinos abstratos (`dyn Write`)
//! — quem faz I/O de verdade é o adaptador fino em `src/main.rs`.
//! O desenho está em `docs/dev/cli.md`; a norma, em
//! `docs/dev/spec-v1.md` (§5).

use std::fmt;
use std::io::Write;

use crate::core::{Method, Request, Response, Url};
use crate::error::CaracolError;
use crate::input::InputPolicy;
use crate::redirect::RedirectPolicy;
use crate::registry::{Registry, SchemeClass, classify};

/// Texto de ajuda (`-h`/`--help`): stdout, código de saída 0.
pub const HELP: &str = "\
caracol — um curl para a web distribuída

uso: caracol <url> [opções]

opções:
  -o <arquivo>          salva o corpo em arquivo (padrão: stdout)
  -i                    inclui linha de status e headers na saída
  -H \"Nome: valor\"      header do pedido (pode repetir)
  -X <método>           método do pedido (GET, HEAD, POST, PUT, DELETE)
  -d <dados>            corpo do pedido (implica POST quando -X falta)
  -A <agente>           header User-Agent do pedido
  --max-redirects <n>   teto de redirects (padrão: 5)
  --input <texto>       resposta ao status 10/11 do Gemini (o valor vai como query)
  --accept-cert         aceita, só nesta invocação, um certificado trocado (TOFU)
  -v                    diagnósticos em stderr
  --version             imprime a versão e sai
  -h, --help            esta ajuda

códigos de saída: 0 sucesso · 2 ERR_USAGE · 3 ERR_INVALID_URL ·
4 ERR_UNKNOWN_SCHEME · 5 ERR_NOT_IN_V1 · 6 ERR_NO_ADAPTER ·
7 ERR_TOO_MANY_REDIRECTS · 8 ERR_UNSUPPORTED_METHOD ·
9 ERR_PROTOCOL · 10 ERR_IO · 11 ERR_INPUT_REQUIRED ·
12 ERR_INPUT_TOO_LONG · 13 ERR_CERT_CHANGED ·
14 ERR_INVALID_CID · 15 ERR_NOT_FOUND · 16 ERR_TIMEOUT
";

/// Opções da invocação, já analisadas.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Options {
    pub url: String,
    pub output: Option<String>,
    pub include: bool,
    pub headers: Vec<(String, String)>,
    pub method: Option<Method>,
    pub data: Option<Vec<u8>>,
    pub user_agent: Option<String>,
    pub max_redirects: usize,
    pub input: Option<String>,
    pub accept_cert: bool,
    pub verbose: bool,
}

impl Default for Options {
    fn default() -> Self {
        Options {
            url: String::new(),
            output: None,
            include: false,
            headers: Vec::new(),
            method: None,
            data: None,
            user_agent: None,
            max_redirects: 5,
            input: None,
            accept_cert: false,
            verbose: false,
        }
    }
}

/// Resultado do parsing: executar, ou uma saída antecipada.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Parsed {
    Run(Options),
    Help,
    Version,
}

/// Erro da camada de CLI: erro de uso (`ERR_USAGE`) ou erro do
/// núcleo, sempre com código nomeado e código de saída por classe.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CliError {
    Usage(String),
    Core(CaracolError),
}

impl CliError {
    /// Código nomeado e estável do erro.
    pub fn code(&self) -> &str {
        match self {
            CliError::Usage(_) => "ERR_USAGE",
            CliError::Core(error) => error.code(),
        }
    }

    /// Código de saída do processo para esta classe de erro.
    pub fn exit_code(&self) -> i32 {
        match self {
            CliError::Usage(_) => 2,
            CliError::Core(error) => exit_code_for(error),
        }
    }
}

impl fmt::Display for CliError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            CliError::Usage(message) => write!(f, "ERR_USAGE: {message}"),
            CliError::Core(error) => error.fmt(f),
        }
    }
}

impl std::error::Error for CliError {}

impl From<CaracolError> for CliError {
    fn from(error: CaracolError) -> CliError {
        CliError::Core(error)
    }
}

fn usage(message: impl Into<String>) -> CliError {
    CliError::Usage(message.into())
}

/// Código de saída por classe de erro do núcleo (tabela em
/// `docs/dev/cli.md`).
pub fn exit_code_for(error: &CaracolError) -> i32 {
    match error {
        CaracolError::InvalidUrl(_) => 3,
        CaracolError::UnknownScheme { .. } => 4,
        CaracolError::NotInV1 { .. } => 5,
        CaracolError::NoAdapter { .. } => 6,
        CaracolError::TooManyRedirects { .. } => 7,
        CaracolError::UnsupportedMethod { .. } => 8,
        CaracolError::Protocol { .. } => 9,
        CaracolError::InputRequired { .. } => 11,
        CaracolError::InputTooLong { .. } => 12,
        CaracolError::CertChanged { .. } => 13,
        CaracolError::InvalidCid { .. } => 14,
        CaracolError::NotFound { .. } => 15,
        CaracolError::Timeout { .. } => 16,
    }
}

/// Analisa os argumentos (sem o nome do programa) no modelo do
/// curl: flags curtas agrupam, valor cola na flag ou vem no
/// argumento seguinte, `--` encerra as flags.
pub fn parse_args(args: &[String]) -> Result<Parsed, CliError> {
    let mut options = Options::default();
    let mut urls: Vec<String> = Vec::new();
    let mut only_positional = false;
    let mut iter = args.iter();
    while let Some(arg) = iter.next() {
        if only_positional {
            urls.push(arg.clone());
            continue;
        }
        if arg == "--" {
            only_positional = true;
            continue;
        }
        if let Some(long) = arg.strip_prefix("--") {
            if let Some(parsed) = parse_long(long, &mut iter, &mut options)? {
                return Ok(parsed);
            }
            continue;
        }
        if arg.len() > 1 && arg.starts_with('-') {
            if let Some(parsed) = parse_short_cluster(arg, &mut iter, &mut options)? {
                return Ok(parsed);
            }
            continue;
        }
        urls.push(arg.clone());
    }
    match urls.len() {
        0 => Err(usage("URL obrigatória: informe exatamente uma URL")),
        1 => {
            options.url = urls.into_iter().next().expect("uma URL conferida");
            Ok(Parsed::Run(options))
        }
        n => Err(usage(format!(
            "mais de uma URL informada ({n}): informe exatamente uma"
        ))),
    }
}

/// Uma opção longa (`--nome` ou `--nome=valor`). Devolve a saída
/// antecipada (`Some`) ou nada (`None`, segue o parsing).
fn parse_long(
    long: &str,
    iter: &mut std::slice::Iter<'_, String>,
    options: &mut Options,
) -> Result<Option<Parsed>, CliError> {
    let (name, inline) = match long.split_once('=') {
        Some((name, value)) => (name, Some(value.to_string())),
        None => (long, None),
    };
    match name {
        "help" => {
            if inline.is_some() {
                return Err(usage("--help não aceita valor"));
            }
            Ok(Some(Parsed::Help))
        }
        "version" => {
            if inline.is_some() {
                return Err(usage("--version não aceita valor"));
            }
            Ok(Some(Parsed::Version))
        }
        "max-redirects" => {
            let value = take_value("--max-redirects", inline, iter)?;
            options.max_redirects = value.parse::<usize>().map_err(|_| {
                usage(format!(
                    "valor inválido para --max-redirects: {value} (esperado um número)"
                ))
            })?;
            Ok(None)
        }
        "input" => {
            options.input = Some(take_value("--input", inline, iter)?);
            Ok(None)
        }
        "accept-cert" => {
            if inline.is_some() {
                return Err(usage("--accept-cert não aceita valor"));
            }
            options.accept_cert = true;
            Ok(None)
        }
        _ => Err(usage(format!("opção desconhecida: --{name}"))),
    }
}

/// Um grupo de flags curtas (`-iv`, `-oarq`, `-o arq`). Devolve a
/// saída antecipada (`Some`) ou nada (`None`, segue o parsing).
fn parse_short_cluster(
    arg: &str,
    iter: &mut std::slice::Iter<'_, String>,
    options: &mut Options,
) -> Result<Option<Parsed>, CliError> {
    let mut chars = arg[1..].chars();
    while let Some(flag) = chars.next() {
        match flag {
            'i' => options.include = true,
            'v' => options.verbose = true,
            'h' => return Ok(Some(Parsed::Help)),
            'o' | 'H' | 'X' | 'd' | 'A' => {
                let rest: String = chars.collect();
                let inline = if rest.is_empty() { None } else { Some(rest) };
                let value = take_value(&format!("-{flag}"), inline, iter)?;
                apply_value(flag, &value, options)?;
                break;
            }
            other => return Err(usage(format!("opção desconhecida: -{other}"))),
        }
    }
    Ok(None)
}

/// O valor de uma opção: o que veio colado (`=valor` ou resto do
/// grupo) ou o argumento seguinte do iterador.
fn take_value(
    flag: &str,
    inline: Option<String>,
    iter: &mut std::slice::Iter<'_, String>,
) -> Result<String, CliError> {
    match inline {
        Some(value) => Ok(value),
        None => iter
            .next()
            .cloned()
            .ok_or_else(|| usage(format!("a opção {flag} exige um valor"))),
    }
}

/// Aplica o valor de uma flag curta com valor às opções.
fn apply_value(flag: char, value: &str, options: &mut Options) -> Result<(), CliError> {
    match flag {
        'o' => options.output = Some(value.to_string()),
        'H' => options.headers.push(parse_header(value)?),
        'X' => options.method = Some(parse_method(value)?),
        'd' => options.data = Some(value.as_bytes().to_vec()),
        'A' => options.user_agent = Some(value.to_string()),
        _ => unreachable!("flag com valor fora da tabela: {flag}"),
    }
    Ok(())
}

/// `-H "Nome: valor"`: nome antes do primeiro `:`, valor sem os
/// espaços das pontas.
fn parse_header(texto: &str) -> Result<(String, String), CliError> {
    let invalido = || {
        usage(format!(
            "header inválido (esperado \"Nome: valor\"): {texto}"
        ))
    };
    let (name, value) = texto.split_once(':').ok_or_else(invalido)?;
    let name = name.trim();
    if name.is_empty() {
        return Err(invalido());
    }
    Ok((name.to_string(), value.trim().to_string()))
}

/// `-X`: só os métodos do núcleo, sem distinguir caixa.
fn parse_method(texto: &str) -> Result<Method, CliError> {
    match texto.to_ascii_uppercase().as_str() {
        "GET" => Ok(Method::Get),
        "HEAD" => Ok(Method::Head),
        "POST" => Ok(Method::Post),
        "PUT" => Ok(Method::Put),
        "DELETE" => Ok(Method::Delete),
        _ => Err(usage(format!(
            "método fora do núcleo (GET, HEAD, POST, PUT, DELETE): {texto}"
        ))),
    }
}

/// Monta o `Request` das opções — incluindo a recusa explícita:
/// esquema da V1 com método diferente de `GET` ou com corpo é
/// `ERR_UNSUPPORTED_METHOD`, antes de qualquer despacho.
pub fn build_request(options: &Options) -> Result<Request, CliError> {
    let url = Url::parse(&options.url)?;
    let method = options.method.unwrap_or(if options.data.is_some() {
        Method::Post
    } else {
        Method::Get
    });
    let mut headers = options.headers.clone();
    if let Some(agent) = &options.user_agent {
        headers.retain(|(name, _)| !name.eq_ignore_ascii_case("user-agent"));
        headers.push(("User-Agent".to_string(), agent.clone()));
    }
    if classify(url.scheme()) == SchemeClass::V1
        && (method != Method::Get || options.data.is_some())
    {
        return Err(CaracolError::UnsupportedMethod {
            scheme: url.scheme().to_string(),
            method: method.as_str().to_string(),
        }
        .into());
    }
    Ok(Request {
        url,
        method,
        headers,
        body: options.data.clone(),
    })
}

/// Executa a invocação: monta o pedido, despacha pelo registro com
/// a política de redirects, escreve status/headers (com `-i`) e o
/// corpo em `body_out`, diagnósticos em `diag`, e devolve o código
/// de saída da classe do desfecho.
pub fn execute(
    options: &Options,
    registry: &Registry,
    body_out: &mut dyn Write,
    diag: &mut dyn Write,
) -> i32 {
    let request = match build_request(options) {
        Ok(request) => request,
        Err(error) => {
            let _ = writeln!(diag, "{error}");
            return error.exit_code();
        }
    };
    if options.verbose {
        let _ = writeln!(
            diag,
            "> {} {}",
            request.method.as_str(),
            request.url.as_str()
        );
    }
    let policy = InputPolicy {
        input: options.input.clone(),
        redirects: RedirectPolicy {
            max_redirects: options.max_redirects,
        },
    };
    let mut response = match policy.follow(registry, &request) {
        Ok(response) => response,
        Err(error) => return fail(diag, &error),
    };
    if options.verbose {
        let _ = writeln!(diag, "< {}", response.status);
    }
    if options.include
        && let Err(error) = write_head(&response, body_out)
    {
        return io_failure(diag, &error);
    }
    if let Some(code) = pump_body(&mut response, body_out, diag) {
        return code;
    }
    if let Err(error) = body_out.flush() {
        return io_failure(diag, &error);
    }
    0
}

/// Diagnostica um erro do núcleo em `diag` e devolve o código de
/// saída da classe dele.
fn fail(diag: &mut dyn Write, error: &CaracolError) -> i32 {
    let _ = writeln!(diag, "{error}");
    exit_code_for(error)
}

/// Bombeia o corpo da resposta, pedaço a pedaço, para o destino.
/// `None` = corpo entregue até o fim; `Some(código)` = a entrega
/// falhou (erro do fluxo ou de E/S) e o desfecho já foi
/// diagnosticado em `diag`.
fn pump_body(
    response: &mut Response,
    body_out: &mut dyn Write,
    diag: &mut dyn Write,
) -> Option<i32> {
    loop {
        match response.body.next_chunk() {
            Some(Ok(chunk)) => {
                if let Err(error) = body_out.write_all(&chunk) {
                    return Some(io_failure(diag, &error));
                }
            }
            Some(Err(error)) => return Some(fail(diag, &error)),
            None => return None,
        }
    }
}

/// A cabeça da saída do `-i`: linha do código de status, uma linha
/// `Nome: valor` por header e uma linha em branco.
fn write_head(response: &Response, out: &mut dyn Write) -> std::io::Result<()> {
    writeln!(out, "{}", response.status)?;
    for (name, value) in &response.headers {
        writeln!(out, "{name}: {value}")?;
    }
    writeln!(out)?;
    Ok(())
}

/// Falha de E/S no destino do corpo: `ERR_IO`, código 10.
fn io_failure(diag: &mut dyn Write, error: &std::io::Error) -> i32 {
    let _ = writeln!(diag, "ERR_IO: falha de E/S: {error}");
    10
}
