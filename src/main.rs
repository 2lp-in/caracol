//! Binário `caracol`: o adaptador fino de I/O sobre `caracol::cli`.
//!
//! Lê o argv, resolve o destino do corpo (stdout ou o arquivo de
//! `-o`), monta o registro — com o adaptador Gemini do ticket #5,
//! a store TOFU padrão e a flag `--accept-cert` das opções, e o
//! adaptador IPFS do ticket #9 com o backend `embed` de
//! produção pros esquemas `ipfs`/`ipns` — e devolve ao
//! processo o código de saída da CLI. Nenhuma regra mora aqui; a
//! lógica está em `caracol::cli`.

use std::fs::File;
use std::io::{self, Write};

use caracol::cli::{self, Parsed};
use caracol::gemini::GeminiPort;
use caracol::ipfs::{EmbedBackend, IpfsPort};
use caracol::registry::Registry;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    std::process::exit(run(&args));
}

fn run(args: &[String]) -> i32 {
    match cli::parse_args(args) {
        Ok(Parsed::Help) => {
            print!("{}", cli::HELP);
            0
        }
        Ok(Parsed::Version) => {
            println!("caracol {}", caracol::VERSION);
            0
        }
        Ok(Parsed::Run(options)) => {
            let mut registry = Registry::new();
            registry.register(
                "gemini",
                Box::new(GeminiPort::with_tofu_store(
                    caracol::tofu::default_store_path(),
                    options.accept_cert,
                )),
            );
            registry.register("ipfs", Box::new(IpfsPort::new(EmbedBackend::default())));
            registry.register("ipns", Box::new(IpfsPort::new(EmbedBackend::default())));
            let stderr = io::stderr();
            let mut diag = stderr.lock();
            match &options.output {
                Some(path) => match File::create(path) {
                    Ok(mut file) => cli::execute(&options, &registry, &mut file, &mut diag),
                    Err(error) => {
                        let _ = writeln!(diag, "ERR_IO: não foi possível abrir {path}: {error}");
                        10
                    }
                },
                None => {
                    let stdout = io::stdout();
                    let mut out = stdout.lock();
                    cli::execute(&options, &registry, &mut out, &mut diag)
                }
            }
        }
        Err(error) => {
            eprintln!("{error}");
            eprintln!("uso: caracol <url> [opções] (veja --help)");
            error.exit_code()
        }
    }
}
