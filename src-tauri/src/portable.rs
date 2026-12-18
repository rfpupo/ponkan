use base64::{engine::general_purpose::STANDARD, Engine as _};
use flate2::{read::DeflateDecoder, write::DeflateEncoder, Compression};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    io::{Cursor, Read, Write},
    path::Path,
};
use uuid::Uuid;
use zip::{write::SimpleFileOptions, CompressionMethod, ZipArchive, ZipWriter};

const MAX_ARCHIVE: u64 = 32 * 1024 * 1024;
const MAX_FILE: u64 = 16 * 1024 * 1024;
const MAX_TOTAL: u64 = 64 * 1024 * 1024;
const MAX_FILES: usize = 1024;
type Files = BTreeMap<String, Vec<u8>>;
type R<T> = Result<T, String>;
fn err(e: impl std::fmt::Display) -> String {
    e.to_string()
}
fn sha(b: &[u8]) -> String {
    format!("{:x}", Sha256::digest(b))
}
fn pretty(v: &impl Serialize) -> R<Vec<u8>> {
    serde_json::to_vec_pretty(v).map_err(err)
}
fn parse<T: serde::de::DeserializeOwned>(b: &[u8]) -> R<T> {
    serde_json::from_slice(b).map_err(err)
}
fn safe_path(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 512
        && s.split('/').all(|p| {
            !p.is_empty()
                && p != "."
                && p != ".."
                && !p.ends_with(['.', ' '])
                && !p
                    .chars()
                    .any(|c| c.is_control() || "\\:*?\"<>|".contains(c))
                && {
                    let stem = p.split('.').next().unwrap_or("").to_ascii_uppercase();
                    !matches!(
                        stem.as_str(),
                        "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$"
                    ) && !(stem.len() == 4
                        && (stem.starts_with("COM") || stem.starts_with("LPT"))
                        && stem.as_bytes()[3].is_ascii_digit())
                }
        })
}
fn allowed(s: &str) -> bool {
    matches!(
        s,
        "editor-draft.json"
            | "profile.json"
            | "settings.json"
            | "integrity.json"
            | "assets/avatar.webp"
            | "assets/avatar.jpeg"
            | "assets/avatar.png"
            | "raw/cloud.txt"
            | "raw/share.json"
    ) || (s.starts_with("raw/Config/")
        && s.rsplit('/').next().is_some_and(|n| {
            let n = n.to_ascii_lowercase();
            (n.ends_with(".ini") || n.ends_with(".json"))
                && !n.contains("credential")
                && !n.contains("lockfile")
                && !n.contains("token")
                && !n.contains("password")
        }))
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Manifest {
    pub format: String,
    pub format_version: u32,
    pub id: String,
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub author: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub avatar: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub created_at: Option<String>,
    pub updated_at: String,
    pub app_version: String,
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Integrity {
    algorithm: String,
    files: BTreeMap<String, String>,
}
#[derive(Serialize)]
pub struct Resolution {
    pub width: u64,
    pub height: u64,
}
/// Inventário honesto do que o pacote portátil contém (Fase 5).
#[derive(Serialize)]
pub struct Inventory {
    pub cloud_fields: usize,
    pub video_fields: usize,
    pub categories: Vec<String>,
    pub resolution: Option<Resolution>,
    pub display_mode: Option<String>,
    pub includes_bindings: bool,
    pub excluded: Vec<String>,
}
#[derive(Serialize)]
pub struct Preview {
    pub manifest: Manifest,
    pub edited: bool,
    pub duplicate: bool,
    pub suggested_name: String,
    pub avatar: Option<String>,
    pub origin: String,
    pub inventory: Inventory,
    pub duplicate_of: Option<String>,
}
pub struct Package {
    pub manifest: Manifest,
    pub files: Files,
    pub edited: bool,
}
fn decode(b: &[u8]) -> R<Value> {
    let raw = STANDARD
        .decode(b)
        .map_err(|_| "Configurações Riot inválidas")?;
    let mut plain = Vec::new();
    DeflateDecoder::new(raw.as_slice())
        .take(MAX_FILE + 1)
        .read_to_end(&mut plain)
        .map_err(err)?;
    if plain.len() as u64 > MAX_FILE {
        return Err("Configurações Riot excedem o limite".into());
    }
    let value: Value = parse(&plain)?;
    if !value.is_object()
        || !value.get("floatSettings").is_some_and(Value::is_array)
        || !value.get("boolSettings").is_some_and(Value::is_array)
        || !value.get("actionMappings").is_some_and(Value::is_array)
    {
        return Err("Estrutura de configurações Riot não reconhecida".into());
    }
    Ok(value)
}
fn encode(v: &Value) -> R<Vec<u8>> {
    let mut enc = DeflateEncoder::new(Vec::new(), Compression::default());
    enc.write_all(&serde_json::to_vec(v).map_err(err)?)
        .map_err(err)?;
    Ok(STANDARD.encode(enc.finish().map_err(err)?).into_bytes())
}
// Each binding is grounded in observed Riot enums, not guessed default values.
pub(crate) struct Field {
    pub(crate) group: &'static str,
    pub(crate) category: &'static str,
    pub(crate) section: &'static str,
    pub(crate) key: &'static str,
    pub(crate) game: &'static str,
    pub(crate) min: f64,
    pub(crate) max: f64,
}
const FIELDS: &[Field] = &[
    Field {
        group: "floatSettings",
        category: "general",
        section: "mouse",
        key: "sensitivity",
        game: "EAresFloatSettingName::MouseSensitivity",
        min: 0.01,
        max: 10.0,
    },
    Field {
        group: "floatSettings",
        category: "general",
        section: "mouse",
        key: "ads_multiplier",
        game: "EAresFloatSettingName::MouseSensitivityADS",
        min: 0.01,
        max: 10.0,
    },
    Field {
        group: "boolSettings",
        category: "general",
        section: "other",
        key: "left_handed",
        game: "EAresBoolSettingName::LeftHanded",
        min: 0.,
        max: 1.,
    },
    Field {
        group: "boolSettings",
        category: "general",
        section: "minimap",
        key: "center_on_player",
        game: "EAresBoolSettingName::MinimapTranslates",
        min: 0.,
        max: 1.,
    },
    Field {
        group: "floatSettings",
        category: "general",
        section: "minimap",
        key: "size",
        game: "EAresFloatSettingName::MinimapSize",
        min: 0.5,
        max: 2.0,
    },
    Field {
        group: "boolSettings",
        category: "general",
        section: "other",
        key: "show_blood",
        game: "EAresBoolSettingName::ShowBlood",
        min: 0.,
        max: 1.,
    },
    Field {
        group: "boolSettings",
        category: "general",
        section: "other",
        key: "show_blood_visual",
        game: "EAresBoolSettingName::ShowBloodVisual",
        min: 0.,
        max: 1.,
    },
    Field {
        group: "boolSettings",
        category: "audio",
        section: "voice_chat",
        key: "custom_party_voice",
        game: "EAresBoolSettingName::CustomPartyVoiceChatEnabled",
        min: 0.,
        max: 1.,
    },
    Field {
        group: "boolSettings",
        category: "crosshair",
        section: "primary",
        key: "custom_color_enabled",
        game: "EAresBoolSettingName::CrosshairUseCustomColor",
        min: 0.,
        max: 1.,
    },
    Field {
        group: "stringSettings",
        category: "crosshair",
        section: "primary",
        key: "color",
        game: "EAresStringSettingName::CrosshairColor",
        min: 0.,
        max: 0.,
    },
    Field {
        group: "boolSettings",
        category: "crosshair",
        section: "primary",
        key: "center_dot_enabled",
        game: "EAresBoolSettingName::CrosshairDisplayCenterDot",
        min: 0.,
        max: 1.,
    },
    Field {
        group: "floatSettings",
        category: "crosshair",
        section: "primary",
        key: "center_dot_size",
        game: "EAresFloatSettingName::CrosshairCenterDotSize",
        min: 1.,
        max: 6.,
    },
    Field {
        group: "floatSettings",
        category: "crosshair",
        section: "inner_lines",
        key: "length",
        game: "EAresFloatSettingName::CrosshairInnerLinesLineLength",
        min: 0.,
        max: 20.,
    },
    Field {
        group: "floatSettings",
        category: "crosshair",
        section: "inner_lines",
        key: "vertical_length",
        game: "EAresFloatSettingName::CrosshairInnerLinesLineLengthVertical",
        min: 0.,
        max: 20.,
    },
    Field {
        group: "floatSettings",
        category: "crosshair",
        section: "inner_lines",
        key: "offset",
        game: "EAresFloatSettingName::CrosshairInnerLinesLineOffset",
        min: 0.,
        max: 20.,
    },
    Field {
        group: "floatSettings",
        category: "crosshair",
        section: "inner_lines",
        key: "thickness",
        game: "EAresFloatSettingName::CrosshairInnerLinesLineThickness",
        min: 0.,
        max: 10.,
    },
    Field {
        group: "floatSettings",
        category: "crosshair",
        section: "inner_lines",
        key: "opacity",
        game: "EAresFloatSettingName::CrosshairInnerLinesOpacity",
        min: 0.,
        max: 1.,
    },
    Field {
        group: "boolSettings",
        category: "crosshair",
        section: "inner_lines",
        key: "shooting_error",
        game: "EAresBoolSettingName::CrosshairInnerLinesShowShootingError",
        min: 0.,
        max: 1.,
    },
    Field {
        group: "floatSettings",
        category: "crosshair",
        section: "outline",
        key: "opacity",
        game: "EAresFloatSettingName::CrosshairOutlineOpacity",
        min: 0.,
        max: 1.,
    },
    Field {
        group: "boolSettings",
        category: "crosshair",
        section: "outer_lines",
        key: "enabled",
        game: "EAresBoolSettingName::CrosshairOuterLinesShowLines",
        min: 0.,
        max: 1.,
    },
    Field {
        group: "floatSettings",
        category: "audio",
        section: "volume",
        key: "master",
        game: "EAresFloatSettingName::OverallVolume",
        min: 0.,
        max: 1.,
    },
    Field {
        group: "floatSettings",
        category: "audio",
        section: "volume",
        key: "music",
        game: "EAresFloatSettingName::AllMusicOverallVolume",
        min: 0.,
        max: 1.,
    },
    Field {
        group: "floatSettings",
        category: "audio",
        section: "volume",
        key: "effects",
        game: "EAresFloatSettingName::SoundEffectsVolume",
        min: 0.,
        max: 1.,
    },
    Field {
        group: "floatSettings",
        category: "audio",
        section: "volume",
        key: "voice_over",
        game: "EAresFloatSettingName::VoiceOverVolume",
        min: 0.,
        max: 1.,
    },
    Field {
        group: "intSettings",
        category: "audio",
        section: "voice_chat",
        key: "microphone_volume",
        game: "EAresIntSettingName::MicVolume",
        min: 0.,
        max: 100.,
    },
    Field {
        group: "intSettings",
        category: "audio",
        section: "voice_chat",
        key: "voice_volume",
        game: "EAresIntSettingName::VoiceVolume",
        min: 0.,
        max: 100.,
    },
    Field {
        group: "boolSettings",
        category: "audio",
        section: "voice_chat",
        key: "push_to_talk",
        game: "EAresBoolSettingName::PushToTalkEnabled",
        min: 0.,
        max: 1.,
    },
    Field {
        group: "boolSettings",
        category: "audio",
        section: "spatial",
        key: "hrtf",
        game: "EAresBoolSettingName::EnableHRTF",
        min: 0.,
        max: 1.,
    },
    // --- Cobertura ampliada (F07): enums verificados em ValoUtils v1.0.21
    // (src/types/valorant-settings.ts para nome/tipo; src/components/
    // parsed-settings-viewer.tsx e src/i18n/locales/en.json para faixas).
    // Os 10 enums de estado/consentimento da auditoria NÃO entram.
    Field {
        group: "intSettings",
        category: "general",
        section: "accessibility",
        key: "color_blind_mode",
        game: "EAresIntSettingName::ColorBlindMode",
        min: 0.,
        max: 3.,
    },
    Field {
        group: "boolSettings",
        category: "general",
        section: "minimap",
        key: "rotates",
        game: "EAresBoolSettingName::MinimapRotates",
        min: 0.,
        max: 1.,
    },
    Field {
        group: "floatSettings",
        category: "general",
        section: "minimap",
        key: "zoom",
        game: "EAresFloatSettingName::MinimapZoom",
        min: 0.6,
        max: 1.1,
    },
    Field {
        group: "boolSettings",
        category: "crosshair",
        section: "primary",
        key: "fade_with_firing_error",
        game: "EAresBoolSettingName::FadeCrosshairWithFiringError",
        min: 0.,
        max: 1.,
    },
    Field {
        group: "stringSettings",
        category: "crosshair",
        section: "primary",
        key: "profile_name",
        game: "EAresStringSettingName::CrosshairProfileName",
        min: 0.,
        max: 0.,
    },
    Field {
        group: "boolSettings",
        category: "general",
        section: "other",
        key: "auto_equip_strongest",
        game: "EAresBoolSettingName::AutoEquipPrioritizeStrongest",
        min: 0.,
        max: 1.,
    },
    Field {
        group: "boolSettings",
        category: "general",
        section: "other",
        key: "auto_equip_skips_melee",
        game: "EAresBoolSettingName::AutoEquipSkipsMelee",
        min: 0.,
        max: 1.,
    },
    Field {
        group: "boolSettings",
        category: "general",
        section: "other",
        key: "show_corpses",
        game: "EAresBoolSettingName::ShowCorpses",
        min: 0.,
        max: 1.,
    },
    Field {
        group: "boolSettings",
        category: "general",
        section: "other",
        key: "show_final_stats",
        game: "EAresBoolSettingName::ShowFinalStatsInScoreboard",
        min: 0.,
        max: 1.,
    },
    Field {
        group: "boolSettings",
        category: "general",
        section: "other",
        key: "show_keyboard_shortcuts",
        game: "EAresBoolSettingName::ShowKeyboardShortcutsOnButtons",
        min: 0.,
        max: 1.,
    },
    Field {
        group: "boolSettings",
        category: "general",
        section: "other",
        key: "spectator_count",
        game: "EAresBoolSettingName::SpectatorCountWidgetVisible",
        min: 0.,
        max: 1.,
    },
    Field {
        group: "boolSettings",
        category: "general",
        section: "other",
        key: "observers_see_blinds",
        game: "EAresBoolSettingName::ObserversSeeBlinds",
        min: 0.,
        max: 1.,
    },
    Field {
        group: "boolSettings",
        category: "general",
        section: "other",
        key: "shooting_range_bot_armor",
        game: "EAresBoolSettingName::ShootingRangeBotArmorEnabled",
        min: 0.,
        max: 1.,
    },
    Field {
        group: "boolSettings",
        category: "general",
        section: "other",
        key: "shooting_range_bot_strafe",
        game: "EAresBoolSettingName::ShootingRangeBotStrafeEnabled",
        min: 0.,
        max: 1.,
    },
    Field {
        group: "boolSettings",
        category: "audio",
        section: "voice_chat",
        key: "voip_ducks_music",
        game: "EAresBoolSettingName::VoipDucksMusicVolume",
        min: 0.,
        max: 1.,
    },
    Field {
        group: "boolSettings",
        category: "audio",
        section: "volume",
        key: "mute_music_unfocused",
        game: "EAresBoolSettingName::MuteMusicOnAppWindowDeactivate",
        min: 0.,
        max: 1.,
    },
    Field {
        group: "intSettings",
        category: "audio",
        section: "voice_chat",
        key: "mic_sensitivity",
        game: "EAresIntSettingName::MicSensitivityThreshold",
        min: 0.,
        max: 100.,
    },
    // Estatísticas de desempenho (PlayerPerfShow*): modos 0..3 = Off/Text/Graph/
    // Text+Graph (en.json settingsViewer.perfDisplay). Ficam em general.performance
    // e não em "video": settings() sobrescreve a categoria video com o .ini, o que
    // descartaria estes campos de nuvem. São editados via patch() (nuvem).
    Field {
        group: "intSettings",
        category: "general",
        section: "performance",
        key: "client_fps",
        game: "EAresIntSettingName::PlayerPerfShowFrameRate",
        min: 0.,
        max: 3.,
    },
    Field {
        group: "intSettings",
        category: "general",
        section: "performance",
        key: "server_fps",
        game: "EAresIntSettingName::PlayerPerfShowServerFrameRate",
        min: 0.,
        max: 3.,
    },
    Field {
        group: "intSettings",
        category: "general",
        section: "performance",
        key: "packet_loss",
        game: "EAresIntSettingName::PlayerPerfShowPacketLossPercentage",
        min: 0.,
        max: 3.,
    },
    Field {
        group: "intSettings",
        category: "general",
        section: "performance",
        key: "input_latency_cpu",
        game: "EAresIntSettingName::PlayerPerfShowInputLatencyCpu",
        min: 0.,
        max: 3.,
    },
    Field {
        group: "intSettings",
        category: "general",
        section: "performance",
        key: "rhi_present_time",
        game: "EAresIntSettingName::PlayerPerfShowRHIPresentTime",
        min: 0.,
        max: 3.,
    },
    Field {
        group: "intSettings",
        category: "general",
        section: "performance",
        key: "firing_errors",
        game: "EAresIntSettingName::PlayerPerfShowFiringErrors",
        min: 0.,
        max: 3.,
    },
];
fn locate<'a>(v: &'a Value, f: &Field) -> Option<&'a Value> {
    let mut it = v
        .get(f.group)?
        .as_array()?
        .iter()
        .filter(|x| x.get("settingEnum").and_then(Value::as_str) == Some(f.game));
    let first = it.next()?;
    if it.next().is_some() {
        return None;
    }
    first.get("value")
}
fn view(v: &Value) -> R<Value> {
    let mut out = json!({"general":{},"controls":{},"crosshair":{},"video":{},"audio":{}});
    for f in FIELDS {
        if let Some(x) = locate(v, f) {
            if out[f.category][f.section].is_null() {
                out[f.category][f.section] = json!({});
            }
            out[f.category][f.section][f.key] = if f.key == "color" {
                color_to_hex(x).unwrap_or_else(|| x.clone())
            } else {
                x.clone()
            };
        }
    }
    // Raw bindings are retained; the readable list is informational until the full mapping is proven.
    if let Some(a) = v.get("actionMappings").and_then(Value::as_array) {
        out["controls"]["bindings"]=Value::Array(a.iter().map(|x|json!({"action":x.get("name"),"key":x.get("key"),"bind_index":x.get("bindIndex"),"shift":x.get("shift"),"ctrl":x.get("ctrl"),"alt":x.get("alt"),"character":x.get("characterName")})).collect());
    }
    Ok(out)
}
pub(crate) fn color_to_hex(v: &Value) -> Option<Value> {
    let s = v.as_str()?.strip_prefix('(')?.strip_suffix(')')?;
    let values: Vec<_> = s.split(',').collect();
    if values.len() != 4 {
        return None;
    }
    let mut nums = [0u8; 4];
    for (i, (k, n)) in values.iter().filter_map(|p| p.split_once('=')).enumerate() {
        if i >= 4 || k != ["R", "G", "B", "A"][i] {
            return None;
        }
        nums[i] = n.parse().ok()?;
    }
    // Require all four well-formed components, not partial values.
    if values.iter().any(|p| p.split_once('=').is_none()) {
        return None;
    }
    Some(json!(format!(
        "#{:02X}{:02X}{:02X}{:02X}",
        nums[0], nums[1], nums[2], nums[3]
    )))
}
pub(crate) fn hex_to_color(v: &Value) -> Option<Value> {
    let s = v.as_str()?.strip_prefix('#')?;
    if !matches!(s.len(), 6 | 8) || !s.bytes().all(|x| x.is_ascii_hexdigit()) {
        return None;
    }
    let r = u8::from_str_radix(&s[0..2], 16).ok()?;
    let g = u8::from_str_radix(&s[2..4], 16).ok()?;
    let b = u8::from_str_radix(&s[4..6], 16).ok()?;
    let a = if s.len() == 8 {
        u8::from_str_radix(&s[6..8], 16).ok()?
    } else {
        255
    };
    Some(json!(format!("(R={r},G={g},B={b},A={a})")))
}
pub(crate) fn valid_value(f: &Field, v: &Value) -> bool {
    if f.group == "boolSettings" {
        return v.is_boolean();
    }
    if f.group == "stringSettings" {
        if f.key == "color" {
            return color_to_hex(v).is_some();
        }
        // Nome de perfil de mira: texto livre curto, sem caracteres de controle.
        // 128 é um limite defensivo de tamanho (não uma faixa de jogo confirmada).
        return v.as_str().is_some_and(|s| {
            !s.trim().is_empty() && s.chars().count() <= 128 && !s.chars().any(char::is_control)
        });
    }
    if f.group == "intSettings" && !v.is_i64() {
        return false;
    }
    v.as_f64()
        .is_some_and(|n| n.is_finite() && n >= f.min && n <= f.max)
}
fn first_diff(a: &Value, b: &Value, path: &str) -> Option<String> {
    if a == b {
        return None;
    }
    if let (Some(x), Some(y)) = (a.as_object(), b.as_object()) {
        for k in x.keys().chain(y.keys()) {
            let p = if path.is_empty() {
                k.clone()
            } else {
                format!("{path}.{k}")
            };
            if let Some(diff) = first_diff(
                &x.get(k).cloned().unwrap_or(Value::Null),
                &y.get(k).cloned().unwrap_or(Value::Null),
                &p,
            ) {
                return Some(diff);
            }
            if x.contains_key(k) != y.contains_key(k) {
                return Some(p);
            }
        }
    }
    if let (Some(x), Some(y)) = (a.as_array(), b.as_array()) {
        for i in 0..x.len().max(y.len()) {
            let p = format!("{path}[{i}]");
            if let Some(diff) = first_diff(
                x.get(i).unwrap_or(&Value::Null),
                y.get(i).unwrap_or(&Value::Null),
                &p,
            ) {
                return Some(diff);
            }
        }
    }
    Some(path.to_owned())
}
fn patch(v: &Value, edited: &Value) -> R<Value> {
    let base = view(v)?;
    let mut next = v.clone();
    for f in FIELDS {
        let before = &base[f.category][f.section][f.key];
        let after = &edited[f.category][f.section][f.key];
        if before != after {
            let encoded = if f.key == "color" {
                hex_to_color(after).ok_or("Cor de mira inválida: use #RRGGBB ou #RRGGBBAA")?
            } else {
                after.clone()
            };
            if before.is_null() || !valid_value(f, &encoded) {
                return Err(format!(
                    "Valor inválido ou não suportado: {}.{}.{}",
                    f.category, f.section, f.key
                ));
            }
            let a = next[f.group].as_array_mut().ok_or("Configuração ausente")?;
            for x in a {
                if x.get("settingEnum").and_then(Value::as_str) == Some(f.game) {
                    x["value"] = encoded.clone();
                }
            }
        }
    }
    let mut expected = edited.clone();
    if base["crosshair"]["primary"]["color"] != edited["crosshair"]["primary"]["color"] {
        if let Some(c) =
            hex_to_color(&edited["crosshair"]["primary"]["color"]).and_then(|v| color_to_hex(&v))
        {
            expected["crosshair"]["primary"]["color"] = c;
        }
    }
    if let Some(path) = first_diff(&view(&next)?, &expected, "") {
        return Err(format!(
            "settings.json: campo sem mapeamento validado: {path}"
        ));
    }
    Ok(next)
}
const VIDEO_FIELDS: &[(&str, &str, &str)] = &[
    ("ResolutionSizeX", "display", "width"),
    ("ResolutionSizeY", "display", "height"),
    ("FrameRateLimit", "display", "fps_limit"),
    ("PreferredFullscreenMode", "display", "display_mode"),
    // Modo ativo do Unreal Engine (0/1/2). Somente leitura, como a resolução:
    // depende do computador e não é portável. A preferência continua em display_mode.
    ("FullscreenMode", "display", "fullscreen_mode"),
    ("bUseVSync", "display", "vsync"),
    ("sg.ViewDistanceQuality", "graphics", "view_distance"),
    ("sg.AntiAliasingQuality", "graphics", "anti_aliasing"),
    ("sg.ShadowQuality", "graphics", "shadows"),
    (
        "sg.GlobalIlluminationQuality",
        "graphics",
        "global_illumination",
    ),
    ("sg.ReflectionQuality", "graphics", "reflections"),
    ("sg.PostProcessQuality", "graphics", "post_processing"),
    ("sg.TextureQuality", "graphics", "textures"),
    ("sg.EffectsQuality", "graphics", "effects"),
    ("sg.FoliageQuality", "graphics", "foliage"),
    ("sg.ShadingQuality", "graphics", "shading"),
];
fn video_path_for(files: &Files, subject: Option<&str>) -> Option<String> {
    let accounts: Vec<&String> = files
        .keys()
        .filter(|p| {
            p.starts_with("raw/Config/")
                && p.ends_with("/WindowsClient/GameUserSettings.ini")
                && p.split('/').count() == 5
        })
        .collect();
    // Perfil nativo multi-conta: a conta de origem (source_subject) desambigua
    // qual GameUserSettings.ini usar; antes o global podia sobrescrever/omitir.
    if let Some(subject) = subject.filter(|s| !s.is_empty()) {
        if let Some(p) = accounts.iter().find(|p| {
            p.split('/').nth(2).is_some_and(|dir| {
                dir.get(..36).is_some_and(|h| h.eq_ignore_ascii_case(subject))
                    && (dir.len() == 36 || dir.as_bytes().get(36) == Some(&b'-'))
            })
        }) {
            return Some((*p).clone());
        }
    }
    if accounts.len() == 1 {
        return Some(accounts[0].clone());
    }
    let p = "raw/Config/WindowsClient/GameUserSettings.ini";
    files.contains_key(p).then(|| p.to_string())
}
fn video_path(files: &Files) -> Option<String> {
    video_path_for(files, None)
}
fn multiple_account_video_files(files: &Files) -> bool {
    files
        .keys()
        .filter(|p| {
            p.starts_with("raw/Config/")
                && p.ends_with("/WindowsClient/GameUserSettings.ini")
                && p.split('/').count() == 5
        })
        .count()
        > 1
}
fn parse_video(key: &str, value: &str) -> Option<Value> {
    let v = value.trim();
    if key == "bUseVSync" {
        return match v.to_ascii_lowercase().as_str() {
            "true" => Some(json!(true)),
            "false" => Some(json!(false)),
            _ => None,
        };
    }
    if key == "PreferredFullscreenMode" || key == "FullscreenMode" {
        return match v {
            "0" => Some(json!("fullscreen")),
            "1" => Some(json!("windowed_fullscreen")),
            "2" => Some(json!("windowed")),
            _ => None,
        };
    }
    if key == "FrameRateLimit" {
        let n = v.parse::<f64>().ok()?;
        return if n.is_finite() {
            Some(if n == 0.0 {
                json!("unlimited")
            } else {
                json!(n)
            })
        } else {
            None
        };
    }
    v.parse::<u32>().ok().map(|n| json!(n))
}
/// Seções do GameUserSettings.ini onde as chaves de vídeo são lidas/escritas.
/// Compartilhar a mesma regra entre video_view e patch_video evita reportar
/// "ambígua/ausente" por uma chave homônima em outra seção (N4).
fn video_section_ok(section: &str) -> bool {
    section.is_empty()
        || section == "[/Script/ShooterGame.ShooterGameUserSettings]"
        || section == "[/Script/Engine.GameUserSettings]"
        || section == "[ScalabilityGroups]"
}
fn video_view_for(files: &Files, subject: Option<&str>) -> Value {
    let mut v = json!({"display":{},"graphics":{}});
    if let Some(p) = video_path_for(files, subject) {
        if let Ok(s) = std::str::from_utf8(&files[&p]) {
            let mut section = "";
            for line in s.lines() {
                if line.starts_with('[') {
                    section = line;
                    continue;
                }
                if let Some((k, x)) = line.split_once('=') {
                    for &(raw, group, key) in VIDEO_FIELDS {
                        if k == raw && video_section_ok(section) {
                            if let Some(value) = parse_video(raw, x) {
                                v[group][key] = value;
                            }
                        }
                    }
                }
            }
        }
    }
    v
}
fn video_view(files: &Files) -> Value {
    video_view_for(files, None)
}
fn safe_video_value(raw: &str, value: &Value) -> R<String> {
    if raw == "bUseVSync" {
        return value
            .as_bool()
            .map(|b| if b { "True" } else { "False" }.into())
            .ok_or("VSync inválido".into());
    }
    if raw == "FrameRateLimit" {
        if value.as_str() == Some("unlimited") {
            return Ok("0.000000".into());
        }
        return value
            .as_f64()
            .filter(|n| n.is_finite() && *n >= 30.0 && *n <= 1000.0)
            .map(|n| format!("{n:.6}"))
            .ok_or("Limite de FPS inválido".into());
    }
    if raw.starts_with("sg.") {
        return value
            .as_u64()
            .filter(|n| *n <= 4)
            .map(|n| n.to_string())
            .ok_or("Qualidade gráfica inválida".into());
    }
    Err("Resolução e modo de exibição são dependentes do computador e permanecem somente para leitura".into())
}
fn video_target_section(raw: &str) -> &'static str {
    if raw.starts_with("sg.") {
        "[ScalabilityGroups]"
    } else {
        "[/Script/ShooterGame.ShooterGameUserSettings]"
    }
}
fn patch_video(files: &mut Files, desired: &Value) -> R<()> {
    let base = video_view(files);
    if base == *desired {
        return Ok(());
    }
    let path = video_path(files).ok_or("Configurações de vídeo não encontradas")?;
    let mut changes = BTreeMap::new();
    // Chaves ausentes no INI local (ex.: qualidades gráficas que o jogo ainda
    // não escreveu, mas que existem no perfil compartilhado) são acrescentadas
    // na seção canônica com o valor validado — em vez de abortar a aplicação.
    let mut appends: Vec<(&'static str, &'static str, String)> = Vec::new();
    for &(raw, group, key) in VIDEO_FIELDS {
        if base[group][key] != desired[group][key] {
            let value = safe_video_value(raw, &desired[group][key])
                .map_err(|e| format!("settings.json: video.{group}.{key}: {e}"))?;
            if base[group][key].is_null() {
                appends.push((video_target_section(raw), raw, value));
            } else {
                changes.insert(raw, value);
            }
        }
    }
    let s = std::str::from_utf8(&files[&path]).map_err(err)?;
    let mut next = String::new();
    let mut count = BTreeMap::new();
    let mut section = String::new();
    for line in s.split_inclusive('\n') {
        let body = line.trim_end_matches(['\r', '\n']);
        if body.starts_with('[') {
            section = body.to_string();
            next.push_str(line);
            continue;
        }
        // Só conta/substitui a chave na seção em que video_view a lê; uma chave
        // homônima em outra seção não torna a edição ambígua nem é alterada (N4).
        if video_section_ok(&section) {
            if let Some((k, _)) = body.split_once('=') {
                if let Some(value) = changes.get(k) {
                    next.push_str(k);
                    next.push('=');
                    next.push_str(value);
                    next.push_str(&line[body.len()..]);
                    *count.entry(k).or_insert(0) += 1;
                    continue;
                }
            }
        }
        next.push_str(line);
    }
    if changes.keys().any(|k| count.get(k) != Some(&1)) {
        return Err("Configuração de vídeo ambígua".into());
    }
    if !appends.is_empty() {
        // Insere cada chave ausente na seção canônica; cria a seção no fim se
        // ela ainda não existir no arquivo. Preserva o terminador de linha
        // predominante do arquivo (CRLF/LF).
        let eol = if s.contains("\r\n") { "\r\n" } else { "\n" };
        let mut sections = std::collections::BTreeMap::<&'static str, Vec<(&'static str, String)>>::new();
        for (section, raw, value) in appends {
            sections.entry(section).or_default().push((raw, value));
        }
        for (section, entries) in sections {
            let lines: Vec<&str> = next.split_inclusive('\n').collect();
            let section_line = lines
                .iter()
                .position(|l| l.trim_end_matches(['\r', '\n']).trim() == section);
            let insert_at = if let Some(idx) = section_line {
                // Fim da seção: próxima linha que inicia seção ou EOF.
                let mut at = lines.len();
                for (offset, line) in lines.iter().enumerate().skip(idx + 1) {
                    if line.trim_start().starts_with('[') {
                        at = offset;
                        break;
                    }
                }
                at
            } else {
                lines.len()
            };
            let mut block = String::new();
            if section_line.is_none() {
                block.push_str(section);
                block.push_str(eol);
            }
            for (raw, value) in entries {
                block.push_str(raw);
                block.push('=');
                block.push_str(&value);
                block.push_str(eol);
            }
            let mut before: String = lines[..insert_at].concat();
            // Se a seção existente termina na última linha sem quebra (comum
            // em INIs reais), garante EOL antes do bloco para não grudar a
            // primeira chave nova na última linha existente.
            if !block.is_empty() && !before.is_empty() && !before.ends_with('\n') {
                before.push_str(eol);
            }
            let after: String = lines[insert_at..].concat();
            next = format!("{before}{block}{after}");
        }
    }
    files.insert(path, next.into_bytes());
    if video_view(files) != *desired {
        return Err("settings.json contém configuração de vídeo não suportada".into());
    }
    Ok(())
}
fn patch_local_cloud_fields(files: &mut Files, original: &Value, next: &Value) -> R<()> {
    let mut paths: Vec<_> = files
        .keys()
        .filter(|p| {
            p.starts_with("raw/Config/")
                && p.ends_with("/Windows/RiotUserSettings.ini")
                && p.split('/').count() == 5
        })
        .cloned()
        .collect();
    if paths.len() > 1 {
        return Err("O perfil contém várias contas; não é possível editar a configuração local com segurança".into());
    }
    let Some(path) = paths.pop() else {
        return Ok(());
    };
    let mut edits = BTreeMap::new();
    for f in FIELDS {
        if locate(original, f) != locate(next, f) {
            if let Some(v) = locate(next, f) {
                let val = if let Some(b) = v.as_bool() {
                    if b {
                        "True".into()
                    } else {
                        "False".into()
                    }
                } else if let Some(s) = v.as_str() {
                    s.to_owned()
                } else if v.is_i64() || v.is_u64() {
                    // Inteiros: decimal simples, sem notação exponencial.
                    v.to_string()
                } else if let Some(n) = v.as_f64() {
                    // Floats em decimal fixo: o to_string() de serde_json (ryu) pode
                    // emitir notação exponencial (ex.: 1e-7), inválida no .ini (N2).
                    format!("{n:.6}")
                } else {
                    v.to_string()
                };
                edits.insert(f.game, val);
            }
        }
    }
    let s = std::str::from_utf8(&files[&path]).map_err(err)?;
    // Guarda de unicidade: chave duplicada tornaria a edição ambígua (qual linha
    // vale?). Rejeita com erro claro em vez de sobrescrever às cegas.
    let mut occurrences: BTreeMap<&str, usize> = BTreeMap::new();
    for line in s.split_inclusive('\n') {
        let body = line.trim_end_matches(['\r', '\n']);
        if let Some((key, _)) = body.split_once('=') {
            if edits.contains_key(key) {
                *occurrences.entry(key).or_insert(0) += 1;
            }
        }
    }
    if let Some((key, n)) = occurrences.iter().find(|(_, n)| **n > 1) {
        return Err(format!(
            "Chave duplicada no RiotUserSettings.ini: {key} ({n} ocorrências)"
        ));
    }
    let mut out = String::new();
    for line in s.split_inclusive('\n') {
        let body = line.trim_end_matches(['\r', '\n']);
        if let Some((key, _)) = body.split_once('=') {
            if let Some(v) = edits.get(key) {
                out.push_str(key);
                out.push('=');
                out.push_str(v);
                out.push_str(&line[body.len()..]);
                continue;
            }
        }
        out.push_str(line);
    }
    // Append de chave ausente: o espelho local recebe o campo mesmo que o .ini
    // original ainda não o contenha (ex.: aplicação de perfil compartilhado).
    for (key, v) in &edits {
        if !occurrences.contains_key(*key) {
            if !out.is_empty() && !out.ends_with('\n') {
                out.push('\n');
            }
            out.push_str(key);
            out.push('=');
            out.push_str(v);
            out.push('\n');
        }
    }
    files.insert(path, out.into_bytes());
    Ok(())
}
fn shared_files(s: &crate::share::Share) -> R<Files> {
    crate::share::validate(s)?;
    let cloud = share_cloud(&s.settings)?;
    Ok(Files::from([
        ("raw/share.json".into(), pretty(s)?),
        ("raw/cloud.txt".into(), encode(&cloud)?),
    ]))
}
fn settings(files: &Files) -> R<Value> {
    let mut v = view(&decode(
        files.get("raw/cloud.txt").ok_or("Dados Riot ausentes")?,
    )?)?;
    v["video"] = video_view(files);
    if let Some(raw) = files.get("raw/share.json") {
        if raw.len() > 32768 {
            return Err("Dados compartilháveis excedem o limite".into());
        }
        let s: crate::share::Share = parse(raw)?;
        crate::share::validate(&s)?;
        for (key, value) in &s.video {
            let (group, field) = key.split_once('.').ok_or("Campo de vídeo inválido")?;
            v["video"][group][field] = value.clone();
        }
    }
    Ok(v)
}
fn avatar_data(files: &Files, m: &Manifest) -> R<Option<String>> {
    let Some(p) = &m.avatar else { return Ok(None) };
    let b = files.get(p).ok_or("Avatar ausente")?;
    if b.len() > 1024 * 1024 {
        return Err("Avatar excede o limite".into());
    }
    let mime = match p.as_str() {
        "assets/avatar.jpeg" if b.starts_with(&[0xff, 0xd8, 0xff]) => "jpeg",
        "assets/avatar.png" if b.starts_with(b"\x89PNG\r\n\x1a\n") => "png",
        "assets/avatar.webp" if b.starts_with(b"RIFF") && b.get(8..12) == Some(b"WEBP") => "webp",
        _ => return Err("Imagem de perfil inválida".into()),
    };
    Ok(Some(format!(
        "data:image/{mime};base64,{}",
        STANDARD.encode(b)
    )))
}
fn metadata(m: &Manifest) -> R<()> {
    if m.format != "ponkan" || m.format_version != 1 {
        return Err("Formato .pkn incompatível".into());
    }
    Uuid::parse_str(&m.id).map_err(|_| "Identificador inválido")?;
    crate::profiles::validate_name(&m.name)?;
    for (v, max) in [(&m.author, 80), (&m.description, 512)] {
        if v.as_ref().is_some_and(|s| {
            s.chars().count() > max || s.chars().any(|c| c.is_control() && c != '\n')
        }) {
            return Err("Metadados inválidos".into());
        }
    }
    time::OffsetDateTime::parse(
        &m.updated_at,
        &time::format_description::well_known::Rfc3339,
    )
    .map_err(|_| "Data inválida")?;
    if let Some(s) = &m.created_at {
        time::OffsetDateTime::parse(s, &time::format_description::well_known::Rfc3339)
            .map_err(|_| "Data inválida")?;
    }
    if m.app_version.len() > 64 {
        return Err("Versão inválida".into());
    }
    Ok(())
}
fn write_zip(files: &Files) -> R<Vec<u8>> {
    let mut w = ZipWriter::new(Cursor::new(Vec::new()));
    let opts = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
    for (name, b) in files {
        w.start_file(name, opts).map_err(err)?;
        w.write_all(b).map_err(err)?;
    }
    Ok(w.finish().map_err(err)?.into_inner())
}
fn read_zip(bytes: &[u8]) -> R<Files> {
    if bytes.len() as u64 > MAX_ARCHIVE {
        return Err("Arquivo .pkn muito grande".into());
    }
    let mut z = ZipArchive::new(Cursor::new(bytes)).map_err(|_| "Arquivo .pkn inválido")?;
    if z.len() > MAX_FILES {
        return Err("Quantidade excessiva de arquivos".into());
    }
    let mut out = Files::new();
    let mut names = BTreeSet::new();
    let mut total = 0u64;
    for i in 0..z.len() {
        let mut f = z.by_index(i).map_err(err)?;
        let name = f.name().map_err(err)?.into_owned();
        if f.is_dir() {
            if !safe_path(name.trim_end_matches('/')) {
                return Err("Caminho inválido".into());
            }
            continue;
        }
        if !safe_path(&name)
            || !allowed(&name)
            || !names.insert(name.to_ascii_lowercase())
            || f.enclosed_name().is_none()
            || f.unix_mode().is_some_and(|m| m & 0o170000 == 0o120000)
        {
            return Err(format!("Arquivo não permitido: {name}"));
        }
        if f.size() > MAX_FILE || total.saturating_add(f.size()) > MAX_TOTAL {
            return Err("Limite de descompressão excedido".into());
        }
        let mut b = Vec::new();
        (&mut f)
            .take(MAX_FILE + 1)
            .read_to_end(&mut b)
            .map_err(err)?;
        if b.len() as u64 != f.size() {
            return Err("Arquivo incompleto".into());
        }
        total += b.len() as u64;
        if total > MAX_TOTAL {
            return Err("Limite de descompressão excedido".into());
        }
        out.insert(name, b);
    }
    Ok(out)
}
fn with_integrity(files: &mut Files) -> R<()> {
    files.remove("integrity.json");
    let entries = files.iter().map(|(k, v)| (k.clone(), sha(v))).collect();
    files.insert(
        "integrity.json".into(),
        pretty(&Integrity {
            algorithm: "sha256".into(),
            files: entries,
        })?,
    );
    Ok(())
}
pub fn inspect(bytes: &[u8]) -> R<Package> {
    let mut files = read_zip(bytes)?;
    if files.contains_key("editor-draft.json") {
        return Err(
            "Este arquivo contém um rascunho não validado e não pode ser importado.".into(),
        );
    }
    let manifest: Manifest = parse(files.get("profile.json").ok_or("profile.json ausente")?)?;
    metadata(&manifest)?;
    avatar_data(&files, &manifest)?;
    if files
        .keys()
        .filter(|p| p.starts_with("assets/"))
        .any(|p| Some(p) != manifest.avatar.as_ref())
    {
        return Err("Avatar não referenciado".into());
    }
    let integrity: Integrity = parse(
        files
            .get("integrity.json")
            .ok_or("integrity.json ausente")?,
    )?;
    if integrity.algorithm != "sha256" || integrity.files.len() + 1 != files.len() {
        return Err("Manifesto de integridade inválido".into());
    }
    let mut edited = false;
    for (p, b) in &files {
        if p == "integrity.json" {
            continue;
        }
        let old = integrity
            .files
            .get(p)
            .ok_or("Arquivo não listado na integridade")?;
        if old.len() != 64 || !old.bytes().all(|c| c.is_ascii_hexdigit()) {
            return Err("Hash inválido".into());
        }
        if !old.eq_ignore_ascii_case(&sha(b)) {
            if p == "settings.json" || p == "profile.json" {
                edited = true
            } else {
                return Err(format!("Arquivo modificado ou corrompido: {p}"));
            }
        }
    }
    if let Some(raw) = files.get("raw/share.json") {
        if raw.len() > 32768 || files.keys().any(|p| p.starts_with("raw/Config/")) {
            return Err("Arquivo de perfil incompatível".into());
        }
        let s: crate::share::Share = parse(raw)?;
        crate::share::validate(&s)?;
        if decode(files.get("raw/cloud.txt").ok_or("Dados Riot ausentes")?)?
            != share_cloud(&s.settings)?
        {
            return Err("Configurações do perfil inconsistentes".into());
        }
        let desired: Value = parse(files.get("settings.json").ok_or("settings.json ausente")?)?;
        if desired != settings(&files)? || edited {
            return Err("Arquivo de perfil modificado ou inconsistente".into());
        }
        return Ok(Package {
            manifest,
            files,
            edited: false,
        });
    }
    if !files.keys().any(|p| p.starts_with("raw/Config/")) {
        return Err("Configurações locais ausentes".into());
    }
    let original = settings(&files)?;
    let desired: Value = parse(files.get("settings.json").ok_or("settings.json ausente")?)?;
    if desired != original {
        patch_video(&mut files, &desired["video"])?;
        let cloud = decode(&files["raw/cloud.txt"])?;
        let mut cloud_view = desired.clone();
        cloud_view["video"] = json!({});
        let next = patch(&cloud, &cloud_view)?;
        if next != cloud {
            patch_local_cloud_fields(&mut files, &cloud, &next)?;
            files.insert("raw/cloud.txt".into(), encode(&next)?);
        }
        edited = true;
    }
    if edited {
        with_integrity(&mut files)?;
    }
    Ok(Package {
        manifest,
        files,
        edited,
    })
}
fn read_limited(p: &Path) -> R<Vec<u8>> {
    let f = fs::File::open(p).map_err(err)?;
    let mut b = Vec::new();
    f.take(MAX_ARCHIVE + 1).read_to_end(&mut b).map_err(err)?;
    if b.len() as u64 > MAX_ARCHIVE {
        return Err("Arquivo muito grande".into());
    }
    Ok(b)
}
pub fn export(
    id: &str,
    avatar: Option<String>,
    author: Option<String>,
    description: Option<String>,
) -> R<Vec<u8>> {
    let profile = crate::profiles::find(id)?;
    let mut files = if profile.shared == Some(true) {
        let mut s = crate::share::load(id)?;
        s.name = profile.name.clone();
        s.author = author.clone();
        s.description = description.clone();
        shared_files(&s)?
    } else {
        let root = crate::profiles::config_for(id)?;
        let mut files = Files::new();
        files.insert(
            "raw/cloud.txt".into(),
            crate::profiles::cloud_for(id)?.into_bytes(),
        );
        for e in walkdir::WalkDir::new(&root) {
            let e = e.map_err(err)?;
            if e.file_type().is_symlink() {
                return Err("Link simbólico nas configurações".into());
            }
            if !e.file_type().is_file() {
                continue;
            }
            let path = format!(
                "raw/Config/{}",
                e.path()
                    .strip_prefix(&root)
                    .map_err(err)?
                    .to_string_lossy()
                    .replace('\\', "/")
            );
            if !safe_path(&path) || !allowed(&path) {
                return Err("Arquivo de configuração não suportado".into());
            }
            if e.metadata().map_err(err)?.len() > MAX_FILE {
                return Err("Arquivo de configuração muito grande".into());
            }
            files.insert(path, fs::read(e.path()).map_err(err)?);
        }
        files
    };
    let avatar_path = if let Some(a) = avatar {
        let (h, b) = a.split_once(',').ok_or("Avatar inválido")?;
        let path = match h {
            "data:image/jpeg;base64" => "assets/avatar.jpeg",
            "data:image/webp;base64" => "assets/avatar.webp",
            "data:image/png;base64" => "assets/avatar.png",
            _ => return Err("Avatar inválido".into()),
        };
        if b.len() > 2 * 1024 * 1024 {
            return Err("Avatar muito grande".into());
        }
        files.insert(path.into(), STANDARD.decode(b).map_err(err)?);
        Some(path.into())
    } else {
        None
    };
    let old = stored_manifest(id)?;
    let manifest = Manifest {
        format: "ponkan".into(),
        format_version: 1,
        id: profile.id,
        name: profile.name,
        author,
        description,
        avatar: avatar_path,
        created_at: old.as_ref().and_then(|m| m.created_at.clone()),
        updated_at: profile.updated_at,
        app_version: env!("CARGO_PKG_VERSION").into(),
    };
    metadata(&manifest)?;
    avatar_data(&files, &manifest)?;
    files.insert("profile.json".into(), pretty(&manifest)?);
    let readable = settings(&files)?;
    files.insert("settings.json".into(), pretty(&readable)?);
    with_integrity(&mut files)?;
    let bytes = write_zip(&files)?;
    inspect(&bytes)?;
    Ok(bytes)
}
fn stored_manifest(id: &str) -> R<Option<Manifest>> {
    Uuid::parse_str(id).map_err(err)?;
    let p = crate::profiles::data_root()?
        .join("profiles")
        .join(id)
        .join("portable.json");
    if !p.exists() {
        return Ok(None);
    }
    Ok(Some(parse(&fs::read(p).map_err(err)?)?))
}
pub fn is_imported(id: &str) -> R<bool> {
    Ok(stored_manifest(id)?.is_some())
}
fn unique_name(name: &str, existing: &[crate::profiles::Profile]) -> String {
    if !existing.iter().any(|p| p.name.eq_ignore_ascii_case(name)) {
        return name.into();
    }
    for i in 2..10000 {
        let suffix = format!(" ({i})");
        let prefix: String = name.chars().take(48 - suffix.len()).collect();
        let n = format!("{prefix}{suffix}");
        if !existing.iter().any(|p| p.name.eq_ignore_ascii_case(&n)) {
            return n;
        }
    }
    Uuid::new_v4().to_string()
}
fn build_inventory(files: &Files) -> Inventory {
    let cloud = files
        .get("raw/cloud.txt")
        .and_then(|b| decode(b).ok())
        .unwrap_or(json!({}));
    let selection = share_fields(&cloud).unwrap_or(ShareSelection {
        fields: BTreeMap::new(),
        excluded: Vec::new(),
    });
    let fields = &selection.fields;
    let cloud_fields = fields.len();
    let mut categories: Vec<String> = FIELDS
        .iter()
        .filter(|f| fields.contains_key(&share_key(f)))
        .map(|f| f.category.to_string())
        .collect();
    categories.sort();
    categories.dedup();
    // Pacotes compartilhados (.pkn com raw/share.json) não trazem Config;
    // o vídeo vem de share.video e precisa aparecer no inventário/preview.
    let video = settings(files)
        .ok()
        .and_then(|v| v.get("video").cloned())
        .filter(|v| !v.is_null())
        .unwrap_or_else(|| video_view(files));
    let count = |v: &Value| {
        v.as_object()
            .map(|o| o.values().filter(|x| !x.is_null()).count())
            .unwrap_or(0)
    };
    let video_fields = count(&video["display"]) + count(&video["graphics"]);
    let resolution = match (
        video["display"]["width"].as_u64(),
        video["display"]["height"].as_u64(),
    ) {
        (Some(width), Some(height)) => Some(Resolution { width, height }),
        _ => None,
    };
    let display_mode = video["display"]["display_mode"].as_str().map(String::from);
    let includes_bindings = cloud
        .get("actionMappings")
        .and_then(Value::as_array)
        .map(|a| !a.is_empty())
        .unwrap_or(false);
    // Só pacotes compartilhados (raw/share.json) têm a projeção restrita;
    // um .pkn integral carrega a Config e a nuvem completas.
    let mut excluded = if files.contains_key("raw/share.json") {
        share_excluded_labels()
    } else {
        Vec::new()
    };
    for item in selection.excluded {
        if !excluded.contains(&item) {
            excluded.push(item);
        }
    }
    Inventory {
        cloud_fields,
        video_fields,
        categories,
        resolution,
        display_mode,
        includes_bindings,
        excluded,
    }
}
pub fn preview(bytes: &[u8]) -> R<Preview> {
    let p = inspect(bytes)?;
    let existing = crate::profiles::list()?;
    let duplicate_of = existing
        .iter()
        .find(|x| x.id == p.manifest.id || x.name.eq_ignore_ascii_case(&p.manifest.name))
        .map(|x| x.id.clone());
    let inventory = build_inventory(&p.files);
    // Pacote com raw/share.json carrega um perfil originalmente recebido por
    // código (origem "shared"), não uma importação/captura nativa.
    let origin = if p.files.contains_key("raw/share.json") {
        "shared"
    } else {
        "imported"
    };
    Ok(Preview {
        duplicate: duplicate_of.is_some(),
        suggested_name: unique_name(&p.manifest.name, &existing),
        avatar: avatar_data(&p.files, &p.manifest)?,
        edited: p.edited,
        origin: origin.into(),
        inventory,
        duplicate_of,
        manifest: p.manifest,
    })
}
pub fn import(bytes: &[u8], name: String) -> R<crate::profiles::Profile> {
    let package = inspect(bytes)?;
    crate::profiles::import_portable(name, package.manifest, package.files)
}

