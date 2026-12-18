//! Versioned, self-contained profile links. No network or Riot calls in import/export.
pub(crate) mod short;
use crate::{
    portable,
    profiles::{self, Profile},
};
use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine as _};
use flate2::{read::DeflateDecoder, write::DeflateEncoder, Compression};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, VecDeque},
    fs,
    io::{Read, Write},
    path::Path,
    sync::Mutex,
};
use uuid::Uuid;
type R<T> = Result<T, String>;
const MAX_CODE: usize = 8192;
const MAX_JSON: usize = 32 * 1024;
const INVALID: &str = "Link de perfil inválido ou incompatível.";
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Share {
    pub v: u8,
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub author: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    pub settings: BTreeMap<String, Value>,
    #[serde(default)]
    pub video: BTreeMap<String, Value>,
}
pub(crate) fn scheme() -> &'static str {
    if cfg!(debug_assertions) {
        "ponkan-dev"
    } else {
        "ponkan"
    }
}
pub(crate) fn validate(p: &Share) -> R<()> {
    if p.v != 1
        || profiles::validate_name(&p.name).is_err()
        || p.author
            .as_ref()
            .is_some_and(|x| x.chars().count() > 80 || x.chars().any(char::is_control))
        || p.description.as_ref().is_some_and(|x| {
            x.chars().count() > 512 || x.chars().any(|c| c.is_control() && c != '\n')
        })
        || p.settings.len() + p.video.len() == 0
        || p.settings.len() > 64
        || p.video.len() > 32
    {
        return Err(INVALID.into());
    }
    portable::share_cloud(&p.settings)?;
    portable::validate_share_video(&p.video)?;
    Ok(())
}
fn digest(b: &[u8]) -> String {
    format!("{:x}", Sha256::digest(b))
}
fn encode(p: &Share) -> R<String> {
    validate(p)?;
    let raw = serde_json::to_vec(p).map_err(|_| INVALID)?;
    if raw.len() > MAX_JSON {
        return Err(INVALID.into());
    }
    let mut z = DeflateEncoder::new(Vec::new(), Compression::best());
    z.write_all(&raw).map_err(|_| INVALID)?;
    let packed = z.finish().map_err(|_| INVALID)?;
    let c = format!(
        "PKN1.{}.{}",
        URL_SAFE_NO_PAD.encode(&packed),
        digest(&packed)
    );
    if c.len() > MAX_CODE {
        return Err("Perfil grande demais para compartilhar por link.".into());
    }
    Ok(c)
}
fn decode(code: &str) -> R<Share> {
    if code.len() > MAX_CODE {
        return Err(INVALID.into());
    }
    let mut parts = code.split('.');
    if parts.next() != Some("PKN1") {
        return Err(INVALID.into());
    }
    let b = parts.next().ok_or(INVALID)?;
    let h = parts.next().ok_or(INVALID)?;
    if parts.next().is_some()
        || b.is_empty()
        || h.len() != 64
        || !b
            .bytes()
            .all(|x| x.is_ascii_alphanumeric() || x == b'-' || x == b'_')
        || !h.bytes().all(|x| x.is_ascii_hexdigit())
    {
        return Err(INVALID.into());
    }
    let packed = URL_SAFE_NO_PAD.decode(b).map_err(|_| INVALID)?;
    if digest(&packed) != h {
        return Err(INVALID.into());
    }
    let mut raw = Vec::new();
    DeflateDecoder::new(packed.as_slice())
        .take(MAX_JSON as u64 + 1)
        .read_to_end(&mut raw)
        .map_err(|_| INVALID)?;
    if raw.len() > MAX_JSON {
        return Err(INVALID.into());
    }
    let p: Share = serde_json::from_slice(&raw).map_err(|_| INVALID)?;
    validate(&p)?;
    Ok(p)
}
fn decode_uri(uri: &str) -> R<Share> {
    let prefix = format!("{}://import/", scheme());
    decode(uri.strip_prefix(&prefix).ok_or(INVALID)?)
}
pub(crate) fn load(id: &str) -> R<Share> {
    profiles::find(id)?;
    Uuid::parse_str(id).map_err(|_| INVALID)?;
    let path = profiles::data_root()?
        .join("profiles")
        .join(id)
        .join("share.json");
    let raw = fs::read(path).map_err(|_| INVALID)?;
    if raw.len() > MAX_JSON {
        return Err(INVALID.into());
    }
    let p = serde_json::from_slice(&raw).map_err(|_| INVALID)?;
    validate(&p)?;
    Ok(p)
}
/// Novo compartilhamento não propaga autoria legada: o app não tem sistema de
/// contas e o campo permanece opcional apenas para leitura de códigos antigos.
fn fresh_share(
    p: &Profile,
    settings: BTreeMap<String, Value>,
    video: BTreeMap<String, Value>,
) -> Share {
    Share {
        v: 1,
        name: p.name.clone(),
        author: None,
        description: p.description.clone(),
        settings,
        video,
    }
}
pub(crate) fn make(id: &str) -> R<String> {
    let p = profiles::find(id)?;
    let mut share = if p.shared == Some(true) {
        load(id)?
    } else {
        let cloud = portable::decode_share_cloud(&profiles::cloud_for(id)?)?;
        let settings = portable::share_fields(&cloud)?.fields;
        let video = portable::share_video_fields(
            &profiles::config_for(id)?,
            p.source_subject.as_deref(),
        )?
        .fields;
        fresh_share(&p, settings, video)
    };
    share.name = p.name;
    share.author = None;
    share.description = p.description;
    encode(&share)
}
fn import_at(root: &Path, p: &Share) -> R<Profile> {
    validate(p)?;
    let idx = root.join("index.json");
    let existing: Vec<Profile> = if idx.exists() {
        serde_json::from_slice(&fs::read(idx).map_err(|e| e.to_string())?)
            .map_err(|_| "Lista de perfis danificada")?
    } else {
        vec![]
    };
    for item in &existing {
        if item.shared != Some(true) || Uuid::parse_str(&item.id).is_err() {
            continue;
        }
        if let Ok(bytes) = fs::read(root.join("profiles").join(&item.id).join("share.json")) {
            if bytes.len() <= MAX_JSON
                && serde_json::from_slice::<Share>(&bytes).ok().as_ref() == Some(p)
            {
                return Ok(item.clone());
            }
        }
    }
    let name = if !existing
        .iter()
        .any(|x| x.name.eq_ignore_ascii_case(&p.name))
    {
        p.name.clone()
    } else {
        (2..10000)
            .find_map(|i| {
                let suffix = format!(" ({i})");
                let prefix: String = p.name.chars().take(48 - suffix.len()).collect();
                let n = format!("{prefix}{suffix}");
                (!existing.iter().any(|x| x.name.eq_ignore_ascii_case(&n))).then_some(n)
            })
            .ok_or("Não foi possível escolher um nome para o perfil.")?
    };
    let manifest = portable::Manifest {
        format: "ponkan".into(),
        format_version: 1,
        id: Uuid::new_v4().to_string(),
        name: name.clone(),
        author: p.author.clone(),
        description: p.description.clone(),
        avatar: None,
        created_at: None,
        updated_at: profiles::timestamp_now()?,
        app_version: env!("CARGO_PKG_VERSION").into(),
    };
    let cloud = portable::encode_share_cloud(&portable::share_cloud(&p.settings)?)?;
    let files = BTreeMap::from([
        (
            "raw/share.json".into(),
            serde_json::to_vec(p).map_err(|_| INVALID)?,
        ),
        ("raw/cloud.txt".into(), cloud.into_bytes()),
    ]);
    profiles::import_portable_at(root, name, manifest, files)
}
pub(crate) fn import_uri(uri: &str) -> R<Profile> {
    import_at(&profiles::data_root()?, &decode_uri(uri)?)
}
#[derive(Default)]
pub(crate) struct Queue(Mutex<VecDeque<String>>);
impl Queue {
    pub(crate) fn push_args(&self, args: impl IntoIterator<Item = String>) -> bool {
        #[cfg(debug_assertions)]
        {
            use std::io::Write;
            if let Ok(mut f) = std::fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open(std::env::temp_dir().join("ponkan-dev-deeplink.log"))
            {
                let _ = writeln!(f, "QUEUE pid={}", std::process::id());
            }
        }
        let prefix = format!("{}://import/", scheme());
        let Ok(mut q) = self.0.lock() else {
            return false;
        };
        let mut received = false;
        for s in args {
            if s.starts_with(&prefix)
                && s.len() <= MAX_CODE + prefix.len()
                && q.len() < 8
                && !q.contains(&s)
            {
                q.push_back(s);
                received = true
            }
        }
        received
    }
    pub(crate) fn has_pending(&self) -> R<bool> {
        Ok(!self.0.lock().map_err(|_| INVALID)?.is_empty())
    }
    pub(crate) fn pop(&self) -> R<Option<String>> {
        Ok(self.0.lock().map_err(|_| INVALID)?.pop_front())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn legacy_share() -> Share {
        let mut settings = BTreeMap::new();
        settings.insert("general.mouse.sensitivity".into(), serde_json::json!(0.5));
        Share {
            v: 1,
            name: "Legado".into(),
            author: Some("pon//kan. dev".into()),
            description: Some("Perfil antigo".into()),
            settings,
            video: BTreeMap::new(),
        }
    }

    #[test]
    fn legacy_author_remains_readable() {
        let code = encode(&legacy_share()).unwrap();
        let decoded = decode(&code).unwrap();
        assert_eq!(decoded.author.as_deref(), Some("pon//kan. dev"));
        assert_eq!(decoded.name, "Legado");
    }

    #[test]
    fn fresh_share_does_not_propagate_legacy_author() {
        let profile = Profile {
            shared: None,
            id: Uuid::new_v4().to_string(),
            name: "Novo".into(),
            updated_at: "2026-12-18T12:00:00-03:00".into(),
            portable: None,
            author: Some("pon//kan. dev".into()),
            description: Some("Descrição".into()),
            source_subject: None,
        };
        let mut settings = BTreeMap::new();
        settings.insert("general.mouse.sensitivity".into(), serde_json::json!(0.5));
        let share = fresh_share(&profile, settings, BTreeMap::new());
        assert!(share.author.is_none());
        assert_eq!(share.description.as_deref(), Some("Descrição"));
        let raw = serde_json::to_vec(&share).unwrap();
        assert!(!String::from_utf8_lossy(&raw).contains("pon//kan. dev"));
        let decoded = decode(&encode(&share).unwrap()).unwrap();
        assert!(decoded.author.is_none());
    }

    fn test_profile(name: &str) -> Profile {
        Profile {
            shared: None,
            id: Uuid::new_v4().to_string(),
            name: name.into(),
            updated_at: "2026-12-18T12:00:00-03:00".into(),
            portable: None,
            author: Some("pon//kan. dev".into()),
            description: Some("Perfil de teste".into()),
            source_subject: None,
        }
    }

    fn all_portable_settings() -> BTreeMap<String, Value> {
        let mut groups: BTreeMap<&str, Vec<Value>> = BTreeMap::new();
        for (group, game, key, min, max) in portable::test_field_specs() {
            let value = if group == "boolSettings" {
                serde_json::json!(true)
            } else if group == "intSettings" {
                serde_json::json!(min as i64)
            } else if group == "stringSettings" {
                if key == "color" {
                    portable::hex_to_color(&serde_json::json!("#FF8040FF")).unwrap()
                } else {
                    serde_json::json!("Mira Sandbox")
                }
            } else if min == 0.0 && max == 1.0 {
                serde_json::json!(0.5)
            } else {
                serde_json::json!((min + max) / 2.0)
            };
            groups.entry(group).or_default().push(serde_json::json!({
                "settingEnum": game, "value": value
            }));
        }
        let mut cloud = serde_json::json!({
            "floatSettings": [], "boolSettings": [], "intSettings": [], "stringSettings": [],
            "actionMappings": []
        });
        for (group, items) in groups {
            cloud[group] = Value::Array(items);
        }
        let selection = portable::share_fields(&cloud).unwrap();
        assert!(selection.excluded.is_empty(), "{:?}", selection.excluded);
        assert_eq!(selection.fields.len(), portable::test_field_specs().len());
        selection.fields
    }

    fn safe_video_map() -> BTreeMap<String, Value> {
        let mut video = BTreeMap::new();
        for (raw, group, key) in portable::test_video_keys() {
            let value = match raw {
                "FrameRateLimit" => serde_json::json!(144.0),
                "bUseVSync" => serde_json::json!(true),
                r if r.starts_with("sg.") => serde_json::json!(4),
                _ => continue,
            };
            video.insert(format!("{group}.{key}"), value);
        }
        portable::validate_share_video(&video).unwrap();
        video
    }

    #[test]
    fn share_roundtrip_preserves_every_portable_field_and_imports() {
        let settings = all_portable_settings();
        let video = safe_video_map();
        assert_eq!(settings.len(), 51);
        assert_eq!(video.len(), 12);
        let share = Share {
            v: 1,
            name: "Roundtrip".into(),
            author: None,
            description: Some("Perfil de teste".into()),
            settings: settings.clone(),
            video: video.clone(),
        };
        let code = encode(&share).unwrap();
        assert!(code.len() <= MAX_CODE);
        let decoded = decode(&code).unwrap();
        assert_eq!(decoded.settings, settings);
        assert_eq!(decoded.video, video);
        // Nenhum campo dependente da máquina entra no código gerado.
        for excluded in [
            "display.width",
            "display.height",
            "display.display_mode",
            "display.fullscreen_mode",
        ] {
            assert!(!decoded.video.contains_key(excluded), "{excluded}");
        }
        // Importação cria perfil compartilhado com o share validado.
        let tmp = crate::testutil::TempDir::new("share-roundtrip");
        let profile = import_at(tmp.path(), &decoded).unwrap();
        assert_eq!(profile.shared, Some(true));
        assert_eq!(profile.portable, Some(true));
        let stored: Share = serde_json::from_slice(
            &fs::read(
                tmp.path()
                    .join("profiles")
                    .join(&profile.id)
                    .join("share.json"),
            )
            .unwrap(),
        )
        .unwrap();
        assert_eq!(stored, decoded);
        // Aplicação cloud: merge aplica todos os campos portáveis e preserva bindings do destino.
        let shared_cloud = portable::share_cloud(&decoded.settings).unwrap();
        let dest = portable::encode_share_cloud(&serde_json::json!({
            "floatSettings": [{"settingEnum": "EAresFloatSettingName::MouseSensitivity", "value": 0.1}],
            "boolSettings": [], "intSettings": [], "stringSettings": [],
            "actionMappings": [{"name": "Ability1", "key": "C", "bindIndex": 0}]
        }))
        .unwrap();
        let merged = portable::merge_cloud(
            &portable::encode_share_cloud(&shared_cloud).unwrap(),
            &dest,
        )
        .unwrap();
        let merged_cloud = portable::decode_share_cloud(&merged).unwrap();
        let merged_fields = portable::share_fields(&merged_cloud).unwrap().fields;
        assert_eq!(merged_fields, settings);
        assert_eq!(merged_cloud["actionMappings"][0]["key"], serde_json::json!("C"));
        // Aplicação local: vídeo seguro muda; resolução/modo do destino ficam intactos.
        let root = crate::testutil::TempDir::new("share-apply");
        let account = format!("{}-ap", Uuid::new_v4());
        let acc = root.path().join(&account);
        fs::create_dir_all(acc.join("Windows")).unwrap();
        fs::create_dir_all(acc.join("WindowsClient")).unwrap();
        fs::write(acc.join("Windows/RiotUserSettings.ini"), "[Settings]\n").unwrap();
        let mut ini = String::from("[/Script/ShooterGame.ShooterGameUserSettings]\n");
        for (raw, _group, _key) in portable::test_video_keys() {
            let value = match raw {
                "ResolutionSizeX" => "2560",
                "ResolutionSizeY" => "1440",
                "FrameRateLimit" => "60.0",
                "PreferredFullscreenMode" | "FullscreenMode" => "2",
                "bUseVSync" => "False",
                r if r.starts_with("sg.") => "1",
                _ => continue,
            };
            ini.push_str(&format!("{raw}={value}\n"));
        }
        fs::write(acc.join("WindowsClient/GameUserSettings.ini"), &ini).unwrap();
        portable::patch_shared_local(root.path(), &account, &shared_cloud, &decoded.video)
            .unwrap();
        let applied = fs::read_to_string(acc.join("WindowsClient/GameUserSettings.ini")).unwrap();
        for expected in [
            "FrameRateLimit=144.000000",
            "bUseVSync=True",
            "sg.ShadowQuality=4",
        ] {
            assert!(applied.contains(expected), "{expected} em {applied}");
        }
        for kept in [
            "ResolutionSizeX=2560",
            "ResolutionSizeY=1440",
            "PreferredFullscreenMode=2",
            "FullscreenMode=2",
        ] {
            assert!(applied.contains(kept), "{kept} em {applied}");
        }
        let local_ini = fs::read_to_string(acc.join("Windows/RiotUserSettings.ini")).unwrap();
        for (_group, game, _key, _min, _max) in portable::test_field_specs() {
            assert!(
                local_ini.lines().any(|l| l.starts_with(&format!("{game}="))),
                "campo {game} não aplicado no espelho local"
            );
        }
    }

    #[test]
    fn generated_code_omits_non_portable_fields() {
        let cloud = serde_json::json!({
            "floatSettings": [
                {"settingEnum": "EAresFloatSettingName::MouseSensitivity", "value": 0.4}
            ],
            "boolSettings": [
                {"settingEnum": "EAresBoolSettingName::HasSeenSettingsTutorial", "value": true},
                {"settingEnum": "EAresBoolSettingName::HasAcceptedCodeOfConduct", "value": true},
                {"settingEnum": "EAresBoolSettingName::LeftHanded", "value": "nao-bool"}
            ],
            "intSettings": [
                {"settingEnum": "EAresIntSettingName::LastAcceptedCodeOfConductVersion", "value": 5}
            ],
            "stringSettings": [
                {"settingEnum": "EAresStringSettingName::SavedCrosshairProfileData", "value": "{\"profiles\":[]}"}
            ],
            "actionMappings": [{"name": "Ability1", "key": "Q", "bindIndex": 0}],
            "axisMappings": [{"name": "MoveForward", "scale": 1.0}],
            "settingsProfiles": [{"name": "x"}],
            "settingsProfileData": {"x": 1},
            "unknownSection": {"a": 1}
        });
        let selection = portable::share_fields(&cloud).unwrap();
        assert_eq!(selection.fields.len(), 1);
        assert!(selection.fields.contains_key("general.mouse.sensitivity"));
        assert!(selection
            .excluded
            .iter()
            .any(|x| x == "general.other.left_handed"));
        let share = fresh_share(&test_profile("Exclusões"), selection.fields, BTreeMap::new());
        let code = encode(&share).unwrap();
        let decoded = decode(&code).unwrap();
        assert!(decoded.settings.keys().all(|k| k == "general.mouse.sensitivity"));
        assert!(decoded.video.is_empty());
        let raw_json = serde_json::to_string(&decoded).unwrap();
        for forbidden in [
            "HasSeen",
            "HasAccepted",
            "LastAccepted",
            "SavedCrosshairProfileData",
            "Ability1",
            "axisMappings",
            "settingsProfiles",
            "settingsProfileData",
        ] {
            assert!(!raw_json.contains(forbidden), "{forbidden} vazou no código");
        }
        assert!(raw_json.contains("general.mouse.sensitivity"));
    }

    #[test]
    fn legacy_v1_code_without_video_field_remains_valid() {
        let raw = br#"{"v":1,"name":"Legado","author":"pon//kan. dev","description":"antigo","settings":{"general.mouse.sensitivity":0.5}}"#;
        let mut z = DeflateEncoder::new(Vec::new(), Compression::best());
        z.write_all(raw).unwrap();
        let packed = z.finish().unwrap();
        let code = format!(
            "PKN1.{}.{}",
            URL_SAFE_NO_PAD.encode(&packed),
            digest(&packed)
        );
        let decoded = decode(&code).unwrap();
        assert_eq!(decoded.v, 1);
        assert_eq!(decoded.author.as_deref(), Some("pon//kan. dev"));
        assert_eq!(decoded.description.as_deref(), Some("antigo"));
        assert!(decoded.video.is_empty());
        assert_eq!(
            decoded.settings["general.mouse.sensitivity"],
            serde_json::json!(0.5)
        );
        let tmp = crate::testutil::TempDir::new("share-legacy");
        let profile = import_at(tmp.path(), &decoded).unwrap();
        assert_eq!(profile.shared, Some(true));
        assert_eq!(profile.author.as_deref(), Some("pon//kan. dev"));
    }

    #[test]
    fn decode_rejects_unsupported_or_malformed_settings_payloads() {
        let mut unsupported = Share {
            v: 1,
            name: "Invalido".into(),
            author: None,
            description: None,
            settings: BTreeMap::from([(
                "controls.bindings".to_string(),
                serde_json::json!([]),
            )]),
            video: BTreeMap::new(),
        };
        assert!(encode(&unsupported).is_err());
        unsupported.settings = BTreeMap::from([(
            "general.mouse.sensitivity".to_string(),
            serde_json::json!("fora"),
        )]);
        assert!(encode(&unsupported).is_err());
        let with_resolution = Share {
            v: 1,
            name: "Invalido".into(),
            author: None,
            description: None,
            settings: BTreeMap::new(),
            video: BTreeMap::from([("display.width".to_string(), serde_json::json!(1920))]),
        };
        assert!(encode(&with_resolution).is_err());
    }

    #[test]
    fn malformed_cloud_field_is_skipped_without_aborting_share() {
        let cloud = serde_json::json!({
            "floatSettings": [
                {"settingEnum": "EAresFloatSettingName::MouseSensitivity", "value": 0.5},
                {"settingEnum": "EAresFloatSettingName::MinimapSize", "value": 99.0}
            ],
            "boolSettings": [], "intSettings": [], "stringSettings": [], "actionMappings": []
        });
        let selection = portable::share_fields(&cloud).unwrap();
        assert_eq!(selection.fields.len(), 1);
        assert!(selection
            .excluded
            .iter()
            .any(|x| x == "general.minimap.size"));
        let share = fresh_share(&test_profile("Tolerante"), selection.fields, BTreeMap::new());
        let decoded = decode(&encode(&share).unwrap()).unwrap();
        assert!(!decoded.settings.contains_key("general.minimap.size"));
        assert_eq!(
            decoded.settings["general.mouse.sensitivity"],
            serde_json::json!(0.5)
        );
    }
}
