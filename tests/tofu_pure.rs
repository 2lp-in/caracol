//! As funções puras da TOFU (ticket #7): digital, parsing e
//! serialização da store, caminho XDG, chave e a tabela de
//! decisão — sem rede e sem tocar na store de verdade de quem
//! roda a suíte (cada prova de arquivo usa um diretório
//! temporário próprio).

use std::collections::BTreeMap;
use std::path::PathBuf;

use caracol::tofu::{Decision, Store, decide, fingerprint_hex, parse_store, serialize_store};
use caracol::tofu::{store_key, store_path};

#[test]
fn digital_e_o_sha256_do_der() {
    // SHA-256 de "abc": vetor conhecido do FIPS 180-4.
    assert_eq!(
        fingerprint_hex(b"abc"),
        "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
    );
    // SHA-256 da entrada vazia: idem.
    assert_eq!(
        fingerprint_hex(b""),
        "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
    );
}

#[test]
fn parse_aceita_comentarios_e_linhas_em_branco() {
    let (a, b) = ("a".repeat(64), "b".repeat(64));
    let texto = format!("# store de teste\n\n127.0.0.1:1965 {a}\ncapsula.exemplo:1965 {b}\n");
    let mapa = parse_store(&texto).unwrap();
    assert_eq!(mapa.len(), 2);
    assert_eq!(mapa.get("127.0.0.1:1965"), Some(&a));
    assert_eq!(mapa.get("capsula.exemplo:1965"), Some(&b));
}

#[test]
fn serializacao_e_deterministica_e_faz_ida_e_volta() {
    let (a, b, c) = ("a".repeat(64), "b".repeat(64), "c".repeat(64));
    let mut mapa = BTreeMap::new();
    mapa.insert("z.exemplo:1965".to_string(), b.clone());
    mapa.insert("a.exemplo:1965".to_string(), a.clone());
    mapa.insert("[::1]:1965".to_string(), c.clone());
    let texto = serialize_store(&mapa);
    assert_eq!(
        texto,
        format!("[::1]:1965 {c}\na.exemplo:1965 {a}\nz.exemplo:1965 {b}\n")
    );
    assert_eq!(parse_store(&texto).unwrap(), mapa);
}

#[test]
fn parse_rejeita_linha_sem_digital() {
    let erro = parse_store("capsula.exemplo:1965\n").unwrap_err();
    assert_eq!(erro.code(), "ERR_PROTOCOL");
    assert!(erro.to_string().contains("linha 1"), "sem a linha: {erro}");
}

#[test]
fn parse_rejeita_digital_que_nao_e_sha256_hex() {
    let erro = parse_store("capsula.exemplo:1965 xyz!\n").unwrap_err();
    assert_eq!(erro.code(), "ERR_PROTOCOL");
}

#[test]
fn parse_rejeita_digital_curta_mesmo_hex() {
    // Tamanho e alfabeto são as duas metades da validação:
    // curta e só-hex também não é um SHA-256.
    let erro = parse_store("capsula.exemplo:1965 aaaa\n").unwrap_err();
    assert_eq!(erro.code(), "ERR_PROTOCOL");
}

#[test]
fn parse_rejeita_digital_do_tamanho_certo_com_caractere_fora_do_hex() {
    let mut digital = "a".repeat(63);
    digital.push('!');
    let erro = parse_store(&format!("capsula.exemplo:1965 {digital}\n")).unwrap_err();
    assert_eq!(erro.code(), "ERR_PROTOCOL");
}

#[test]
fn parse_rejeita_token_extra_na_linha() {
    let digital = "a".repeat(64);
    let erro = parse_store(&format!("capsula.exemplo:1965 {digital} extra\n")).unwrap_err();
    assert_eq!(erro.code(), "ERR_PROTOCOL");
}

#[test]
fn chave_de_ipv6_vai_entre_colchetes() {
    assert_eq!(store_key("::1", 1965), "[::1]:1965");
    assert_eq!(store_key("127.0.0.1", 1965), "127.0.0.1:1965");
    assert_eq!(store_key("capsula.exemplo", 2999), "capsula.exemplo:2999");
}

