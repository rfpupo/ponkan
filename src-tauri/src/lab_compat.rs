//! Testes de compatibilidade com a versão publicada (fixtures isoladas).
//!
//! `#[cfg(test)]` — nunca compilado na build pública. Todos os testes usam
//! diretórios temporários/fixtures sintéticas; nenhum dado real é lido.
//!
//! Limitações de isolamento (documentadas de propósito):
//! - `portable::export`, `portable::preview`, `portable::import` (sem `_at`),
//!   `profiles::{list,find,cloud_for,config_for}`, `trash::{list,...}` e
//!   `share::{load,make,import_uri}` dependem de `profiles::data_root()` (global
//!   do processo / variável de ambiente). Para manter os testes paralelos e sem
//!   tocar `%LOCALAPPDATA%`, eles não são chamados aqui; o contrato de leitura
//!   e escrita é exercitado pelas funções puras equivalentes
//!   (`profiles::import_portable_at`, `portable::inspect`,
//!   `portable::dev_package`-equivalentes construídos à mão, `share::validate`
//!   e `trash::Entry` via serde) e pelo formato exato de arquivo que eles leem.
//! - `share::decode`/`encode` são privados ao módulo `share`; a compatibilidade
//!   do JSON v1 (campos antigos, autoria legada) é validada por
//!   `serde_json` → `share::Share` → `share::validate` e pelo pacote `.pkn`
//!   compartilhado inspecionado por `portable::inspect`.
//! - `trash::list_at`/`read_entry`/`move_to_trash` são privados ao módulo; o
//!   formato `trash-v1/<uuid>/entry.json` é validado pelo mesmo tipo
//!   `trash::Entry` (serde) e por `file_map`/`copy_tree`/`verify_tree`.
//! - `portable::export` não tem variante `_at`: o perfil legado em disco
//!   (`index.json` + `profiles/<uuid>/cloud.txt` + `Config/`) é montado em
//!   TempDir e o pacote equivalente ao export é validado por `inspect`.

use crate::portable;
use crate::profiles::{self, Profile};
use crate::share;
use crate::testutil::TempDir;
use crate::trash;
use base64::{engine::general_purpose::STANDARD, Engine as _};
use flate2::{read::DeflateDecoder, write::DeflateEncoder, Compression};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::fs;
use std::io::{Cursor, Read, Write};
use std::path::Path;

const LEGACY_PROFILE_ID: &str = "aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa";
const LEGACY_ACCOUNT: &str = "11111111-1111-4111-8111-111111111111";
const OTHER_ACCOUNT: &str = "22222222-2222-4222-8222-222222222222";
const LEGACY_UPDATED_AT: &str = "2025-11-10T12:34:56+00:00";

fn sha_hex(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}

fn encode_cloud_text(value: &Value) -> String {
    let mut enc = DeflateEncoder::new(Vec::new(), Compression::default());
    enc.write_all(&serde_json::to_vec(value).unwrap()).unwrap();
    STANDARD.encode(enc.finish().unwrap())
}

fn decode_cloud_text(text: &str) -> Value {
    let raw = STANDARD.decode(text).unwrap();
    let mut plain = Vec::new();
    DeflateDecoder::new(raw.as_slice())
        .read_to_end(&mut plain)
        .unwrap();
    serde_json::from_slice(&plain).unwrap()
}

fn write_zip(files: &BTreeMap<String, Vec<u8>>) -> Vec<u8> {
    let mut w = zip::ZipWriter::new(Cursor::new(Vec::new()));
    let opts = zip::write::SimpleFileOptions::default()
        .compression_method(zip::CompressionMethod::Deflated);
    for (name, bytes) in files {
        w.start_file(name.as_str(), opts).unwrap();
        w.write_all(bytes).unwrap();
    }
    w.finish().unwrap().into_inner()
}

fn read_zip_local(bytes: &[u8]) -> BTreeMap<String, Vec<u8>> {
    let mut z = zip::ZipArchive::new(Cursor::new(bytes)).unwrap();
    let mut out = BTreeMap::new();
    for i in 0..z.len() {
        let mut f = z.by_index(i).unwrap();
        let name = f.name().unwrap().into_owned();
        let mut buf = Vec::new();
        f.read_to_end(&mut buf).unwrap();
        out.insert(name, buf);
    }
    out
}

/// Equivalente ao `with_integrity` atual (sha256 de cada arquivo, exceto o
/// próprio integrity.json), usado para montar fixtures antigas e adulterações
/// com integridade recalculada.
fn inspect_error(bytes: &[u8]) -> String {
    match portable::inspect(bytes) {
        Ok(_) => panic!("esperava que o pacote fosse rejeitado"),
        Err(error) => error,
    }
}

fn add_integrity(files: &mut BTreeMap<String, Vec<u8>>) {
    files.remove("integrity.json");
    let entries: serde_json::Map<String, Value> = files
        .iter()
        .map(|(k, v)| (k.clone(), Value::String(sha_hex(v))))
        .collect();
    let body = json!({ "algorithm": "sha256", "files": Value::Object(entries) });
    files.insert(
        "integrity.json".into(),
        serde_json::to_vec_pretty(&body).unwrap(),
    );
}