/// Constrói um pacote `.pkn` sintético e íntegro para o sandbox de dev e para
/// os testes. Disponível em builds de teste e em `debug_assertions`; nunca é
/// compilado na build pública/instalador.
#[cfg(any(debug_assertions, test))]
pub(crate) fn dev_package(name: &str, cloud: &Value, video_ini: &[u8]) -> R<Vec<u8>> {
    let mut files = Files::new();
    files.insert("raw/cloud.txt".into(), encode(cloud)?);
    files.insert(
        "raw/Config/WindowsClient/GameUserSettings.ini".into(),
        video_ini.to_vec(),
    );
    let manifest = Manifest {
        format: "ponkan".into(),
        format_version: 1,
        id: Uuid::new_v4().to_string(),
        name: name.into(),
        author: Some("pon//kan. dev".into()),
        description: Some("Perfil fictício do sandbox de desenvolvimento.".into()),
        avatar: None,
        created_at: None,
        updated_at: crate::profiles::timestamp_now()?,
        app_version: env!("CARGO_PKG_VERSION").into(),
    };
    metadata(&manifest)?;
    files.insert("profile.json".into(), pretty(&manifest)?);
    let readable = settings(&files)?;
    files.insert("settings.json".into(), pretty(&readable)?);
    with_integrity(&mut files)?;
    let bytes = write_zip(&files)?;
    inspect(&bytes)?;
    Ok(bytes)
}
// Safe portable cloud application: merge only proven fields into the destination.
// Unknown and account-specific destination values remain unchanged.
pub fn merge_cloud(source: &str, dest: &str) -> R<String> {
    let source = decode(source.as_bytes())?;
    let mut target = decode(dest.as_bytes())?;
    let mut applied = 0;
    for f in FIELDS {
        if let Some(v) = locate(&source, f) {
            if !valid_value(f, v) {
                continue;
            }
            if locate(&target, f).is_some() {
                for x in target[f.group].as_array_mut().unwrap() {
                    if x.get("settingEnum").and_then(Value::as_str) == Some(f.game) {
                        x["value"] = v.clone();
                    }
                }
            } else if let Some(a) = target.get_mut(f.group).and_then(Value::as_array_mut) {
                // The enum is proven; insert only into an existing typed settings list.
                if a.iter()
                    .any(|x| x.get("settingEnum").and_then(Value::as_str) == Some(f.game))
                {
                    continue;
                }
                a.push(json!({"settingEnum":f.game,"value":v}));
            } else {
                // Falha fechada: nunca aplicar o local sem a nuvem correspondente.
                return Err(format!(
                    "A nuvem de destino não possui a lista de configurações necessária para '{}'.",
                    f.game
                ));
            }
            applied += 1;
        }
    }
    // Carry portable bindings/profile arrays from the source when present and
    // non-empty. Empty source arrays (e.g. share-encoded clouds carry
    // actionMappings:[]) must NEVER wipe the destination's bindings. Only arrays
    // actually present in the source are copied; nothing is invented.
    for key in [
        "actionMappings",
        "axisMappings",
        "settingsProfiles",
        "settingsProfileData",
    ] {
        if let Some(a) = source.get(key).and_then(Value::as_array) {
            if !a.is_empty() {
                target[key] = Value::Array(a.clone());
                applied += 1;
            }
        }
    }
    if applied == 0 {
        return Err("Nenhuma configuração portátil compatível encontrada".into());
    }
    String::from_utf8(encode(&target)?).map_err(err)
}
pub fn choose_import() -> R<Option<Vec<u8>>> {
    let Some(path) = rfd::FileDialog::new()
        .add_filter("Ponkan Profile", &["pkn"])
        .pick_file()
    else {
        return Ok(None);
    };
    Ok(Some(read_limited(&path)?))
}
pub fn choose_export(name: &str, bytes: &[u8]) -> R<bool> {
    let Some(mut p) = rfd::FileDialog::new()
        .add_filter("Ponkan Profile", &["pkn"])
        .set_file_name(format!("{name}.pkn"))
        .save_file()
    else {
        return Ok(false);
    };
    if p.extension().and_then(|v| v.to_str()) != Some("pkn") {
        p.set_extension("pkn");
    }
    // Refuse overwrite after extension normalization; no silent truncation.
    let mut f = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&p)
        .map_err(|e| format!("Não foi possível criar o arquivo (use um nome novo): {e}"))?;
    if let Err(e) = f.write_all(bytes).and_then(|_| f.sync_all()) {
        drop(f);
        let _ = fs::remove_file(p);
        return Err(err(e));
    }
    Ok(true)
}

