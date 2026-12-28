//! Parsing da CLI (modelo do curl): flags da spec §5, agrupamento,
//! valores colados e erros `ERR_USAGE` nomeados.

use caracol::cli::{CliError, Parsed, parse_args};
use caracol::core::Method;

fn args(valores: &[&str]) -> Vec<String> {
    valores.iter().map(|v| v.to_string()).collect()
}

fn run(valores: &[&str]) -> caracol::cli::Options {
    match parse_args(&args(valores)) {
        Ok(Parsed::Run(options)) => options,
        outro => panic!("esperava Parsed::Run, veio {outro:?}"),
    }
}

fn erro(valores: &[&str]) -> CliError {
    match parse_args(&args(valores)) {
        Err(erro) => erro,
        Ok(outro) => panic!("esperava erro, veio {outro:?}"),
    }
}

#[test]
fn url_sozinha_usa_os_padroes_da_spec() {
    let options = run(&["gemini://capsula.exemplo/"]);
    assert_eq!(options.url, "gemini://capsula.exemplo/");
    assert_eq!(options.output, None);
    assert!(!options.include);
    assert!(!options.verbose);
    assert!(options.headers.is_empty());
    assert_eq!(options.method, None);
    assert_eq!(options.data, None);
    assert_eq!(options.user_agent, None);
    assert_eq!(options.max_redirects, 5);
}

#[test]
fn sem_url_e_erro_de_uso() {
    let e = erro(&[]);
    assert_eq!(e.code(), "ERR_USAGE");
    assert_eq!(e.exit_code(), 2);
}

#[test]
fn duas_urls_e_erro_de_uso() {
    let e = erro(&["gemini://a.exemplo/", "ipfs://bafyexemplo"]);
    assert_eq!(e.code(), "ERR_USAGE");
}

#[test]
fn ajuda_e_saida_antecipada() {
    assert!(matches!(parse_args(&args(&["-h"])), Ok(Parsed::Help)));
    assert!(matches!(parse_args(&args(&["--help"])), Ok(Parsed::Help)));
    assert!(matches!(
        parse_args(&args(&["-h", "gemini://a.exemplo/"])),
        Ok(Parsed::Help)
    ));
}

#[test]
fn versao_e_saida_antecipada() {
    assert!(matches!(
        parse_args(&args(&["--version"])),
        Ok(Parsed::Version)
    ));
}

#[test]
fn flags_booleanas_agrupam() {
    let options = run(&["-iv", "gemini://a.exemplo/"]);
    assert!(options.include);
    assert!(options.verbose);
}

#[test]
fn output_separado_e_colado() {
    let separado = run(&["-o", "saida.bin", "gemini://a.exemplo/"]);
    assert_eq!(separado.output.as_deref(), Some("saida.bin"));
    let colado = run(&["-osaida.bin", "gemini://a.exemplo/"]);
    assert_eq!(colado.output.as_deref(), Some("saida.bin"));
}

#[test]
fn max_redirects_nas_duas_formas() {
    let separado = run(&["--max-redirects", "3", "gemini://a.exemplo/"]);
    assert_eq!(separado.max_redirects, 3);
    let colado = run(&["--max-redirects=0", "gemini://a.exemplo/"]);
    assert_eq!(colado.max_redirects, 0);
}

#[test]
fn max_redirects_invalido_e_erro_de_uso() {
    let e = erro(&["--max-redirects", "muitos", "gemini://a.exemplo/"]);
    assert_eq!(e.code(), "ERR_USAGE");
    assert!(e.to_string().contains("--max-redirects"), "erro: {e}");
}

#[test]
fn header_valido_e_repetivel() {
    let options = run(&["-H", "X-Um: 1", "-H", "X-Dois: dois", "gemini://a.exemplo/"]);
    assert_eq!(
        options.headers,
        vec![
            ("X-Um".to_string(), "1".to_string()),
            ("X-Dois".to_string(), "dois".to_string()),
        ]
    );
}