/// Cloud de fixture como a versão publicada gravava: apenas enums antigos,
/// sem os campos/enums adicionados depois.
fn legacy_cloud() -> Value {
    json!({
        "floatSettings": [
            { "settingEnum": "EAresFloatSettingName::MouseSensitivity", "value": 0.42 }
        ],
        "boolSettings": [
            { "settingEnum": "EAresBoolSettingName::LeftHanded", "value": true }
        ],
        "actionMappings": [
            { "name": "Ability1", "key": "Q", "bindIndex": 0 }
        ]
    })
}

fn legacy_video_ini() -> Vec<u8> {
    b"[/Script/ShooterGame.ShooterGameUserSettings]\r\nResolutionSizeX=1920\r\nResolutionSizeY=1080\r\nFrameRateLimit=0.000000\r\nPreferredFullscreenMode=1\r\nbUseVSync=False\r\n".to_vec()
}

/// Projeção esperada (`view()` + `video_view()`) para a cloud acima.
fn legacy_settings() -> Value {
    json!({
        "general": {
            "mouse": { "sensitivity": 0.42 },
            "other": { "left_handed": true }
        },
        "controls": {
            "bindings": [{
                "action": "Ability1",
                "key": "Q",
                "bind_index": 0,
                "shift": null,
                "ctrl": null,
                "alt": null,
                "character": null
            }]
        },
        "crosshair": {},
        "video": {
            "display": {
                "width": 1920,
                "height": 1080,
                "fps_limit": "unlimited",
                "display_mode": "windowed_fullscreen",
                "vsync": false
            },
            "graphics": {}
        },
        "audio": {}
    })
}

fn legacy_manifest(id: &str, name: &str, author: &str, description: &str) -> Value {
    json!({
        "format": "ponkan",
        "format_version": 1,
        "id": id,
        "name": name,
        "author": author,
        "description": description,
        "created_at": "2025-11-10T12:00:00+00:00",
        "updated_at": LEGACY_UPDATED_AT,
        "app_version": "0.3.0-beta"
    })
}

/// Pacote `.pkn` v1 no formato da versão publicada: cloud antiga (base64 +
/// deflate), Config por conta, profile/settings/integrity.
fn legacy_package_files() -> BTreeMap<String, Vec<u8>> {
    let mut files = BTreeMap::new();
    files.insert(
        "raw/cloud.txt".into(),
        encode_cloud_text(&legacy_cloud()).into_bytes(),
    );
    files.insert(
        format!("raw/Config/{LEGACY_ACCOUNT}/WindowsClient/GameUserSettings.ini"),
        legacy_video_ini(),
    );
    files.insert(
        "profile.json".into(),
        serde_json::to_vec_pretty(&legacy_manifest(
            LEGACY_PROFILE_ID,
            "Legado v1",
            "Perfil legado",
            "Fixture sintética v0.3.0-beta",
        ))
        .unwrap(),
    );
    files.insert(
        "settings.json".into(),
        serde_json::to_vec_pretty(&legacy_settings()).unwrap(),
    );
    add_integrity(&mut files);
    files
}

/// `profiles::import_portable_at` aceita apenas os arquivos de conteúdo do
/// pacote (`raw/...` e `assets/avatar.*`); metadados (profile/settings/
/// integrity) são reconstruídos pela própria importação. O `portable::import`
/// atual repassa `package.files` completo, então a filtragem explícita aqui
/// corresponde ao contrato esperado de conteúdo importável.
fn importable_files(files: &BTreeMap<String, Vec<u8>>) -> BTreeMap<String, Vec<u8>> {
    files
        .iter()
        .filter(|(k, _)| k.starts_with("raw/") || k.starts_with("assets/avatar."))
        .map(|(k, v)| (k.clone(), v.clone()))
        .collect()
}