// Share links carry only existing, typed and validated portable settings; no raw account data.
fn share_key(f: &Field) -> String {
    format!("{}.{}.{}", f.category, f.section, f.key)
}
pub(crate) fn decode_share_cloud(s: &str) -> R<Value> {
    decode(s.as_bytes())
}
pub(crate) fn encode_share_cloud(v: &Value) -> R<String> {
    String::from_utf8(encode(v)?).map_err(err)
}
/// Resultado da projeção para compartilhamento: campos válidos selecionados e
/// identificadores dos campos presentes no perfil que foram efetivamente
/// descartados (valor inválido/malformado ou ambíguo).
pub(crate) struct ShareSelection {
    pub fields: BTreeMap<String, Value>,
    pub excluded: Vec<String>,
}
pub(crate) fn share_fields(v: &Value) -> R<ShareSelection> {
    let mut fields = BTreeMap::new();
    let mut excluded = Vec::new();
    for f in FIELDS {
        let entries: Vec<&Value> = v
            .get(f.group)
            .and_then(Value::as_array)
            .map(|a| {
                a.iter()
                    .filter(|x| x.get("settingEnum").and_then(Value::as_str) == Some(f.game))
                    .collect()
            })
            .unwrap_or_default();
        // Campo ausente no perfil não é exclusão: apenas não está definido.
        if entries.is_empty() {
            continue;
        }
        let key = share_key(f);
        if entries.len() != 1 {
            excluded.push(key);
            continue;
        }
        let Some(x) = entries[0].get("value") else {
            excluded.push(key);
            continue;
        };
        if !valid_value(f, x) {
            excluded.push(key);
            continue;
        }
        let value = if f.key == "color" {
            match color_to_hex(x) {
                Some(c) => c,
                None => {
                    excluded.push(key);
                    continue;
                }
            }
        } else {
            x.clone()
        };
        fields.insert(key, value);
    }
    Ok(ShareSelection { fields, excluded })
}
pub(crate) fn share_cloud(fields: &BTreeMap<String, Value>) -> R<Value> {
    let mut out = json!({"floatSettings":[],"boolSettings":[],"intSettings":[],"stringSettings":[],"actionMappings":[]});
    for (key, v) in fields {
        let f = FIELDS
            .iter()
            .find(|f| share_key(f) == *key)
            .ok_or("Configuração do link não suportada.")?;
        let value = if f.key == "color" {
            hex_to_color(v).ok_or("Cor inválida")?
        } else {
            v.clone()
        };
        if !valid_value(f, &value) {
            return Err("Valor de configuração inválido.".into());
        }
        out[f.group]
            .as_array_mut()
            .unwrap()
            .push(json!({"settingEnum":f.game,"value":value}));
    }
    Ok(out)
}
pub(crate) fn validate_share_video(fields: &BTreeMap<String, Value>) -> R<()> {
    for (key, v) in fields {
        let &(raw, _, _) = VIDEO_FIELDS
            .iter()
            .find(|&&(_, group, k)| format!("{group}.{k}") == *key)
            .ok_or("Configuração de vídeo não suportada.")?;
        safe_video_value(raw, v)?;
    }
    Ok(())
}
/// Preview de vídeo de um perfil instalado: (contém vídeo, resolução "L×A").
/// Lê apenas a árvore armazenada do perfil; resolução/modo são somente leitura.
pub fn installed_video_preview(config: &Path) -> (bool, Option<serde_json::Value>) {
    let mut width = None;
    let mut height = None;
    let mut has_video = false;
    let mut stack = vec![config.to_path_buf()];
    while let Some(dir) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                stack.push(path);
                continue;
            }
            if path.extension().and_then(|x| x.to_str()) != Some("ini") {
                continue;
            }
            let Ok(text) = std::fs::read_to_string(&path) else {
                continue;
            };
            let mut section = String::new();
            for line in text.lines() {
                let line = line.trim();
                if line.starts_with('[') {
                    section = line.to_string();
                    continue;
                }
                if !video_section_ok(&section) {
                    continue;
                }
                if let Some((k, v)) = line.split_once('=') {
                    match k.trim() {
                        "ResolutionSizeX" => {
                            width = v.trim().parse::<u64>().ok();
                            has_video = true;
                        }
                        "ResolutionSizeY" => {
                            height = v.trim().parse::<u64>().ok();
                            has_video = true;
                        }
                        "FrameRateLimit" | "bUseVSync" => has_video = true,
                        k if k.starts_with("sg.") => has_video = true,
                        _ => {}
                    }
                }
            }
        }
    }
    let resolution = match (width, height) {
        (Some(w), Some(h)) => Some(json!({ "width": w, "height": h })),
        _ => None,
    };
    (has_video, resolution)
}

