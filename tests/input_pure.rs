//! Funções puras da resposta ao status 10/11 (ticket #6): a
//! codificação percent-encoded do valor e a montagem da URL
//! respondida com o teto de 1024 bytes — sem rede, sem porta.

use caracol::core::Url;
use caracol::input::{MAX_URL_BYTES, answered_url, percent_encode_query};

#[test]
fn codificacao_valor_vazio_e_vazio() {
    assert_eq!(percent_encode_query(""), "");
}

#[test]
fn codificacao_nao_reservados_passam_crus() {
    let crus = "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-._~";
    assert_eq!(percent_encode_query(crus), crus);
}

#[test]
fn codificacao_espaco_e_percent_20_nunca_mais() {
    assert_eq!(percent_encode_query("tempo bom"), "tempo%20bom");
    assert_eq!(percent_encode_query("a+b"), "a%2Bb");
}

#[test]
fn codificacao_reservados_da_query_sao_codificados() {
    assert_eq!(percent_encode_query("a&b=c"), "a%26b%3Dc");
    assert_eq!(percent_encode_query("a/b?c#d"), "a%2Fb%3Fc%23d");
    assert_eq!(percent_encode_query("100%"), "100%25");
    assert_eq!(percent_encode_query("@:"), "%40%3A");
}

#[test]
fn codificacao_utf8_vira_bytes_percentuais() {
    assert_eq!(percent_encode_query("ç"), "%C3%A7");
    assert_eq!(percent_encode_query("coração"), "cora%C3%A7%C3%A3o");
    assert_eq!(percent_encode_query("🔑"), "%F0%9F%94%91");
}

#[test]
fn codificacao_controle_e_quebra_de_linha() {
    assert_eq!(percent_encode_query("a\nb"), "a%0Ab");
    assert_eq!(percent_encode_query("a\tb"), "a%09b");
}

#[test]
fn url_respondida_e_a_mesma_url_mais_a_query_codificada() {
    let url = Url::parse("gemini://capsula.exemplo/busca").unwrap();
    assert_eq!(
        answered_url(&url, "tempo bom").unwrap(),
        "gemini://capsula.exemplo/busca?tempo%20bom"
    );
}

#[test]
fn url_respondida_no_teto_exato_passa() {
    let url = Url::parse("gemini://capsula.exemplo/busca").unwrap();
    // O que cabe de valor cru ('a' não codifica): o teto menos a
    // URL e o '?'.
    let folga = MAX_URL_BYTES - url.as_str().len() - 1;
    let valor = "a".repeat(folga);
    let respondida = answered_url(&url, &valor).unwrap();
    assert_eq!(respondida.len(), MAX_URL_BYTES);
}

#[test]
fn url_respondida_um_byte_alem_do_teto_e_erro_nomeado() {
    let url = Url::parse("gemini://capsula.exemplo/busca").unwrap();
    let folga = MAX_URL_BYTES - url.as_str().len() - 1;
    let valor = "a".repeat(folga + 1);
    let erro = answered_url(&url, &valor).unwrap_err();
    assert_eq!(erro.code(), "ERR_INPUT_TOO_LONG");
}

#[test]
fn teto_conta_o_valor_codificado_nao_o_cru() {
    let url = Url::parse("gemini://capsula.exemplo/busca").unwrap();
    // Cada espaço vira 3 bytes ("%20"): um valor cru curto pode
    // estourar o teto depois de codificado.
    let espacos = MAX_URL_BYTES / 3 + 1;
    let valor = " ".repeat(espacos);
    let erro = answered_url(&url, &valor).unwrap_err();
    assert_eq!(erro.code(), "ERR_INPUT_TOO_LONG");
}