#[test]
fn compat_legacy_index_json_deserializes_and_profile_tree_reads() {
    let dir = TempDir::new("compat-index");
    let root = dir.path();
    let legacy_index = json!([
        {
            "id": LEGACY_PROFILE_ID,
            "name": "Nativo Antigo",
            "updated_at": LEGACY_UPDATED_AT
        },
        {
            "id": OTHER_ACCOUNT,
            "name": "Importado Antigo",
            "updated_at": LEGACY_UPDATED_AT,
            "portable": true,
            "author": "Autor Antigo",
            "description": "Descrição legada"
        },
        {
            "id": "bbbbbbbb-bbbb-4bbb-8bbb-bbbbbbbbbbbb",
            "name": "Compartilhado Antigo",
            "updated_at": LEGACY_UPDATED_AT,
            "portable": true,
            "shared": true,
            "author": "pon//kan. dev"
        }
    ]);
    fs::write(
        root.join("index.json"),
        serde_json::to_vec_pretty(&legacy_index).unwrap(),
    )
    .unwrap();

    let parsed: Vec<Profile> =
        serde_json::from_slice(&fs::read(root.join("index.json")).unwrap()).unwrap();
    assert_eq!(parsed.len(), 3);
    for p in &parsed {
        profiles::validate_name(&p.name).unwrap();
        assert!(p.source_subject.is_none(), "legado não tem source_subject");
    }
    let native = &parsed[0];
    assert_eq!(native.id, LEGACY_PROFILE_ID);
    assert_eq!(native.portable, None);
    assert_eq!(native.shared, None);
    assert_eq!(native.author, None);
    assert_eq!(native.description, None);

    let portable = &parsed[1];
    assert_eq!(portable.portable, Some(true));
    assert_eq!(portable.shared, None);
    assert_eq!(portable.author.as_deref(), Some("Autor Antigo"));
    assert_eq!(portable.description.as_deref(), Some("Descrição legada"));

    let shared = &parsed[2];
    assert_eq!(shared.portable, Some(true));
    assert_eq!(shared.shared, Some(true));
    assert_eq!(shared.author.as_deref(), Some("pon//kan. dev"));

    // Estrutura de armazenamento legada: profiles/<uuid>/cloud.txt + Config/.
    let legacy_dir = root.join("profiles").join(LEGACY_PROFILE_ID);
    let account = legacy_dir
        .join("Config")
        .join(format!("{LEGACY_ACCOUNT}-ap"))
        .join("WindowsClient");
    fs::create_dir_all(&account).unwrap();
    let cloud_text = encode_cloud_text(&legacy_cloud());
    fs::write(legacy_dir.join("cloud.txt"), &cloud_text).unwrap();
    fs::write(
        account.join("GameUserSettings.ini"),
        legacy_video_ini(),
    )
    .unwrap();

    let before = profiles::file_map(&legacy_dir).unwrap();
    assert!(before.contains_key(Path::new("cloud.txt")));
    assert!(before.contains_key(&Path::new("Config")
        .join(format!("{LEGACY_ACCOUNT}-ap"))
        .join("WindowsClient/GameUserSettings.ini")));
    assert_eq!(
        fs::read_to_string(legacy_dir.join("cloud.txt")).unwrap(),
        cloud_text
    );
    let clone = TempDir::new("compat-index-copy");
    let clone_dir = clone.path().join("copy");
    profiles::copy_tree(&legacy_dir, &clone_dir).unwrap();
    profiles::verify_tree(&legacy_dir, &clone_dir).unwrap();
    // Leitura não destrutiva: hashes do perfil legado permanecem idênticos.
    assert_eq!(profiles::file_map(&legacy_dir).unwrap(), before);
}

#[test]
fn compat_legacy_pkn_v1_inspect_projects_only_present_fields() {
    let files = legacy_package_files();
    let bytes = write_zip(&files);
    assert_eq!(read_zip_local(&bytes), files);
    let pkg = portable::inspect(&bytes).unwrap();
    assert!(!pkg.edited);
    assert_eq!(pkg.manifest.format, "ponkan");
    assert_eq!(pkg.manifest.format_version, 1);
    assert_eq!(pkg.manifest.app_version, "0.3.0-beta");
    assert_eq!(pkg.manifest.id, LEGACY_PROFILE_ID);
    assert_eq!(pkg.manifest.name, "Legado v1");
    assert_eq!(pkg.manifest.author.as_deref(), Some("Perfil legado"));
    assert_eq!(
        pkg.manifest.description.as_deref(),
        Some("Fixture sintética v0.3.0-beta")
    );
    assert_eq!(pkg.manifest.updated_at, LEGACY_UPDATED_AT);
    assert_eq!(
        pkg.manifest.created_at.as_deref(),
        Some("2025-11-10T12:00:00+00:00")
    );

    let config_path =
        format!("raw/Config/{LEGACY_ACCOUNT}/WindowsClient/GameUserSettings.ini");
    for key in [
        "raw/cloud.txt",
        config_path.as_str(),
        "profile.json",
        "settings.json",
        "integrity.json",
    ] {
        assert!(pkg.files.contains_key(key), "arquivo ausente: {key}");
    }

    // A cloud legada decodifica e a projeção não inventa campos novos.
    let cloud_text = String::from_utf8(pkg.files["raw/cloud.txt"].clone()).unwrap();
    assert_eq!(decode_cloud_text(&cloud_text), legacy_cloud());
    let cloud = portable::decode_share_cloud(&cloud_text).unwrap();
    let selection = portable::share_fields(&cloud).unwrap();
    assert_eq!(selection.fields.len(), 2);
    assert!(selection
        .fields
        .contains_key("general.mouse.sensitivity"));
    assert!(selection.fields.contains_key("general.other.left_handed"));
    assert!(selection.excluded.is_empty());

    // settings.json legado aceito sem edição: view() projeta só o presente
    // (sem seções/valores nulos para enums novos).
    let settings: Value = serde_json::from_slice(&pkg.files["settings.json"]).unwrap();
    assert_eq!(settings["general"]["mouse"]["sensitivity"], json!(0.42));
    assert!(settings["crosshair"].as_object().unwrap().is_empty());
    assert!(settings["general"].get("minimap").is_none());
    assert!(settings["video"]["graphics"].as_object().unwrap().is_empty());
}