/// Rótulos dos campos de vídeo NÃO portáteis por código (resolução e modo dependem
/// do computador; monitor/hardware são preservados no destino). Preview de share.
pub fn share_excluded_labels() -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for &(_raw, group, key) in VIDEO_FIELDS {
        if group != "display" || matches!(key, "fps_limit" | "vsync") {
            continue;
        }
        let label = match key {
            "width" | "height" => "Resolução",
            "display_mode" => "Modo de tela preferencial",
            "fullscreen_mode" => "Modo de tela ativo",
            _ => continue,
        };
        if !out.iter().any(|x| x == label) {
            out.push(label.to_string());
        }
    }
    out.push("Monitor e taxa de atualização".into());
    out.push("Identificadores de hardware".into());
    out
}

pub(crate) fn share_video_fields(root: &Path, source_subject: Option<&str>) -> R<ShareSelection> {
    let mut files = Files::new();
    for e in walkdir::WalkDir::new(root).max_depth(3) {
        let e = e.map_err(err)?;
        if e.file_type().is_symlink() {
            return Err("Link simbólico nas configurações".into());
        }
        if !e.file_type().is_file() || e.file_name() != "GameUserSettings.ini" {
            continue;
        }
        let rel = e
            .path()
            .strip_prefix(root)
            .map_err(err)?
            .to_string_lossy()
            .replace('\\', "/");
        if !rel.ends_with("WindowsClient/GameUserSettings.ini") {
            continue;
        }
        if e.metadata().map_err(err)?.len() > MAX_FILE {
            return Err("Arquivo de configuração muito grande".into());
        }
        files.insert(
            format!("raw/Config/{rel}"),
            fs::read(e.path()).map_err(err)?,
        );
    }
    let view = video_view_for(&files, source_subject);
    let mut fields = BTreeMap::new();
    let mut excluded = Vec::new();
    if multiple_account_video_files(&files) {
        // Várias contas no perfil e sem conta de origem identificável: o INI
        // escolhido é o global (ou nenhum). Reporta a ambiguidade em vez de
        // sugerir que o vídeo veio da conta correta.
        let matched = source_subject.filter(|s| !s.is_empty()).is_some_and(|s| {
            files.keys().any(|p| {
                p.split('/').nth(2).is_some_and(|dir| {
                    dir.get(..36).is_some_and(|h| h.eq_ignore_ascii_case(s))
                        && (dir.len() == 36 || dir.as_bytes().get(36) == Some(&b'-'))
                })
            })
        });
        if !matched {
            excluded.push("video.account_ambiguous".into());
        }
    }
    for &(raw, group, key) in VIDEO_FIELDS {
        let v = &view[group][key];
        if v.is_null() {
            continue;
        }
        if safe_video_value(raw, v).is_ok() {
            fields.insert(format!("{group}.{key}"), v.clone());
        } else {
            // Valor presente mas malformado/fora da faixa segura: descarta
            // individualmente e reporta, sem abortar o compartilhamento inteiro.
            excluded.push(format!("video.{group}.{key}"));
        }
    }
    Ok(ShareSelection { fields, excluded })
}
pub(crate) fn patch_shared_local(
    root: &Path,
    account: &str,
    cloud: &Value,
    video: &BTreeMap<String, Value>,
) -> R<()> {
    let mut files = Files::new();
    for rel in [
        format!("{account}/WindowsClient/GameUserSettings.ini"),
        format!("{account}/Windows/RiotUserSettings.ini"),
        "WindowsClient/GameUserSettings.ini".into(),
    ] {
        let path = root.join(&rel);
        if !path.is_file() {
            continue;
        }
        if fs::metadata(&path).map_err(err)?.len() > MAX_FILE {
            return Err("Arquivo de configuração muito grande".into());
        }
        files.insert(format!("raw/Config/{rel}"), fs::read(path).map_err(err)?);
    }
    if !video.is_empty() {
        validate_share_video(video)?;
        let mut desired = video_view(&files);
        for (k, v) in video {
            let &(raw, group, key) = VIDEO_FIELDS
                .iter()
                .find(|&&(_, g, key)| format!("{g}.{key}") == *k)
                .ok_or("Configuração de vídeo não suportada.")?;
            // Canonicaliza o valor (ex.: fps inteiro → 144.0) para comparar
            // exatamente com a projeção lida do INI.
            let canonical = parse_video(raw, &safe_video_value(raw, v)?)
                .ok_or("Valor de configuração de vídeo inválido.")?;
            desired[group][key] = canonical;
        }
        patch_video(&mut files, &desired)?;
    }
    patch_local_cloud_fields(&mut files, &json!({}), cloud)?;
    for (p, b) in files {
        let rel = p
            .strip_prefix("raw/Config/")
            .ok_or("Configuração inválida")?;
        fs::write(root.join(rel), b).map_err(err)?;
    }
    Ok(())
}

