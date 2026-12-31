//! A parte pura do IPFS (ticket #9): interpretação da URL, tabela
//! de MIME, renderização da listagem, classificação de nomes e
//! os erros novos — sem nenhum I/O. O desenho é
//! `docs/dev/ipfs.md`; a norma, a spec §7 e o ADR-0003/0005.

use std::time::Duration;

use caracol::cli::exit_code_for;
use caracol::error::CaracolError;
use caracol::ipfs::{
    DEFAULT_TIMEOUT, DirEntry, EmbedBackend, IpfsTarget, decode_segment, is_ipns_id, mime_for_name,
    parse_target, render_listing,
};

/// CIDv1 do arquivo conhecido do spike do #8.
const CID_FILE: &str = "bafkreie536ev3gfgiezo3txe3un3ckktogc6yhs2yghs7sk2c2drxvpv6y";
/// CIDv0 clássico (o diretório de readmes do exemplo público).
const CID_V0: &str = "QmYwAPJzv5CZsnA625s3Xf2nemtYgPpHdWEz79ojWnPbdG";

#[test]
fn target_ipfs_sem_caminho() {
    let target = parse_target("ipfs", CID_FILE).expect("CID válido");
    assert_eq!(
        target,
        IpfsTarget::Ipfs {
            cid: CID_FILE.to_string(),
            path: Vec::new(),
            trailing_slash: false,
        }
    );
}

#[test]
fn target_ipfs_com_caminho_e_barra_final() {
    let target = parse_target("ipfs", &format!("{CID_V0}/docs/intro/")).expect("CID válido");
    assert_eq!(
        target,
        IpfsTarget::Ipfs {
            cid: CID_V0.to_string(),
            path: vec!["docs".to_string(), "intro".to_string()],
            trailing_slash: true,
        }
    );
}

#[test]
fn target_ipfs_cid_invalido_eh_err_invalid_cid() {
    for rest in ["nao-e-cid", "Qm!!invalido", "bafkrei curto"] {
        let error = parse_target("ipfs", rest).expect_err("CID inválido deve falhar");
        assert_eq!(error.code(), "ERR_INVALID_CID", "para {rest}");
    }
}

#[test]
fn target_ipfs_vazio_eh_url_invalida() {
    let error = parse_target("ipfs", "").expect_err("sem raiz deve falhar");
    assert_eq!(error.code(), "ERR_INVALID_URL");
    let error = parse_target("ipfs", "/so/caminho").expect_err("sem raiz deve falhar");
    assert_eq!(error.code(), "ERR_INVALID_URL");
}

#[test]
fn target_ipns_dominio_e_id() {
    let target = parse_target("ipns", "example.com/docs").expect("domínio válido");
    assert_eq!(
        target,
        IpfsTarget::Ipns {
            name: "example.com".to_string(),
            path: vec!["docs".to_string()],
            trailing_slash: false,
        }
    );
    let target = parse_target("ipns", CID_FILE).expect("id válido");
    assert_eq!(
        target,
        IpfsTarget::Ipns {
            name: CID_FILE.to_string(),
            path: Vec::new(),
            trailing_slash: false,
        }
    );
    let error = parse_target("ipns", "").expect_err("sem nome deve falhar");
    assert_eq!(error.code(), "ERR_INVALID_URL");
}

#[test]
fn target_segmentos_percent_decodificados() {
    let target = parse_target("ipfs", &format!("{CID_FILE}/a%20b/c%3Ad.txt")).expect("CID válido");
    let IpfsTarget::Ipfs { path, .. } = target else {
        panic!("esperava alvo ipfs");
    };
    assert_eq!(path, vec!["a b".to_string(), "c:d.txt".to_string()]);
}

#[test]
fn decode_segment_casos() {
    assert_eq!(decode_segment("%41%42"), "AB");
    assert_eq!(decode_segment("%zz"), "%zz");
    assert_eq!(decode_segment("%4"), "%4");
    assert_eq!(decode_segment("a+b"), "a+b");
    assert_eq!(decode_segment("puro"), "puro");
}

#[test]
fn decode_segment_hex_com_letras_minusculas_e_maiusculas() {
    // Dígitos hexadecimais em letra (a–f e A–F) têm que valer pelo
    // valor, não só dígitos 0–9: sem estes casos, apagar um braço de
    // letra do `hex` ou trocar a aritmética dele não quebrava nada.
    assert_eq!(decode_segment("%2f"), "/");
    assert_eq!(decode_segment("%2F"), "/");
    assert_eq!(decode_segment("%3a"), ":");
    assert_eq!(decode_segment("%3A"), ":");
    assert_eq!(decode_segment("%4b"), "K");
    assert_eq!(decode_segment("%4B"), "K");
    assert_eq!(decode_segment("%c3%a9"), "é");
    assert_eq!(decode_segment("%C3%A9"), "é");
    assert_eq!(decode_segment("a%2fb%3Ac"), "a/b:c");
}

#[test]
fn classificacao_de_nome_ipns() {
    assert!(is_ipns_id(CID_FILE));
    assert!(is_ipns_id(CID_V0));
    assert!(!is_ipns_id("example.com"));
    assert!(!is_ipns_id(""));
}