#[test]
fn compat_legacy_pkn_rejects_tampered_corrupt_missing_config_and_forbidden_paths() {
    // Arquivo cru adulterado sem atualizar integrity.json.
    let mut tampered = legacy_package_files();
    tampered.insert(
        format!("raw/Config/{LEGACY_ACCOUNT}/WindowsClient/GameUserSettings.ini"),
        b"[/Script/ShooterGame.ShooterGameUserSettings]\r\nResolutionSizeX=1\r\n".to_vec(),
    );
    let err = inspect_error(&write_zip(&tampered));
    assert!(err.contains("modificado ou corrompido"), "{err}");

    // Hash de integrity adulterado.
    let mut bad_hash = legacy_package_files();
    let mut integrity: Value =
        serde_json::from_slice(&bad_hash["integrity.json"]).unwrap();
    integrity["files"]["raw/cloud.txt"] = json!("0".repeat(64));
    bad_hash.insert(
        "integrity.json".into(),
        serde_json::to_vec_pretty(&integrity).unwrap(),
    );
    let err = inspect_error(&write_zip(&bad_hash));
    assert!(err.contains("modificado ou corrompido"), "{err}");

    // Zip truncado/corrompido e bytes aleatórios.
    let bytes = write_zip(&legacy_package_files());
    let mut truncated = bytes.clone();
    truncated.truncate(bytes.len() / 2);
    assert!(portable::inspect(&truncated).is_err());
    assert!(portable::inspect(b"isto nao e um zip").is_err());

    // Pacote íntegro, mas sem raw/Config/ (perfil sem configurações locais).
    let mut missing_config = legacy_package_files();
    missing_config.retain(|k, _| !k.starts_with("raw/Config/"));
    add_integrity(&mut missing_config);
    let err = inspect_error(&write_zip(&missing_config));
    assert_eq!(err, "Configurações locais ausentes");

    // Pacote sem integrity.json.
    let mut missing_integrity = legacy_package_files();
    missing_integrity.remove("integrity.json");
    let err = inspect_error(&write_zip(&missing_integrity));
    assert!(err.contains("integrity.json ausente"), "{err}");

    // Caminho proibido (fora da whitelist).
    let mut forbidden = legacy_package_files();
    forbidden.insert("evil.exe".into(), b"x".to_vec());
    let err = inspect_error(&write_zip(&forbidden));
    assert!(err.contains("não permitido"), "{err}");

    // Travessia de diretório / nome reservado dentro de raw/Config/.
    let mut traversal = legacy_package_files();
    traversal.insert("raw/Config/../escape.ini".into(), b"x".to_vec());
    let err = inspect_error(&write_zip(&traversal));
    assert!(
        err.contains("não permitido") || err.contains("inválido"),
        "{err}"
    );
    let mut reserved = legacy_package_files();
    reserved.insert("raw/Config/CON.ini".into(), b"x".to_vec());
    let err = inspect_error(&write_zip(&reserved));
    assert!(err.contains("não permitido"), "{err}");
}