#[test]
fn header_sem_dois_pontos_e_erro_de_uso() {
    let e = erro(&["-H", "semvalor", "gemini://a.exemplo/"]);
    assert_eq!(e.code(), "ERR_USAGE");
}

#[test]
fn header_sem_nome_e_erro_de_uso() {
    let e = erro(&["-H", ": valor", "gemini://a.exemplo/"]);
    assert_eq!(e.code(), "ERR_USAGE");
}

#[test]
fn metodo_sem_distinguir_caixa() {
    let options = run(&["-X", "post", "gemini://a.exemplo/"]);
    assert_eq!(options.method, Some(Method::Post));
}

#[test]
fn metodos_put_e_delete_do_nucleo() {
    let put = run(&["-X", "PUT", "gemini://a.exemplo/"]);
    assert_eq!(put.method, Some(Method::Put));
    let delete = run(&["-X", "delete", "gemini://a.exemplo/"]);
    assert_eq!(delete.method, Some(Method::Delete));
}

#[test]
fn metodo_fora_do_nucleo_e_erro_de_uso() {
    let e = erro(&["-X", "PATCH", "gemini://a.exemplo/"]);
    assert_eq!(e.code(), "ERR_USAGE");
    assert!(e.to_string().contains("PATCH"), "erro: {e}");
}

#[test]
fn dados_guardam_os_bytes() {
    let options = run(&["-d", "a=1&b=2", "gemini://a.exemplo/"]);
    assert_eq!(options.data.as_deref(), Some(b"a=1&b=2".as_slice()));
}

#[test]
fn agente_fica_guardado() {
    let options = run(&["-A", "CaracolTeste/1.0", "gemini://a.exemplo/"]);
    assert_eq!(options.user_agent.as_deref(), Some("CaracolTeste/1.0"));
}

#[test]
fn flag_desconhecida_e_erro_de_uso_nomeado() {
    let e = erro(&["--teletransporte", "gemini://a.exemplo/"]);
    assert_eq!(e.code(), "ERR_USAGE");
    assert!(e.to_string().contains("--teletransporte"), "erro: {e}");
    let e = erro(&["-Z", "gemini://a.exemplo/"]);
    assert_eq!(e.code(), "ERR_USAGE");
    assert!(e.to_string().contains("-Z"), "erro: {e}");
}

#[test]
fn input_chegou_no_ticket_6_e_e_conhecido() {
    // No #4 esta prova era o contrário (a flag desconhecida
    // caía em ERR_USAGE); a premissa expirou com o #6, que ligou
    // a flag — a suíte detalhada dela mora em tests/input_cli.rs.
    let o = run(&["--input", "resposta", "gemini://a.exemplo/"]);
    assert_eq!(o.input.as_deref(), Some("resposta"));
}

#[test]
fn valor_faltando_e_erro_de_uso() {
    for flag in ["-o", "-H", "-X", "-d", "-A", "--max-redirects"] {
        let e = erro(&[flag]);
        assert_eq!(e.code(), "ERR_USAGE", "flag {flag}");
        assert!(e.to_string().contains(flag), "erro de {flag}: {e}");
    }
}

#[test]
fn hifen_sozinho_e_url_posicional() {
    let options = run(&["-"]);
    assert_eq!(options.url, "-");
}

#[test]
fn ajuda_dentro_de_grupo_de_flags() {
    assert!(matches!(parse_args(&args(&["-ih"])), Ok(Parsed::Help)));
    assert!(matches!(
        parse_args(&args(&["-vi", "gemini://a.exemplo/"])),
        Ok(Parsed::Run(_))
    ));
}

#[test]
fn duplo_hifen_encerra_as_flags() {
    let options = run(&["--", "-nao-e-flag"]);
    assert_eq!(options.url, "-nao-e-flag");
}

#[test]
fn opcoes_depois_da_url() {
    let options = run(&["gemini://a.exemplo/", "-i", "-o", "saida.bin"]);
    assert!(options.include);
    assert_eq!(options.output.as_deref(), Some("saida.bin"));
}
