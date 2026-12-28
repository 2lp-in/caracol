//! A flag `--accept-cert` na CLI (ticket #7): parsing, o campo
//! nas opções, a ajuda e o código de saída 13 do
//! `ERR_CERT_CHANGED`.

use caracol::cli::{HELP, Options, Parsed, exit_code_for, parse_args};
use caracol::error::CaracolError;

fn options(args: &[&str]) -> Options {
    let owned: Vec<String> = args.iter().map(|s| s.to_string()).collect();
    match parse_args(&owned).unwrap() {
        Parsed::Run(options) => options,
        outro => panic!("esperava Run, veio {outro:?}"),
    }
}

#[test]
fn accept_cert_desligado_por_padrao() {
    let options = options(&["gemini://capsula.exemplo/"]);
    assert!(!options.accept_cert);
}

#[test]
fn accept_cert_liga_a_flag() {
    let depois = options(&["gemini://capsula.exemplo/", "--accept-cert"]);
    assert!(depois.accept_cert);
    let antes = options(&["--accept-cert", "gemini://capsula.exemplo/"]);
    assert!(antes.accept_cert);
}

#[test]
fn accept_cert_com_valor_e_erro_de_uso() {
    let owned: Vec<String> = vec![
        "gemini://capsula.exemplo/".to_string(),
        "--accept-cert=sim".to_string(),
    ];
    let erro = parse_args(&owned).unwrap_err();
    assert_eq!(erro.code(), "ERR_USAGE");
    assert_eq!(erro.exit_code(), 2);
    assert!(
        erro.to_string().contains("--accept-cert"),
        "sem nomear a flag: {erro}"
    );
}

#[test]
fn ajuda_menciona_a_flag_e_o_codigo_13() {
    assert!(HELP.contains("--accept-cert"), "ajuda sem a flag");
    assert!(HELP.contains("13 ERR_CERT_CHANGED"), "ajuda sem o 13");
}

#[test]
fn cert_changed_tem_saida_13() {
    let erro = CaracolError::CertChanged {
        host: "capsula.exemplo:1965".to_string(),
        stored: "a".repeat(64),
        presented: "b".repeat(64),
    };
    assert_eq!(erro.code(), "ERR_CERT_CHANGED");
    assert_eq!(exit_code_for(&erro), 13);
    let texto = erro.to_string();
    assert!(
        texto.contains("capsula.exemplo:1965"),
        "sem o host: {texto}"
    );
    assert!(texto.contains(&"a".repeat(64)), "sem a guardada: {texto}");
    assert!(
        texto.contains(&"b".repeat(64)),
        "sem a apresentada: {texto}"
    );
    assert!(texto.contains("--accept-cert"), "sem o remédio: {texto}");
}