#[test]
fn compat_legacy_pkn_import_at_preserves_legacy_index_and_files() {
    let dir = TempDir::new("compat-import");
    let root = dir.path();

    // Estado legado já existente no diretório de dados.
    let legacy_dir = root.join("profiles").join(LEGACY_PROFILE_ID);
    let legacy_config = legacy_dir.join("Config").join("WindowsClient");
    fs::create_dir_all(&legacy_config).unwrap();
    let legacy_cloud_text = encode_cloud_text(&legacy_cloud());
    fs::write(legacy_dir.join("cloud.txt"), &legacy_cloud_text).unwrap();
    fs::write(
        legacy_config.join("GameUserSettings.ini"),
        legacy_video_ini(),
    )
    .unwrap();
    let legacy_index = json!([{
        "id": LEGACY_PROFILE_ID,
        "name": "Nativo Antigo",
        "updated_at": LEGACY_UPDATED_AT
    }]);
    fs::write(
        root.join("index.json"),
        serde_json::to_vec_pretty(&legacy_index).unwrap(),
    )
    .unwrap();
    let before_legacy = profiles::file_map(&legacy_dir).unwrap();

    // Pacote antigo é aceito pela importação (equivalente ao pós-inspect de
    // `portable::import`), sem exigir exclusão manual de nada.
    let pkg = portable::inspect(&write_zip(&legacy_package_files())).unwrap();
    let imported = profiles::import_portable_at(
        root,
        "Importado do Pacote Antigo".into(),
        pkg.manifest.clone(),
        importable_files(&pkg.files),
    )
    .unwrap();
    assert_eq!(imported.name, "Importado do Pacote Antigo");
    assert_eq!(imported.portable, Some(true));
    assert_eq!(imported.shared, None);
    assert_eq!(imported.author.as_deref(), Some("Perfil legado"));
    assert_eq!(
        imported.description.as_deref(),
        Some("Fixture sintética v0.3.0-beta")
    );
    assert!(imported.source_subject.is_none());
    assert_eq!(imported.updated_at, LEGACY_UPDATED_AT);

    // Índice preservou o perfil legado e acrescentou o novo.
    let index: Vec<Profile> =
        serde_json::from_slice(&fs::read(root.join("index.json")).unwrap()).unwrap();
    assert_eq!(index.len(), 2);
    let old = index
        .iter()
        .find(|p| p.id == LEGACY_PROFILE_ID)
        .expect("perfil legado preservado");
    assert_eq!(old.name, "Nativo Antigo");
    assert!(old.source_subject.is_none());
    assert!(index.iter().any(|p| p.id == imported.id));

    // Arquivos importados gravados no mesmo layout (raw/ → raiz do perfil).
    let new_dir = root.join("profiles").join(&imported.id);
    assert_eq!(
        fs::read(new_dir.join("cloud.txt")).unwrap(),
        legacy_cloud_text.as_bytes()
    );
    assert_eq!(
        fs::read(
            new_dir
                .join("Config")
                .join(LEGACY_ACCOUNT)
                .join("WindowsClient/GameUserSettings.ini")
        )
        .unwrap(),
        legacy_video_ini()
    );
    let stored_manifest: portable::Manifest =
        serde_json::from_slice(&fs::read(new_dir.join("portable.json")).unwrap()).unwrap();
    assert_eq!(stored_manifest.name, "Legado v1");
    assert_eq!(stored_manifest.author.as_deref(), Some("Perfil legado"));

    // Nenhuma migração destrutiva: perfil legado e arquivos intactos.
    assert_eq!(profiles::file_map(&legacy_dir).unwrap(), before_legacy);
    let clone = TempDir::new("compat-import-old-copy");
    let clone_dir = clone.path().join("copy");
    profiles::copy_tree(&legacy_dir, &clone_dir).unwrap();
    profiles::verify_tree(&legacy_dir, &clone_dir).unwrap();
}

#[test]
fn compat_legacy_share_v1_validation_accepts_old_fields_and_rejects_invalid() {
    let legacy = json!({
        "v": 1,
        "name": "Compartilhado Antigo",
        "author": "pon//kan. dev",
        "description": "Perfil antigo v1",
        "settings": {
            "general.mouse.sensitivity": 0.5,
            "audio.volume.master": 0.75,
            "crosshair.primary.color": "#FF00FFFF"
        },
        "video": {
            "display.vsync": true
        }
    });
    let share: share::Share = serde_json::from_value(legacy.clone()).unwrap();
    assert_eq!(share.v, 1);
    assert_eq!(share.name, "Compartilhado Antigo");
    // Autoria legada continua legível (somente leitura).
    assert_eq!(share.author.as_deref(), Some("pon//kan. dev"));
    assert_eq!(share.description.as_deref(), Some("Perfil antigo v1"));
    assert_eq!(share.settings.len(), 3);
    assert_eq!(share.video.len(), 1);
    share::validate(&share).unwrap();

    // Formato mínimo antigo sem author/description/video (campos opcionais
    // com `#[serde(default)]`).
    let minimal: share::Share = serde_json::from_value(json!({
        "v": 1,
        "name": "Minimo Antigo",
        "settings": { "general.mouse.sensitivity": 0.5 }
    }))
    .unwrap();
    assert!(minimal.author.is_none());
    assert!(minimal.description.is_none());
    assert!(minimal.video.is_empty());
    share::validate(&minimal).unwrap();

    // Rejeições: versão futura, vazio, campo desconhecido, chave/valor inválidos.
    let invalid_cases = [
        json!({"v": 2, "name": "Futuro", "settings": {"general.mouse.sensitivity": 0.5}}),
        json!({"v": 1, "name": "Vazio", "settings": {}}),
        json!({
            "v": 1, "name": "Campo Desconhecido",
            "settings": {"general.mouse.sensitivity": 0.5},
            "novo_campo": true
        }),
        json!({"v": 1, "name": "Chave Invalida", "settings": {"general.mouse.inexistente": 0.5}}),
        json!({
            "v": 1, "name": "Video Invalido",
            "settings": {"general.mouse.sensitivity": 0.5},
            "video": {"display.fps_limit": 1.0}
        }),
        json!({
            "v": 1, "name": "Autor Longo", "author": "a".repeat(81),
            "settings": {"general.mouse.sensitivity": 0.5}
        }),
    ];
    for bad in invalid_cases {
        match serde_json::from_value::<share::Share>(bad.clone()) {
            Ok(parsed) => assert!(
                share::validate(&parsed).is_err(),
                "deveria rejeitar: {bad}"
            ),
            Err(_) => {} // deny_unknown_fields / tipo inválido
        }
    }
}