/// Especificação de FIELDS exposta apenas aos testes (`lab`/matriz de cobertura)
/// para não duplicar a lista de campos.
#[cfg(test)]
pub(crate) fn test_field_specs() -> Vec<(&'static str, &'static str, &'static str, f64, f64)> {
    FIELDS
        .iter()
        .map(|f| (f.group, f.game, f.key, f.min, f.max))
        .collect()
}

/// Especificação de VIDEO_FIELDS exposta apenas aos testes.
#[cfg(test)]
pub(crate) fn test_video_keys() -> Vec<(&'static str, &'static str, &'static str)> {
    VIDEO_FIELDS.to_vec()
}

#[cfg(test)]
mod tests {

    #[test]
    fn patch_video_appends_after_ini_without_trailing_newline() {
        let mut files = Files::new();
        files.insert("raw/cloud.txt".into(), encode(&sample_cloud()).unwrap());
        let ini = b"[/Script/ShooterGame.ShooterGameUserSettings]\r\nResolutionSizeX=1920\r\nResolutionSizeY=1080\r\nbUseVSync=False";
        files.insert(
            "raw/Config/WindowsClient/GameUserSettings.ini".into(),
            ini.to_vec(),
        );
        let mut desired = video_view(&files);
        desired["display"]["vsync"] = json!(true);
        desired["display"]["fps_limit"] = json!(240.0);
        patch_video(&mut files, &desired).unwrap();
        let out = String::from_utf8(files["raw/Config/WindowsClient/GameUserSettings.ini"].clone())
            .unwrap();
        assert!(out.contains("bUseVSync=True\r\nFrameRateLimit=240.000000\r\n"), "{out:?}");
        assert_eq!(video_view(&files), desired);
    }

