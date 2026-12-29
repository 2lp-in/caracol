//! O binário `caracol` de ponta a ponta: o adaptador Gemini
//! chegou no ticket #5 (a prova dele contra a bancada está em
//! `tests/gemini_adapter.rs`) e o IPFS no ticket #9, com o
//! backend `embed` (a prova dele contra a bancada está em
//! `tests/ipfs_embed.rs`). Aqui a prova é das saídas
//! antecipadas, dos erros nomeados em stderr e dos códigos de
//! saída por classe.

use std::process::Command;

fn roda_binario(valores: &[&str]) -> (i32, String, String) {
    let output = Command::new(env!("CARGO_BIN_EXE_caracol"))
        .args(valores)
        .output()
        .expect("o binário caracol deve rodar");
    (
        output.status.code().expect("processo deve ter código"),
        String::from_utf8(output.stdout).expect("stdout deve ser texto"),
        String::from_utf8(output.stderr).expect("stderr deve ser texto"),
    )
}

#[test]
fn ajuda_sai_zero_e_lista_as_flags() {
    let (code, stdout, _) = roda_binario(&["--help"]);
    assert_eq!(code, 0);
    assert!(stdout.contains("caracol <url>"), "stdout: {stdout}");
    for flag in [
        "-o",
        "-i",
        "-H",
        "-X",
        "-d",
        "-A",
        "--max-redirects",
        "-v",
        "--version",
    ] {
        assert!(stdout.contains(flag), "ajuda sem {flag}: {stdout}");
    }
}

#[test]
fn versao_sai_zero_e_comeca_com_caracol() {
    let (code, stdout, _) = roda_binario(&["--version"]);
    assert_eq!(code, 0);
    assert!(stdout.starts_with("caracol "), "stdout: {stdout}");
}

#[test]
fn sem_argumentos_e_erro_de_uso() {
    let (code, _, stderr) = roda_binario(&[]);
    assert_eq!(code, 2);
    assert!(stderr.contains("ERR_USAGE"), "stderr: {stderr}");
}

#[test]
fn ipfs_com_cid_invalido_no_binario() {
    // Desde o #9 o binário tem adaptador IPFS: a raiz que não é
    // CID é recusada na validação pura, antes de qualquer nó —
    // a prova é hermética por desenho.
    let (code, stdout, stderr) = roda_binario(&["ipfs://bafyexemplo/"]);
    assert_eq!(code, 14);
    assert_eq!(stdout, "");
    assert!(stderr.contains("ERR_INVALID_CID"), "stderr: {stderr}");
}

#[test]
fn esquema_desconhecido_no_binario() {
    let (code, _, stderr) = roda_binario(&["gopher://a.exemplo/"]);
    assert_eq!(code, 4);
    assert!(stderr.contains("ERR_UNKNOWN_SCHEME"), "stderr: {stderr}");
}

#[test]
fn hyper_no_binario_e_fora_da_v1() {
    let (code, _, stderr) = roda_binario(&["hyper://a.exemplo/"]);
    assert_eq!(code, 5);
    assert!(stderr.contains("ERR_NOT_IN_V1"), "stderr: {stderr}");
}

#[test]
fn metodo_em_esquema_da_v1_e_recusado_no_binario() {
    let (code, _, stderr) = roda_binario(&["-X", "POST", "gemini://a.exemplo/"]);
    assert_eq!(code, 8);
    assert!(
        stderr.contains("ERR_UNSUPPORTED_METHOD"),
        "stderr: {stderr}"
    );
}

#[test]
fn output_cria_o_arquivo_mesmo_em_erro_de_despacho() {
    let caminho = std::env::temp_dir().join(format!("caracol-cli-output-{}", std::process::id()));
    let caminho_str = caminho.to_string_lossy().into_owned();
    let (code, _, _) = roda_binario(&["-o", caminho_str.as_str(), "ipfs://bafyexemplo/"]);
    assert_eq!(code, 14);
    let conteudo = std::fs::read(&caminho).expect("arquivo de -o deve existir");
    assert!(conteudo.is_empty());
    std::fs::remove_file(&caminho).ok();
}

#[test]
fn output_em_caminho_impossivel_e_err_io() {
    let (code, _, stderr) = roda_binario(&[
        "-o",
        "/caminho/que/nao/existe/saida.bin",
        "gemini://a.exemplo/",
    ]);
    assert_eq!(code, 10);
    assert!(stderr.contains("ERR_IO"), "stderr: {stderr}");
}