#[test]
fn mime_por_extensao() {
    assert_eq!(mime_for_name("index.html"), "text/html");
    assert_eq!(mime_for_name("LEIA.txt"), "text/plain");
    assert_eq!(mime_for_name("foto.JPG"), "image/jpeg");
    assert_eq!(mime_for_name("dados.json"), "application/json");
    assert_eq!(mime_for_name("modulo.wasm"), "application/wasm");
    assert_eq!(mime_for_name("arquivo.tar.gz"), "application/gzip");
    assert_eq!(mime_for_name("sem-extensao"), "application/octet-stream");
    assert_eq!(mime_for_name("x.desconhecida"), "application/octet-stream");
    assert_eq!(mime_for_name(""), "application/octet-stream");
}

#[test]
fn mime_tabela_inteira_do_desenho() {
    // Cada braço da tabela tem uma prova própria: apagar um braço
    // qualquer tem que mudar o resultado de algum caso aqui.
    let casos = [
        ("pagina.htm", "text/html"),
        ("notas.md", "text/markdown"),
        ("estilo.css", "text/css"),
        ("script.js", "text/javascript"),
        ("dados.xml", "application/xml"),
        ("foto.png", "image/png"),
        ("foto.jpeg", "image/jpeg"),
        ("anim.gif", "image/gif"),
        ("vetor.svg", "image/svg+xml"),
        ("foto.webp", "image/webp"),
        ("icone.ico", "image/x-icon"),
        ("doc.pdf", "application/pdf"),
        ("musica.mp3", "audio/mpeg"),
        ("som.ogg", "audio/ogg"),
        ("som.wav", "audio/wav"),
        ("video.mp4", "video/mp4"),
        ("video.webm", "video/webm"),
        ("pacote.zip", "application/zip"),
    ];
    for (nome, esperado) in casos {
        assert_eq!(mime_for_name(nome), esperado, "nome: {nome}");
    }
}

#[test]
fn listagem_renderiza_ordenada_e_escapada() {
    let entries = vec![
        DirEntry {
            name: "sub".to_string(),
            cid: "CID2".to_string(),
            is_dir: true,
            size: None,
        },
        DirEntry {
            name: "hello.txt".to_string(),
            cid: "CID3".to_string(),
            is_dir: false,
            size: Some(5),
        },
        DirEntry {
            name: "a<b>.txt".to_string(),
            cid: "CID4".to_string(),
            is_dir: false,
            size: None,
        },
        DirEntry {
            name: "a&b\"c'd.txt".to_string(),
            cid: "CID5".to_string(),
            is_dir: false,
            size: None,
        },
    ];
    let html = render_listing("ipfs://CID/", &entries);
    let expected = "<!doctype html>\n\
        <html><head><meta charset=\"utf-8\"><title>Index of ipfs://CID/</title></head>\n\
        <body><h1>Index of ipfs://CID/</h1>\n\
        <ul>\n\
        <li><a href=\"a%26b%22c%27d.txt\" title=\"CID5\">a&amp;b&quot;c&#39;d.txt</a></li>\n\
        <li><a href=\"a%3Cb%3E.txt\" title=\"CID4\">a&lt;b&gt;.txt</a></li>\n\
        <li><a href=\"hello.txt\" title=\"CID3\">hello.txt</a> (5 bytes)</li>\n\
        <li><a href=\"sub/\" title=\"CID2\">sub/</a></li>\n\
        </ul>\n\
        </body></html>\n";
    assert_eq!(String::from_utf8(html).expect("listagem é UTF-8"), expected);
}

#[test]
fn erros_novos_codigos_e_saidas() {
    let invalid = CaracolError::InvalidCid {
        input: "xyz".to_string(),
    };
    assert_eq!(invalid.code(), "ERR_INVALID_CID");
    assert_eq!(exit_code_for(&invalid), 14);
    assert!(invalid.to_string().starts_with("ERR_INVALID_CID: "));

    let not_found = CaracolError::NotFound {
        what: "/ipfs/CID/falta".to_string(),
    };
    assert_eq!(not_found.code(), "ERR_NOT_FOUND");
    assert_eq!(exit_code_for(&not_found), 15);
    assert!(not_found.to_string().contains("/ipfs/CID/falta"));

    let timeout = CaracolError::Timeout {
        what: "busca em /ipfs/CID".to_string(),
    };
    assert_eq!(timeout.code(), "ERR_TIMEOUT");
    assert_eq!(exit_code_for(&timeout), 16);
    assert!(timeout.to_string().starts_with("ERR_TIMEOUT: "));
}

/// O prazo do backend embed é observável: nasce o padrão do desenho
/// e `with_timeout` troca o valor que `timeout()` devolve. (Prova da
/// mutação complementar do #9: sem ela, trocar o construtor pelo
/// padrão ou o leitor por `Duration::default()` passava despercebido,
/// porque a bancada só afirmava o código do erro, nunca o prazo.)
#[test]
fn embed_timeout_padrao_e_configuravel() {
    assert_eq!(EmbedBackend::new().timeout(), DEFAULT_TIMEOUT);

    let custom = Duration::from_millis(1234);
    assert_eq!(EmbedBackend::new().with_timeout(custom).timeout(), custom);

    let outro = Duration::from_secs(7);
    assert_eq!(EmbedBackend::new().with_timeout(outro).timeout(), outro);
}
