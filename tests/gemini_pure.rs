//! As funções puras do adaptador Gemini, exercitadas direto,
//! sem rede: autoridade, porta textual, linha de status e a
//! resolução de redirect relativo. (A prova com TLS de verdade
//! está em `tests/gemini_adapter.rs` e `tests/contract_gemini.rs`.)

use caracol::core::Url;
use caracol::gemini::{authority, parse_port, parse_status_line, resolve_location};

fn autoridade(url: &str) -> (String, u16) {
    authority(&Url::parse(url).unwrap()).unwrap()
}

#[test]
fn autoridade_sem_porta_usa_a_padrao_do_gemini() {
    assert_eq!(
        autoridade("gemini://capsula.exemplo/pagina"),
        ("capsula.exemplo".to_string(), 1965)
    );
}

#[test]
fn autoridade_com_porta_explicita() {
    assert_eq!(
        autoridade("gemini://capsula.exemplo:1966/pagina"),
        ("capsula.exemplo".to_string(), 1966)
    );
}

#[test]
fn autoridade_sem_caminho_nem_barra() {
    assert_eq!(
        autoridade("gemini://capsula.exemplo"),
        ("capsula.exemplo".to_string(), 1965)
    );
}

#[test]
fn autoridade_com_arroba_e_invalida() {
    let erro = authority(&Url::parse("gemini://usuario@capsula.exemplo/").unwrap()).unwrap_err();
    assert_eq!(erro.code(), "ERR_INVALID_URL");
}

#[test]
fn autoridade_vazia_e_invalida() {
    let erro = authority(&Url::parse("gemini:///caminho").unwrap()).unwrap_err();
    assert_eq!(erro.code(), "ERR_INVALID_URL");
}

#[test]
fn autoridade_so_com_porta_e_invalida() {
    let erro = authority(&Url::parse("gemini://:1965/caminho").unwrap()).unwrap_err();
    assert_eq!(erro.code(), "ERR_INVALID_URL");
}

#[test]
fn autoridade_ipv6_sem_porta_usa_a_padrao() {
    assert_eq!(
        autoridade("gemini://[::1]/pagina"),
        ("::1".to_string(), 1965)
    );
}

#[test]
fn autoridade_ipv6_com_porta() {
    assert_eq!(
        autoridade("gemini://[::1]:1966/pagina"),
        ("::1".to_string(), 1966)
    );
}

#[test]
fn autoridade_ipv6_sem_fecha_colchete_e_invalida() {
    let erro = authority(&Url::parse("gemini://[::1/pagina").unwrap()).unwrap_err();
    assert_eq!(erro.code(), "ERR_INVALID_URL");
}

#[test]
fn autoridade_ipv6_com_sufixo_estranho_e_invalida() {
    let erro = authority(&Url::parse("gemini://[::1]xyz/pagina").unwrap()).unwrap_err();
    assert_eq!(erro.code(), "ERR_INVALID_URL");
}

#[test]
fn autoridade_ipv6_vazia_e_invalida() {
    let erro = authority(&Url::parse("gemini://[]/pagina").unwrap()).unwrap_err();
    assert_eq!(erro.code(), "ERR_INVALID_URL");
}

#[test]
fn porta_textual_so_aceita_digitos_no_intervalo() {
    assert_eq!(parse_port("1965"), Some(1965));
    assert_eq!(parse_port("0"), Some(0));
    assert_eq!(parse_port("65535"), Some(65535));
    assert_eq!(parse_port("65536"), None);
    assert_eq!(parse_port(""), None);
    assert_eq!(parse_port("abc"), None);
    assert_eq!(parse_port("19a5"), None);
    // O `parse` de `u16` aceitaria o sinal; a porta do fio, não.
    assert_eq!(parse_port("+1965"), None);
    assert_eq!(parse_port("-1"), None);
}

#[test]
fn linha_de_status_com_meta() {
    assert_eq!(
        parse_status_line(b"20 text/gemini").unwrap(),
        (20, "text/gemini".to_string())
    );
}

#[test]
fn linha_de_status_sem_meta() {
    assert_eq!(parse_status_line(b"20").unwrap(), (20, String::new()));
}