#[test]
fn caminho_usa_xdg_data_home_absoluto() {
    let caminho = store_path(Some("/dados/xdg"), Some("/home/fulana"));
    assert_eq!(caminho, PathBuf::from("/dados/xdg/caracol/known_hosts"));
}

#[test]
fn caminho_ignora_xdg_relativo_e_cai_pro_home() {
    let caminho = store_path(Some("relativo/xdg"), Some("/home/fulana"));
    assert_eq!(
        caminho,
        PathBuf::from("/home/fulana/.local/share/caracol/known_hosts")
    );
}

#[test]
fn caminho_sem_xdg_usa_local_share_do_home() {
    let caminho = store_path(None, Some("/home/fulana"));
    assert_eq!(
        caminho,
        PathBuf::from("/home/fulana/.local/share/caracol/known_hosts")
    );
    let caminho = store_path(Some(""), Some("/home/fulana"));
    assert_eq!(
        caminho,
        PathBuf::from("/home/fulana/.local/share/caracol/known_hosts")
    );
}

#[test]
fn decisao_sem_entrada_pina() {
    assert_eq!(decide(None, &"a".repeat(64), false), Decision::Pin);
    assert_eq!(decide(None, &"a".repeat(64), true), Decision::Pin);
}

#[test]
fn decisao_com_digital_igual_casa() {
    let digital = "a".repeat(64);
    assert_eq!(decide(Some(&digital), &digital, false), Decision::Match);
    assert_eq!(decide(Some(&digital), &digital, true), Decision::Match);
}

#[test]
fn decisao_com_digital_diferente_sem_aceite_recusa() {
    let guardada = "a".repeat(64);
    let apresentada = "b".repeat(64);
    assert_eq!(
        decide(Some(&guardada), &apresentada, false),
        Decision::Reject
    );
}

#[test]
fn decisao_com_digital_diferente_com_aceite_atualiza() {
    let guardada = "a".repeat(64);
    let apresentada = "b".repeat(64);
    assert_eq!(
        decide(Some(&guardada), &apresentada, true),
        Decision::Update
    );
}

fn diretorio_temporario(nome: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("caracol-tofu-pure-{}-{nome}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    dir
}

#[test]
fn store_inexistente_carrega_vazia() {
    let dir = diretorio_temporario("inexistente");
    let store = Store::load(dir.join("sub/known_hosts")).unwrap();
    assert!(store.is_empty());
}

#[test]
fn store_em_caminho_que_e_diretorio_e_erro_nao_store_vazia() {
    // Ler um diretório falha sem ser NotFound: não pode virar
    // "store vazia" — estado de confiança ilegível é fail-fast.
    let dir = diretorio_temporario("diretorio");
    std::fs::create_dir_all(&dir).unwrap();
    let erro = Store::load(dir.clone()).unwrap_err();
    assert_eq!(erro.code(), "ERR_PROTOCOL");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn store_com_entrada_nao_e_vazia() {
    let dir = diretorio_temporario("nao-vazia");
    let caminho = dir.join("known_hosts");
    let mut store = Store::load(caminho).unwrap();
    assert!(store.is_empty());
    store.insert("a.exemplo:1965", &"a".repeat(64));
    assert!(!store.is_empty());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn store_salva_criando_diretorio_e_recarrega() {
    let dir = diretorio_temporario("salva");
    let caminho = dir.join("caracol/known_hosts");
    let mut store = Store::load(caminho.clone()).unwrap();
    store.insert("b.exemplo:1965", &"b".repeat(64));
    store.insert("a.exemplo:1965", &"a".repeat(64));
    store.save().unwrap();
    let texto = std::fs::read_to_string(&caminho).unwrap();
    assert_eq!(
        texto,
        format!(
            "a.exemplo:1965 {}\nb.exemplo:1965 {}\n",
            "a".repeat(64),
            "b".repeat(64)
        )
    );
    let relida = Store::load(caminho).unwrap();
    assert_eq!(relida.get("a.exemplo:1965"), Some("a".repeat(64).as_str()));
    let _ = std::fs::remove_dir_all(&dir);
}