#[test]
fn compat_legacy_shared_pkn_author_readable_and_import_preserves_shared() {
    let shared_json = json!({
        "v": 1,
        "name": "Compartilhado Antigo",
        "author": "pon//kan. dev",
        "description": "Código antigo v1",
        "settings": { "general.mouse.sensitivity": 0.5 },
        "video": { "display.vsync": true }
    });
    let parsed: share::Share = serde_json::from_value(shared_json.clone()).unwrap();
    share::validate(&parsed).unwrap();
    let cloud = portable::encode_share_cloud(&portable::share_cloud(&parsed.settings).unwrap())
        .unwrap();
    let expected_settings = json!({
        "general": { "mouse": { "sensitivity": 0.5 } },
        "controls": { "bindings": [] },
        "crosshair": {},
        "video": { "display": { "vsync": true }, "graphics": {} },
        "audio": {}
    });

    let mut files = BTreeMap::new();
    files.insert(
        "raw/share.json".into(),
        serde_json::to_vec_pretty(&shared_json).unwrap(),
    );
    files.insert("raw/cloud.txt".into(), cloud.into_bytes());
    files.insert(
        "profile.json".into(),
        serde_json::to_vec_pretty(&legacy_manifest(
            LEGACY_PROFILE_ID,
            "Compartilhado Antigo",
            "pon//kan. dev",
            "Código antigo v1",
        ))
        .unwrap(),
    );
    files.insert(
        "settings.json".into(),
        serde_json::to_vec_pretty(&expected_settings).unwrap(),
    );
    add_integrity(&mut files);

    let pkg = portable::inspect(&write_zip(&files)).unwrap();
    assert!(!pkg.edited);
    assert_eq!(pkg.manifest.author.as_deref(), Some("pon//kan. dev"));
    assert!(pkg.files.contains_key("raw/share.json"));
    assert!(!pkg.files.keys().any(|k| k.starts_with("raw/Config/")));

    let dir = TempDir::new("compat-shared");
    let imported = profiles::import_portable_at(
        dir.path(),
        "Compartilhado Antigo".into(),
        pkg.manifest.clone(),
        importable_files(&pkg.files),
    )
    .unwrap();
    assert_eq!(imported.shared, Some(true));
    assert_eq!(imported.portable, Some(true));
    assert_eq!(imported.author.as_deref(), Some("pon//kan. dev"));
    assert_eq!(imported.description.as_deref(), Some("Código antigo v1"));
    assert!(imported.source_subject.is_none());

    let stored = dir.path().join("profiles").join(&imported.id);
    assert_eq!(
        fs::read(stored.join("share.json")).unwrap(),
        files["raw/share.json"]
    );
    assert_eq!(
        fs::read(stored.join("cloud.txt")).unwrap(),
        files["raw/cloud.txt"]
    );
    // share.json gravado continua sendo um Share v1 válido com autoria legada.
    let reread: share::Share =
        serde_json::from_slice(&fs::read(stored.join("share.json")).unwrap()).unwrap();
    share::validate(&reread).unwrap();
    assert_eq!(reread.author.as_deref(), Some("pon//kan. dev"));
}