    #[test]
    fn shared_package_inventory_counts_share_video() {
        let cloud = sample_cloud();
        let decoded = decode_share_cloud(&encode_share_cloud(&cloud).unwrap()).unwrap();
        let settings = share_fields(&decoded).unwrap().fields;
        let mut video = BTreeMap::new();
        video.insert("display.vsync".to_string(), json!(true));
        video.insert("graphics.shadows".to_string(), json!(2));
        let share = crate::share::Share {
            v: 1,
            name: "Shared".into(),
            author: None,
            description: None,
            settings,
            video,
        };
        let files = shared_files(&share).unwrap();
        let inv = build_inventory(&files);
        assert_eq!(inv.video_fields, 2, "vídeo do share deve aparecer no inventário");
        assert!(inv.cloud_fields >= 1);
    }

    use super::*;

    const VIDEO: &[u8] =
        b"[/Script/ShooterGame.ShooterGameUserSettings]\nResolutionSizeX=1920\nResolutionSizeY=1080\n";

    fn sample_cloud() -> Value {
        json!({
            "floatSettings": [{ "settingEnum": "EAresFloatSettingName::MouseSensitivity", "value": 0.35 }],
            "boolSettings": [], "actionMappings": []
        })
    }

    fn blob(value: f64) -> String {
        String::from_utf8(
            encode(&json!({
                "floatSettings": [{ "settingEnum": "EAresFloatSettingName::MouseSensitivity", "value": value }],
                "boolSettings": [], "actionMappings": []
            }))
            .unwrap(),
        )
        .unwrap()
    }