#[test]
fn linha_de_status_com_cr_no_fim() {
    assert_eq!(
        parse_status_line(b"51 nao encontrado\r").unwrap(),
        (51, "nao encontrado".to_string())
    );
}

#[test]
fn linha_de_status_malformada() {
    let casos: [&[u8]; 6] = [b"2", b"2x", b"200", b"20\tmeta", b"", b"XX meta"];
    for linha in casos {
        let erro = parse_status_line(linha).unwrap_err();
        assert_eq!(erro.code(), "ERR_PROTOCOL", "linha: {linha:?}");
    }
}

#[test]
fn resolucao_alvo_absoluto_passa_como_veio() {
    assert_eq!(
        resolve_location("gemini://a.exemplo/pag", "https://outro.exemplo/x"),
        "https://outro.exemplo/x"
    );
}

#[test]
fn resolucao_alvo_com_autoridade_herda_o_esquema() {
    assert_eq!(
        resolve_location("gemini://a.exemplo/pag", "//outro.exemplo/x"),
        "gemini://outro.exemplo/x"
    );
}

#[test]
fn resolucao_caminho_absoluto_herda_esquema_e_autoridade() {
    assert_eq!(
        resolve_location("gemini://a.exemplo/dir/pag", "/nova"),
        "gemini://a.exemplo/nova"
    );
}

#[test]
fn resolucao_so_query_troca_a_query_e_mantem_o_caminho() {
    assert_eq!(
        resolve_location("gemini://a.exemplo/busca?x=1", "?y=2"),
        "gemini://a.exemplo/busca?y=2"
    );
}

#[test]
fn resolucao_relativa_funde_no_diretorio() {
    assert_eq!(
        resolve_location("gemini://a.exemplo/dir/pag", "outra"),
        "gemini://a.exemplo/dir/outra"
    );
}

#[test]
fn resolucao_relativa_com_ponto() {
    assert_eq!(
        resolve_location("gemini://a.exemplo/dir/pag", "./outra"),
        "gemini://a.exemplo/dir/outra"
    );
}

#[test]
fn resolucao_relativa_sobe_um_nivel() {
    assert_eq!(
        resolve_location("gemini://a.exemplo/a/b/pag", "../topo"),
        "gemini://a.exemplo/a/topo"
    );
}

#[test]
fn resolucao_relativa_acima_da_raiz_para_na_raiz() {
    assert_eq!(
        resolve_location("gemini://a.exemplo/pag", "../topo"),
        "gemini://a.exemplo/topo"
    );
    assert_eq!(
        resolve_location("gemini://a.exemplo/pag", "../../topo"),
        "gemini://a.exemplo/topo"
    );
}

#[test]
fn resolucao_relativa_com_query_propria() {
    assert_eq!(
        resolve_location("gemini://a.exemplo/dir/pag?velha=1", "outra?nova=2"),
        "gemini://a.exemplo/dir/outra?nova=2"
    );
}

#[test]
fn resolucao_descarta_fragmento() {
    assert_eq!(
        resolve_location("gemini://a.exemplo/x", "/y#secao"),
        "gemini://a.exemplo/y"
    );
    assert_eq!(
        resolve_location("gemini://a.exemplo/x", "#secao"),
        "gemini://a.exemplo/x"
    );
}

#[test]
fn resolucao_base_sem_caminho() {
    assert_eq!(
        resolve_location("gemini://a.exemplo", "pagina"),
        "gemini://a.exemplo/pagina"
    );
}

#[test]
fn resolucao_base_com_diretorio_aberto() {
    assert_eq!(
        resolve_location("gemini://a.exemplo/dir/", "pagina"),
        "gemini://a.exemplo/dir/pagina"
    );
}

#[test]
fn resolucao_alvo_vazio_e_a_propria_base() {
    assert_eq!(
        resolve_location("gemini://a.exemplo/pag", ""),
        "gemini://a.exemplo/pag"
    );
}

#[test]
fn resolucao_alvo_ponto_e_o_diretorio() {
    assert_eq!(
        resolve_location("gemini://a.exemplo/dir/pag", "."),
        "gemini://a.exemplo/dir/"
    );
    assert_eq!(
        resolve_location("gemini://a.exemplo/dir/pag", ".."),
        "gemini://a.exemplo/"
    );
}