#[test]
fn compat_legacy_storage_layout_trash_and_backups_readable_without_mutation() {
    let dir = TempDir::new("compat-storage");
    let root = dir.path();

    // Perfil ativo legado (sem source_subject).
    let profile_id = LEGACY_PROFILE_ID;
    let profile_dir = root.join("profiles").join(profile_id);
    let account_dir = profile_dir
        .join("Config")
        .join(format!("{LEGACY_ACCOUNT}-ap"))
        .join("WindowsClient");
    fs::create_dir_all(&account_dir).unwrap();
    fs::write(profile_dir.join("cloud.txt"), encode_cloud_text(&legacy_cloud())).unwrap();
    fs::write(account_dir.join("GameUserSettings.ini"), legacy_video_ini()).unwrap();
    let index_json = json!([
        {
            "id": profile_id,
            "name": "Perfil Legado Ativo",
            "updated_at": LEGACY_UPDATED_AT,
            "author": "Autor Legado",
            "description": "Descrição preservada"
        },
        {
            "id": OTHER_ACCOUNT,
            "name": "Portátil Legado",
            "updated_at": LEGACY_UPDATED_AT,
            "portable": true
        }
    ]);
    fs::write(
        root.join("index.json"),
        serde_json::to_vec_pretty(&index_json).unwrap(),
    )
    .unwrap();

    // Lixeira no formato trash-v1/<uuid>/{entry.json,profile,history}.
    let trash_id = "cccccccc-cccc-4ccc-8ccc-cccccccccccc";
    let trash_dir = root.join("trash-v1").join(trash_id);
    let trash_profile = trash_dir.join("profile");
    fs::create_dir_all(trash_profile.join("Config").join("WindowsClient")).unwrap();
    fs::write(trash_profile.join("cloud.txt"), encode_cloud_text(&legacy_cloud())).unwrap();
    fs::write(
        trash_profile.join("Config/WindowsClient/GameUserSettings.ini"),
        legacy_video_ini(),
    )
    .unwrap();
    let history_dir = trash_dir
        .join("history")
        .join("dddddddd-dddd-4ddd-8ddd-dddddddddddd");
    fs::create_dir_all(&history_dir).unwrap();
    fs::write(history_dir.join("cloud.txt"), encode_cloud_text(&legacy_cloud())).unwrap();
    let entry_json = json!({
        "profile": {
            "id": trash_id,
            "name": "Na Lixeira",
            "updated_at": LEGACY_UPDATED_AT,
            "author": "Autor Legado"
        },
        "deleted_at": "2025-12-01T10:00:00Z",
        "avatar": null,
        "favorite": false
    });
    fs::write(
        trash_dir.join("entry.json"),
        serde_json::to_vec_pretty(&entry_json).unwrap(),
    )
    .unwrap();

    // Backups/{uuid}/{cloud.txt,meta.json,Config/} no formato atual.
    let backup_dir = root
        .join("backups")
        .join("eeeeeeee-eeee-4eee-8eee-eeeeeeeeeeee");
    let backup_config = backup_dir.join("Config/WindowsClient");
    fs::create_dir_all(&backup_config).unwrap();
    let backup_cloud = encode_cloud_text(&legacy_cloud());
    fs::write(backup_dir.join("cloud.txt"), &backup_cloud).unwrap();
    fs::write(
        backup_dir.join("meta.json"),
        serde_json::to_vec_pretty(&json!({
            "subject": LEGACY_ACCOUNT,
            "created_at": LEGACY_UPDATED_AT
        }))
        .unwrap(),
    )
    .unwrap();
    fs::write(backup_config.join("GameUserSettings.ini"), legacy_video_ini()).unwrap();

    let snapshot = |p: &Path| -> Vec<(String, Vec<u8>)> {
        let mut out = Vec::new();
        let map = profiles::file_map(p).unwrap();
        for (rel, (_, hash)) in map {
            if hash == "directory" {
                continue;
            }
            out.push((
                rel.to_string_lossy().replace('\\', "/"),
                fs::read(p.join(&rel)).unwrap(),
            ));
        }
        out.sort();
        out
    };
    let profile_snapshot = snapshot(&profile_dir);
    let trash_snapshot = snapshot(&trash_profile);
    let backup_snapshot = snapshot(&backup_dir);

    // Leitura de tudo pelo formato atual (serde/types puros).
    let index: Vec<Profile> =
        serde_json::from_slice(&fs::read(root.join("index.json")).unwrap()).unwrap();
    assert_eq!(index.len(), 2);
    assert_eq!(index[0].id, profile_id);
    assert!(index[0].source_subject.is_none());
    assert_eq!(index[0].author.as_deref(), Some("Autor Legado"));
    assert_eq!(index[1].portable, Some(true));

    let entry: trash::Entry =
        serde_json::from_slice(&fs::read(trash_dir.join("entry.json")).unwrap()).unwrap();
    assert_eq!(entry.profile.id, trash_id);
    assert_eq!(entry.profile.name, "Na Lixeira");
    assert!(entry.profile.source_subject.is_none());
    profiles::validate_name(&entry.profile.name).unwrap();
    assert_eq!(entry.favorite, false);
    assert_eq!(entry.avatar, None);
    assert_eq!(
        entry.deleted_at.unix_timestamp(),
        1_764_583_200 // 2025-12-01T10:00:00Z
    );

    let meta: Value =
        serde_json::from_slice(&fs::read(backup_dir.join("meta.json")).unwrap()).unwrap();
    assert_eq!(meta["subject"], json!(LEGACY_ACCOUNT));
    assert_eq!(meta["created_at"], json!(LEGACY_UPDATED_AT));
    assert_eq!(fs::read_to_string(backup_dir.join("cloud.txt")).unwrap(), backup_cloud);
    let cloud: Value = decode_cloud_text(&backup_cloud);
    assert_eq!(cloud, legacy_cloud());

    // Cópias verificadas das árvores (lixeira/backup/ativo) sem alteração.
    let trash_copy = TempDir::new("compat-storage-trash-copy");
    let trash_copy_dir = trash_copy.path().join("copy");
    profiles::copy_tree(&trash_profile, &trash_copy_dir).unwrap();
    profiles::verify_tree(&trash_profile, &trash_copy_dir).unwrap();
    let backup_copy = TempDir::new("compat-storage-backup-copy");
    let backup_copy_dir = backup_copy.path().join("copy");
    profiles::copy_tree(&backup_dir, &backup_copy_dir).unwrap();
    profiles::verify_tree(&backup_dir, &backup_copy_dir).unwrap();

    // Reescrever o índice com o writer atômico atual mantém o formato legível.
    trash::atomic_json(&root.join("index.json"), &index).unwrap();
    let reread: Vec<Profile> =
        serde_json::from_slice(&fs::read(root.join("index.json")).unwrap()).unwrap();
    assert_eq!(reread, index);
    let leftovers: Vec<_> = fs::read_dir(root)
        .unwrap()
        .filter_map(|e| e.ok())
        .filter(|e| e.file_name().to_string_lossy().starts_with(".ponkan-"))
        .collect();
    assert!(leftovers.is_empty(), "nenhum arquivo temporário abandonado");

    // Nenhuma migração destrutiva: conteúdo preservado byte a byte.
    assert_eq!(snapshot(&profile_dir), profile_snapshot);
    assert_eq!(snapshot(&trash_profile), trash_snapshot);
    assert_eq!(snapshot(&backup_dir), backup_snapshot);
}