    #[test]
    fn valid_package_roundtrip() {
        let bytes = dev_package("Sandbox", &sample_cloud(), VIDEO).unwrap();
        let package = inspect(&bytes).unwrap();
        assert!(!package.edited);
        assert_eq!(package.manifest.name, "Sandbox");
        let readable = settings(&package.files).unwrap();
        assert_eq!(readable["general"]["mouse"]["sensitivity"], json!(0.35));
    }

    #[test]
    fn valid_settings_edit_is_applied() {
        let bytes = dev_package("Sandbox", &sample_cloud(), VIDEO).unwrap();
        let mut files = read_zip(&bytes).unwrap();
        let mut readable: Value = serde_json::from_slice(&files["settings.json"]).unwrap();
        readable["general"]["mouse"]["sensitivity"] = json!(0.5);
        files.insert(
            "settings.json".into(),
            serde_json::to_vec_pretty(&readable).unwrap(),
        );
        let package = inspect(&write_zip(&files).unwrap()).unwrap();
        assert!(package.edited);
        assert_eq!(
            settings(&package.files).unwrap()["general"]["mouse"]["sensitivity"],
            json!(0.5)
        );
    }

    #[test]
    fn out_of_range_edit_is_rejected() {
        let bytes = dev_package("Sandbox", &sample_cloud(), VIDEO).unwrap();
        let mut files = read_zip(&bytes).unwrap();
        let mut readable: Value = serde_json::from_slice(&files["settings.json"]).unwrap();
        readable["general"]["mouse"]["sensitivity"] = json!(999.0);
        files.insert(
            "settings.json".into(),
            serde_json::to_vec_pretty(&readable).unwrap(),
        );
        assert!(inspect(&write_zip(&files).unwrap()).is_err());
    }

    #[test]
    fn tampered_raw_file_is_rejected() {
        let bytes = dev_package("Sandbox", &sample_cloud(), VIDEO).unwrap();
        let mut files = read_zip(&bytes).unwrap();
        files.insert("raw/cloud.txt".into(), b"tampered".into());
        let error = inspect(&write_zip(&files).unwrap()).err().unwrap();
        assert!(error.contains("modificado ou corrompido"), "{error}");
    }

    #[test]
    fn disallowed_file_is_rejected() {
        let bytes = dev_package("Sandbox", &sample_cloud(), VIDEO).unwrap();
        let mut files = read_zip(&bytes).unwrap();
        files.insert("evil.exe".into(), b"x".into());
        assert!(inspect(&write_zip(&files).unwrap()).is_err());
    }

    #[test]
    fn merge_preserves_unshared_destination_fields() {
        let source = blob(0.5);
        let dest = String::from_utf8(
            encode(&json!({
                "floatSettings": [
                    { "settingEnum": "EAresFloatSettingName::MouseSensitivity", "value": 0.3 },
                    { "settingEnum": "EAresFloatSettingName::SomeOtherSetting", "value": 0.9 }
                ],
                "boolSettings": [], "actionMappings": []
            }))
            .unwrap(),
        )
        .unwrap();
        let merged = merge_cloud(&source, &dest).unwrap();
        let value: Value = decode(merged.as_bytes()).unwrap();
        let floats = value["floatSettings"].as_array().unwrap();
        let sensitivity = floats
            .iter()
            .find(|f| f["settingEnum"] == "EAresFloatSettingName::MouseSensitivity")
            .unwrap();
        assert_eq!(sensitivity["value"], json!(0.5));
        assert!(floats
            .iter()
            .any(|f| f["settingEnum"] == "EAresFloatSettingName::SomeOtherSetting"));
    }

    #[test]
    fn share_cloud_encode_decode_roundtrip() {
        let cloud = json!({
            "floatSettings": [
                { "settingEnum": "EAresFloatSettingName::MouseSensitivity", "value": 0.5 }
            ],
            "boolSettings": [], "intSettings": [], "stringSettings": [],
            "actionMappings": []
        });
        let fields = share_fields(&cloud).unwrap().fields;
        let rebuilt = share_cloud(&fields).unwrap();
        let encoded = encode_share_cloud(&rebuilt).unwrap();
        let decoded = decode_share_cloud(&encoded).unwrap();
        assert_eq!(decoded, rebuilt);
        // Payload malformado é rejeitado sem panic.
        assert!(decode_share_cloud("!!!invalid-base64!!!").is_err());
    }

    #[test]
    fn merge_carries_nonempty_bindings() {
        let source = String::from_utf8(
            encode(&json!({
                "floatSettings": [{ "settingEnum": "EAresFloatSettingName::MouseSensitivity", "value": 0.5 }],
                "boolSettings": [],
                "actionMappings": [{ "name": "Ability1", "key": "Q", "bindIndex": 0 }]
            }))
            .unwrap(),
        )
        .unwrap();
        let dest = String::from_utf8(
            encode(&json!({
                "floatSettings": [{ "settingEnum": "EAresFloatSettingName::MouseSensitivity", "value": 0.3 }],
                "boolSettings": [],
                "actionMappings": [{ "name": "Ability1", "key": "C", "bindIndex": 0 }]
            }))
            .unwrap(),
        )
        .unwrap();
        let merged = merge_cloud(&source, &dest).unwrap();
        let value: Value = decode(merged.as_bytes()).unwrap();
        assert_eq!(value["actionMappings"][0]["key"], json!("Q"));
    }

    #[test]
    fn merge_empty_bindings_do_not_wipe_destination() {
        // share-encoded clouds carry actionMappings:[] — must not wipe dest bindings.
        let source = blob(0.5);
        let dest = String::from_utf8(
            encode(&json!({
                "floatSettings": [{ "settingEnum": "EAresFloatSettingName::MouseSensitivity", "value": 0.3 }],
                "boolSettings": [],
                "actionMappings": [{ "name": "Ability1", "key": "C", "bindIndex": 0 }]
            }))
            .unwrap(),
        )
        .unwrap();
        let merged = merge_cloud(&source, &dest).unwrap();
        let value: Value = decode(merged.as_bytes()).unwrap();
        assert_eq!(value["actionMappings"].as_array().unwrap().len(), 1);
        assert_eq!(value["actionMappings"][0]["key"], json!("C"));
    }

    #[test]
    fn edited_package_integrity_is_consistent() {
        let bytes = dev_package("Sandbox", &sample_cloud(), VIDEO).unwrap();
        let mut files = read_zip(&bytes).unwrap();
        let mut readable: Value = serde_json::from_slice(&files["settings.json"]).unwrap();
        readable["general"]["mouse"]["sensitivity"] = json!(0.5);
        files.insert(
            "settings.json".into(),
            serde_json::to_vec_pretty(&readable).unwrap(),
        );
        let package = inspect(&write_zip(&files).unwrap()).unwrap();
        assert!(package.edited);
        // N5: pacote patcheado autoconsistente — re-inspecionar não acusa corrupção.
        let again = inspect(&write_zip(&package.files).unwrap()).unwrap();
        assert_eq!(
            settings(&again.files).unwrap()["general"]["mouse"]["sensitivity"],
            json!(0.5)
        );
    }

    #[test]
    fn share_fields_reports_dropped_and_tolerates_malformed_color() {
        let cloud = json!({
            "floatSettings": [
                {"settingEnum": "EAresFloatSettingName::MouseSensitivity", "value": 0.5},
                {"settingEnum": "EAresFloatSettingName::MinimapSize", "value": 99.0}
            ],
            "boolSettings": [],
            "stringSettings": [
                {"settingEnum": "EAresStringSettingName::CrosshairColor", "value": "(R=999,G=0,B=0,A=255)"}
            ],
            "actionMappings": []
        });
        let selection = share_fields(&cloud).unwrap();
        assert!(selection.fields.contains_key("general.mouse.sensitivity"));
        assert!(!selection.fields.contains_key("general.minimap.size"));
        assert!(!selection.fields.contains_key("crosshair.primary.color"));
        assert!(selection
            .excluded
            .iter()
            .any(|x| x == "general.minimap.size"));
        assert!(selection
            .excluded
            .iter()
            .any(|x| x == "crosshair.primary.color"));
        // Um valor malformado é descartado individualmente; o restante segue.
        let rebuilt = share_cloud(&selection.fields).unwrap();
        assert_eq!(rebuilt["floatSettings"].as_array().unwrap().len(), 1);
    }

    #[test]
    fn share_video_fields_reports_invalid_individual_values() {
        let dir = crate::testutil::TempDir::new("share-video");
        let root = dir.path().join(format!("{}-ap", Uuid::new_v4()));
        let path = root.join("WindowsClient/GameUserSettings.ini");
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(
            &path,
            b"[/Script/Engine.GameUserSettings]\nFrameRateLimit=15.0\nbUseVSync=True\nsg.ShadowQuality=5\n",
        )
        .unwrap();
        let selection = share_video_fields(&root, None).unwrap();
        assert!(selection.fields.contains_key("display.vsync"));
        assert!(!selection.fields.contains_key("display.fps_limit"));
        assert!(!selection.fields.contains_key("graphics.shadows"));
        assert!(selection
            .excluded
            .iter()
            .any(|x| x == "video.display.fps_limit"));
        assert!(selection
            .excluded
            .iter()
            .any(|x| x == "video.graphics.shadows"));
    }

    #[test]
    fn package_inventory_lists_fields_dropped_by_share_projection() {
        let mut files = Files::new();
        files.insert(
            "raw/cloud.txt".into(),
            encode(&json!({
                "floatSettings": [
                    {"settingEnum": "EAresFloatSettingName::MouseSensitivity", "value": 0.5},
                    {"settingEnum": "EAresFloatSettingName::MinimapSize", "value": 99.0}
                ],
                "boolSettings": [], "actionMappings": []
            }))
            .unwrap(),
        );
        let inventory = build_inventory(&files);
        assert_eq!(inventory.cloud_fields, 1);
        assert!(inventory
            .excluded
            .iter()
            .any(|x| x == "general.minimap.size"));
    }

    #[test]
    fn inventory_categories_use_shared_keys() {
        let mut files = Files::new();
        files.insert(
            "raw/cloud.txt".into(),
            encode(&json!({
                "floatSettings": [
                    {"settingEnum": "EAresFloatSettingName::MouseSensitivity", "value": 0.5},
                    {"settingEnum": "EAresFloatSettingName::MinimapSize", "value": 99.0}
                ],
                "boolSettings": [
                    {"settingEnum": "EAresBoolSettingName::LeftHanded", "value": true}
                ],
                "stringSettings": [
                    {"settingEnum": "EAresStringSettingName::CrosshairColor", "value": "(R=1,G=2,B=3,A=255)"}
                ],
                "intSettings": [], "actionMappings": []
            }))
            .unwrap(),
        );
        let inventory = build_inventory(&files);
        assert_eq!(inventory.cloud_fields, 3);
        assert_eq!(inventory.categories, vec!["crosshair", "general"]);
        assert!(inventory
            .excluded
            .iter()
            .any(|x| x == "general.minimap.size"));
    }

    fn all_fields_selection() -> (ShareSelection, Value) {
        let mut cloud = json!({
            "floatSettings": [], "boolSettings": [], "intSettings": [],
            "stringSettings": [], "actionMappings": []
        });
        for f in FIELDS {
            let value = if f.group == "boolSettings" {
                json!(true)
            } else if f.group == "intSettings" {
                json!(f.min as i64)
            } else if f.group == "stringSettings" {
                if f.key == "color" {
                    hex_to_color(&json!("#FF8040FF")).unwrap()
                } else {
                    json!("Mira Sandbox")
                }
            } else if f.min == 0.0 && f.max == 1.0 {
                json!(0.5)
            } else {
                json!((f.min + f.max) / 2.0)
            };
            cloud[f.group]
                .as_array_mut()
                .unwrap()
                .push(json!({"settingEnum": f.game, "value": value}));
        }
        let selection = share_fields(&cloud).unwrap();
        assert!(selection.excluded.is_empty(), "{:?}", selection.excluded);
        (selection, cloud)
    }

    #[test]
    fn share_projection_covers_every_field_and_rebuilds_cloud() {
        let (selection, _) = all_fields_selection();
        assert_eq!(selection.fields.len(), FIELDS.len());
        let rebuilt = share_cloud(&selection.fields).unwrap();
        let back = share_fields(&rebuilt).unwrap();
        assert!(back.excluded.is_empty());
        assert_eq!(back.fields, selection.fields);
    }

    #[test]
    fn shared_apply_patches_every_cloud_field_and_safe_video_locally() {
        let (selection, _) = all_fields_selection();
        let cloud = share_cloud(&selection.fields).unwrap();
        let account = format!("{}-ap", Uuid::new_v4());
        let src = crate::testutil::TempDir::new("share-src");
        let src_ini = src
            .path()
            .join(&account)
            .join("WindowsClient/GameUserSettings.ini");
        fs::create_dir_all(src_ini.parent().unwrap()).unwrap();
        let mut ini = String::from("[/Script/ShooterGame.ShooterGameUserSettings]\n");
        for &(raw, _group, _key) in VIDEO_FIELDS {
            let value = match raw {
                "ResolutionSizeX" => "1920",
                "ResolutionSizeY" => "1080",
                "FrameRateLimit" => "144.0",
                "PreferredFullscreenMode" => "1",
                "FullscreenMode" => "0",
                "bUseVSync" => "True",
                r if r.starts_with("sg.") => "4",
                _ => continue,
            };
            ini.push_str(&format!("{raw}={value}\n"));
        }
        fs::write(&src_ini, &ini).unwrap();
        let vsel = share_video_fields(src.path(), None).unwrap();
        assert_eq!(vsel.fields.len(), 12);
        for excluded in [
            "video.display.width",
            "video.display.height",
            "video.display.display_mode",
            "video.display.fullscreen_mode",
        ] {
            assert!(vsel.excluded.iter().any(|x| x == excluded), "{excluded}");
            assert!(!vsel.fields.contains_key(excluded.trim_start_matches("video.")));
        }
        let dst = crate::testutil::TempDir::new("share-dst");
        let acc = dst.path().join(&account);
        fs::create_dir_all(acc.join("Windows")).unwrap();
        fs::create_dir_all(acc.join("WindowsClient")).unwrap();
        fs::write(
            acc.join("Windows/RiotUserSettings.ini"),
            "[Settings]\nOtherKey=Keep\n",
        )
        .unwrap();
        let mut dst_ini = String::from("[/Script/ShooterGame.ShooterGameUserSettings]\n");
        for &(raw, _group, _key) in VIDEO_FIELDS {
            let value = match raw {
                "ResolutionSizeX" => "2560",
                "ResolutionSizeY" => "1440",
                "FrameRateLimit" => "60.0",
                "PreferredFullscreenMode" | "FullscreenMode" => "2",
                "bUseVSync" => "False",
                r if r.starts_with("sg.") => "1",
                _ => continue,
            };
            dst_ini.push_str(&format!("{raw}={value}\n"));
        }
        fs::write(acc.join("WindowsClient/GameUserSettings.ini"), &dst_ini).unwrap();
        patch_shared_local(dst.path(), &account, &cloud, &vsel.fields).unwrap();
        let local = fs::read_to_string(acc.join("Windows/RiotUserSettings.ini")).unwrap();
        assert!(local.contains("OtherKey=Keep"));
        let map: BTreeMap<String, String> = local
            .lines()
            .filter_map(|l| l.split_once('=').map(|(k, v)| (k.to_string(), v.to_string())))
            .collect();
        for f in FIELDS {
            let v = locate(&cloud, f).expect("campo no cloud do share");
            let expected = if let Some(b) = v.as_bool() {
                (if b { "True" } else { "False" }).to_string()
            } else if let Some(s) = v.as_str() {
                s.to_string()
            } else if v.is_i64() || v.is_u64() {
                v.to_string()
            } else if let Some(n) = v.as_f64() {
                format!("{n:.6}")
            } else {
                v.to_string()
            };
            assert_eq!(
                map.get(f.game).map(String::as_str),
                Some(expected.as_str()),
                "campo {} não aplicado localmente",
                f.game
            );
        }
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
    }

    #[test]
    fn test_helpers_expose_field_and_video_specs() {
        let specs = test_field_specs();
        assert_eq!(specs.len(), FIELDS.len());
        assert!(specs.iter().all(|(g, game, key, min, max)| {
            !g.is_empty() && !game.is_empty() && !key.is_empty() && *min <= *max
        }));
        let keys = test_video_keys();
        assert_eq!(keys.len(), VIDEO_FIELDS.len());
        assert_eq!(keys.len(), 16);
    }

    #[test]
    fn share_video_prefers_source_account_and_reports_ambiguity() {
        let dir = crate::testutil::TempDir::new("share-multi");
        let root = dir.path();
        let a = Uuid::new_v4().to_string();
        let b = Uuid::new_v4().to_string();
        let write = |subject: &str, fps: &str, vsync: &str| {
            let p = root.join(format!("{subject}-ap/WindowsClient/GameUserSettings.ini"));
            fs::create_dir_all(p.parent().unwrap()).unwrap();
            fs::write(
                &p,
                format!("[/Script/Engine.GameUserSettings]\nFrameRateLimit={fps}\nbUseVSync={vsync}\n"),
            )
            .unwrap();
        };
        write(&a, "240.0", "True");
        write(&b, "60.0", "False");
        fs::create_dir_all(root.join("WindowsClient")).unwrap();
        fs::write(
            root.join("WindowsClient/GameUserSettings.ini"),
            b"[/Script/Engine.GameUserSettings]\nFrameRateLimit=120.0\nbUseVSync=False\n",
        )
        .unwrap();
        // Conta de origem conhecida: usa o INI daquela conta, não o global.
        let sel_a = share_video_fields(root, Some(&a)).unwrap();
        assert_eq!(sel_a.fields.get("display.fps_limit"), Some(&json!(240.0)));
        assert_eq!(sel_a.fields.get("display.vsync"), Some(&json!(true)));
        assert!(!sel_a.excluded.iter().any(|x| x == "video.account_ambiguous"));
        let sel_b = share_video_fields(root, Some(&b)).unwrap();
        assert_eq!(sel_b.fields.get("display.fps_limit"), Some(&json!(60.0)));
        // Sem conta identificável: não silencia a ambiguidade.
        let sel_none = share_video_fields(root, None).unwrap();
        assert!(sel_none.excluded.iter().any(|x| x == "video.account_ambiguous"));
        assert_eq!(sel_none.fields.get("display.fps_limit"), Some(&json!(120.0)));
    }
}