#[test]
fn compat_legacy_native_without_source_subject_and_portable_profiles() {
    // A) Nativo legado sem source_subject, com um único diretório de conta:
    // restauração integral escopada à conta quando ela casa com a sessão.
    let subject = "33333333-3333-4333-8333-333333333333";
    let other = OTHER_ACCOUNT;
    let source = TempDir::new("compat-native-src");
    let target = TempDir::new("compat-native-dst");
    let make_account = |root: &Path, id: &str, sensitivity: &str, extra: &str| {
        let dir = root.join(format!("{id}-ap/WindowsClient"));
        fs::create_dir_all(&dir).unwrap();
        fs::write(
            dir.join("GameUserSettings.ini"),
            format!(
                "[/Script/ShooterGame.ShooterGameUserSettings]\r\nMouseSensitivity={sensitivity}\r\n{extra}"
            ),
        )
        .unwrap();
    };
    make_account(source.path(), subject, "0.8", "");
    make_account(
        target.path(),
        subject,
        "0.2",
        "PreferredMonitorID=MON-LEGADO\r\n",
    );
    make_account(target.path(), other, "0.4", "");

    assert!(crate::portable_local::native_full_restore(
        source.path(),
        subject,
        None
    ));
    // Perfil legado cuja única conta é outra != sessão → não é restauração integral.
    assert!(!crate::portable_local::native_full_restore(
        source.path(),
        other,
        None
    ));

    let plan =
        crate::portable_local::Plan::prepare_native(source.path(), target.path(), subject, None)
            .unwrap();
    assert!(plan.full_restore());
    plan.commit().unwrap();
    let restored = fs::read_to_string(
        target
            .path()
            .join(format!("{subject}-ap/WindowsClient/GameUserSettings.ini")),
    )
    .unwrap();
    assert!(restored.contains("MouseSensitivity=0.8"));
    // Campo protegido da máquina destino permanece.
    assert!(restored.contains("PreferredMonitorID=MON-LEGADO"));
    // Outra conta preservada intacta.
    let untouched = fs::read_to_string(
        target
            .path()
            .join(format!("{other}-ap/WindowsClient/GameUserSettings.ini")),
    )
    .unwrap();
    assert!(untouched.contains("MouseSensitivity=0.4"));
    plan.finish();

    // B) Perfil portátil (portable=true) legado importado: projeções puras
    // continuam lendo o layout gravado (cloud.txt + Config/<conta>/...).
    let data = TempDir::new("compat-portable-data");
    let pkg = portable::inspect(&write_zip(&legacy_package_files())).unwrap();
    let imported = profiles::import_portable_at(
        data.path(),
        "Portatil Legado".into(),
        pkg.manifest.clone(),
        importable_files(&pkg.files),
    )
    .unwrap();
    assert_eq!(imported.portable, Some(true));
    assert_eq!(imported.shared, None);
    assert!(imported.source_subject.is_none());
    let config = data
        .path()
        .join("profiles")
        .join(&imported.id)
        .join("Config");
    assert!(config.is_dir());
    let (has_video, resolution) = portable::installed_video_preview(&config);
    assert!(has_video);
    assert_eq!(resolution, Some(json!({ "width": 1920, "height": 1080 })));
    let video = portable::share_video_fields(&config, None).unwrap();
    assert!(video.fields.contains_key("display.fps_limit"));
    assert!(video.fields.contains_key("display.vsync"));
    assert!(!video.fields.contains_key("display.width"));
    assert!(!video.fields.contains_key("display.display_mode"));
    // portable.json identifica o perfil importado (substituto puro de is_imported).
    let manifest_path = data
        .path()
        .join("profiles")
        .join(&imported.id)
        .join("portable.json");
    let stored: portable::Manifest =
        serde_json::from_slice(&fs::read(manifest_path).unwrap()).unwrap();
    assert_eq!(stored.id, LEGACY_PROFILE_ID);
    assert_eq!(stored.format_version, 1);
    // Cloud do perfil importado continua decodificável e mesclável.
    let stored_cloud =
        fs::read_to_string(data.path().join("profiles").join(&imported.id).join("cloud.txt"))
            .unwrap();
    assert_eq!(
        portable::decode_share_cloud(&stored_cloud).unwrap(),
        legacy_cloud()
    );
}