use crate::profiles::{copy_tree, file_map};
use std::{
    collections::BTreeSet,
    fs,
    path::{Path, PathBuf},
};
type R<T> = Result<T, String>;
fn error(e: impl std::fmt::Display) -> String {
    e.to_string()
}
fn account_dirs(root: &Path) -> R<Vec<String>> {
    let mut v = vec![];
    for e in fs::read_dir(root).map_err(error)? {
        let e = e.map_err(error)?;
        if e.file_type().map_err(error)?.is_symlink() {
            return Err("Link simbólico em configurações".into());
        }
        let n = e.file_name().to_string_lossy().to_string();
        if e.path().is_dir()
            && n.get(..36)
                .is_some_and(|s| uuid::Uuid::parse_str(s).is_ok())
            && (n.len() == 36 || n.as_bytes().get(36) == Some(&b'-'))
        {
            v.push(n);
        }
    }
    Ok(v)
}
/// Seleciona o diretório de conta. Na origem, um subject conhecido (PUUID)
/// identifica a conta mesmo com várias contas capturadas (F04); sem subject,
/// só é seguro quando há exatamente uma conta. No destino, o subject da
/// sessão atual é obrigatório e nunca se presume a conta.
fn select_account(root: &Path, subject: &str, source: bool) -> R<String> {
    let all = account_dirs(root)?;
    let matches: Vec<_> = all
        .iter()
        .filter(|s| {
            s.get(..36)
                .is_some_and(|id| id.eq_ignore_ascii_case(subject))
        })
        .collect();
    if source {
        if matches.len() == 1 {
            return Ok(matches[0].clone());
        }
        if all.len() == 1 {
            return Ok(all[0].clone());
        }
        return Err("Não foi possível identificar a conta de origem no perfil".into());
    }
    if matches.len() == 1 {
        return Ok(matches[0].clone());
    }
    Err("Abra o VALORANT nesta conta ao menos uma vez e feche-o antes de carregar o perfil importado".into())
}
fn protected(key: &str) -> bool {
    let k = key.trim().trim_start_matches('+').to_ascii_lowercase();
    [
        "monitor",
        "device",
        "hardware",
        "benchmark",
        "windowpos",
        "lastrecommended",
        "adapter",
        "machine",
        "account",
        "puuid",
        "token",
        "password",
        "credential",
        "secret",
        "authorization",
        "hasever",
        "hasseen",
        "hasaccepted",
        "lastaccepted",
        "lastseen",
        "lastpatchstory",
        "contextawaremodulecomplete",
        "hasshown",
        "lastknownuser",
        // Estado de confirmação de vídeo é específico da máquina destino;
        // é coordenado a partir dos valores efetivos, não copiado da origem.
        "lastconfirmed",
        "lastuserconfirmed",
        "letterbox",
    ]
    .iter()
    .any(|p| k.contains(p))
}
/// Compara dois INIs pelo efeito prático do merge: ignora ordem, terminadores
/// de linha, comentários e chaves protegidas (hardware/identidade/confirmados,
/// que vêm da máquina destino); exige que toda chave não protegida definida no
/// perfil exista no destino com o mesmo valor (chaves extras do destino são
/// permitidas, como no próprio `ini_merge`).
pub(crate) fn ini_semantic_matches(profile: &str, live: &str) -> bool {
    fn collect(text: &str) -> std::collections::BTreeMap<(String, String), String> {
        let mut section = String::new();
        let mut map = std::collections::BTreeMap::new();
        for line in text.lines() {
            let l = line.trim();
            if l.is_empty() || l.starts_with(';') || l.starts_with('#') {
                continue;
            }
            if l.starts_with('[') {
                section = l.to_string();
                continue;
            }
            if let Some((k, v)) = l.split_once('=') {
                let key = k.trim();
                if protected(key) {
                    continue;
                }
                map.insert(
                    (section.clone(), key.to_ascii_lowercase()),
                    v.trim().to_string(),
                );
            }
        }
        map
    }
    let expected = collect(profile);
    let actual = collect(live);
    expected.iter().all(|(k, v)| actual.get(k) == Some(v))
}
fn ini_merge(source: &str, target: &str) -> String {
    // Chaves presentes na origem (por seção): o que a origem efetivamente define.
    let mut source_keys = BTreeSet::new();
    let mut section = String::new();
    for line in source.lines() {
        if line.starts_with('[') {
            section = line.to_owned();
        } else if let Some((k, _)) = line.split_once('=') {
            source_keys.insert(format!("{section}\u{0}{}", k.trim().to_ascii_lowercase()));
        }
    }
    // Linhas do destino a preservar: protegidas (hardware/identidade) OU
    // desconhecidas pela origem. Evita perda silenciosa de campos do destino.
    let mut keep = std::collections::BTreeMap::<String, Vec<String>>::new();
    section.clear();
    for line in target.lines() {
        if line.starts_with('[') {
            section = line.to_owned();
        } else if let Some((k, _)) = line.split_once('=') {
            let key = format!("{section}\u{0}{}", k.trim().to_ascii_lowercase());
            if protected(k) || !source_keys.contains(&key) {
                keep.entry(section.clone()).or_default().push(line.to_owned());
            }
        }
    }
    let mut output = String::new();
    let mut seen = BTreeSet::new();
    section.clear();
    let flush = |out: &mut String, sec: &str, seen: &mut BTreeSet<String>| {
        if seen.insert(sec.to_owned()) {
            if let Some(lines) = keep.get(sec) {
                for l in lines {
                    out.push_str(l);
                    out.push_str("\r\n");
                }
            }
        }
    };
    for line in source.lines() {
        if line.starts_with('[') {
            flush(&mut output, &section, &mut seen);
            section = line.to_owned();
        }
        // Campos protegidos vêm do destino (flush); a origem não os sobrescreve.
        if line.split_once('=').is_some_and(|(k, _)| protected(k)) {
            continue;
        }
        output.push_str(line);
        output.push_str("\r\n");
    }
    flush(&mut output, &section, &mut seen);
    for sec in keep.keys() {
        if !seen.contains(sec) {
            output.push_str("\r\n");
            output.push_str(sec);
            output.push_str("\r\n");
            flush(&mut output, sec, &mut seen);
        }
    }
    output
}
/// Coordena os campos de confirmação de vídeo com os valores efetivos mesclados
/// (F09/N1): LastUserConfirmedResolution* e LastConfirmedFullscreenMode passam
/// a refletir a resolução/modo que serão realmente usados, evitando que o motor
/// reverta para um modo confirmado antigo. Só reescreve chaves já presentes.
fn coordinate_video(text: &str) -> String {
    let get = |key: &str| -> Option<String> {
        text.lines().find_map(|l| {
            l.split_once('=')
                .and_then(|(k, v)| (k.trim() == key).then(|| v.trim().to_string()))
        })
    };
    let rx = get("ResolutionSizeX");
    let ry = get("ResolutionSizeY");
    let mode = get("FullscreenMode").or_else(|| get("PreferredFullscreenMode"));
    if rx.is_none() && ry.is_none() && mode.is_none() {
        return text.to_string();
    }
    // Preserva exatamente os terminadores de linha originais (CRLF/LF): a
    // coordenação não pode alterar bytes além dos valores confirmados, senão
    // um perfil recém-aplicado pareceria divergente do estado atual (matching).
    let mut out = String::with_capacity(text.len());
    for line in text.split_inclusive('\n') {
        let (body, ending) = split_ending(line);
        if let Some((k, _)) = body.split_once('=') {
            let replacement = match k.trim() {
                "LastUserConfirmedResolutionSizeX" => rx.clone(),
                "LastUserConfirmedResolutionSizeY" => ry.clone(),
                "LastConfirmedFullscreenMode" => mode.clone(),
                _ => None,
            };
            if let Some(v) = replacement {
                out.push_str(k);
                out.push('=');
                out.push_str(&v);
                out.push_str(ending);
                continue;
            }
        }
        out.push_str(body);
        out.push_str(ending);
    }
    out
}
#[derive(Clone, Debug, PartialEq, Eq)]
struct ActiveDisplay {
    name: String,
    device_id: String,
    primary: bool,
}

fn ini_setting(text: &str, key: &str) -> Option<String> {
    text.lines().find_map(|line| {
        line.split_once('=').and_then(|(k, v)| {
            (k.trim().eq_ignore_ascii_case(key))
                .then(|| v.trim().to_string())
                .filter(|v| !v.is_empty())
        })
    })
}

fn display_matches(id: &str, display: &ActiveDisplay) -> bool {
    let id = id.trim();
    if id.is_empty() {
        return false;
    }
    if id.eq_ignore_ascii_case(&display.name) || id.eq_ignore_ascii_case(&display.device_id) {
        return true;
    }
    fn tail(s: &str) -> &str {
        s.rsplit(['\\', '/']).next().unwrap_or(s)
    }
    tail(id).eq_ignore_ascii_case(tail(&display.name))
}

/// Monitor efetivamente selecionado pelas configurações de destino: id
/// explícito quando presente (e resolvido em um dispositivo ativo), índice
/// quando conhecido, senão o primário. Nunca considera "qualquer monitor
/// ativo" — sem monitor identificável a validação é conservadora.
fn pick_display<'a>(text: &str, displays: &'a [ActiveDisplay]) -> Option<&'a ActiveDisplay> {
    for key in [
        "PreferredMonitorID",
        "DefaultMonitorDeviceID",
        "MonitorDeviceName",
        "MonitorID",
        "DefaultMonitorDeviceName",
    ] {
        if let Some(id) = ini_setting(text, key) {
            if let Some(d) = displays.iter().find(|d| display_matches(&id, d)) {
                return Some(d);
            }
            if displays.len() == 1 {
                return Some(&displays[0]);
            }
            return None;
        }
    }
    for key in ["DefaultMonitorIndex", "PreferredMonitorIndex"] {
        if let Some(v) = ini_setting(text, key) {
            if let Ok(index) = v.parse::<usize>() {
                if let Some(d) = displays.get(index) {
                    return Some(d);
                }
            }
            if displays.len() == 1 {
                return Some(&displays[0]);
            }
            return None;
        }
    }
    displays
        .iter()
        .find(|d| d.primary)
        .or_else(|| (displays.len() == 1).then(|| &displays[0]))
}

#[cfg(target_os = "windows")]
fn active_displays() -> Vec<ActiveDisplay> {
    use windows_sys::Win32::Graphics::Gdi::{EnumDisplayDevicesW, DISPLAY_DEVICEW};
    let mut out = Vec::new();
    unsafe {
        for i in 0..64u32 {
            let mut device: DISPLAY_DEVICEW = std::mem::zeroed();
            device.cb = std::mem::size_of::<DISPLAY_DEVICEW>() as u32;
            if EnumDisplayDevicesW(std::ptr::null(), i, &mut device, 0) == 0 {
                break;
            }
            // DISPLAY_DEVICE_ACTIVE = 0x1; DISPLAY_DEVICE_PRIMARY_DEVICE = 0x4
            if device.StateFlags & 0x1 == 0 {
                continue;
            }
            let text = |buf: &[u16]| {
                let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
                String::from_utf16_lossy(&buf[..len])
            };
            out.push(ActiveDisplay {
                name: text(&device.DeviceName),
                device_id: text(&device.DeviceID),
                primary: device.StateFlags & 0x4 != 0,
            });
        }
    }
    out
}

#[cfg(target_os = "windows")]
unsafe fn mode_supported(name: *const u16, w: u32, h: u32, freq: Option<u32>) -> bool {
    use windows_sys::Win32::Graphics::Gdi::{EnumDisplaySettingsW, DEVMODEW};
    for i in 0..4096u32 {
        let mut mode: DEVMODEW = std::mem::zeroed();
        mode.dmSize = std::mem::size_of::<DEVMODEW>() as u16;
        if EnumDisplaySettingsW(name, i, &mut mode) == 0 {
            break;
        }
        if mode.dmPelsWidth == w && mode.dmPelsHeight == h {
            match freq {
                Some(f) if f > 0 => {
                    let mf = mode.dmDisplayFrequency;
                    // 0/1 = frequência não reportada pelo modo; aceita resolução.
                    if mf == f || mf <= 1 {
                        return true;
                    }
                }
                _ => return true,
            }
        }
    }
    false
}

#[cfg(target_os = "windows")]
fn monitor_mode_supported(display: &ActiveDisplay, w: u32, h: u32, freq: Option<u32>) -> bool {
    let wide: Vec<u16> = display
        .name
        .encode_utf16()
        .chain(std::iter::once(0))
        .collect();
    unsafe { mode_supported(wide.as_ptr(), w, h, freq) }
}

/// Verifica resolução/frequência no monitor selecionado (capacidade do
/// adaptador; gravação/leitura do INI não confirma o modo dentro do jogo).
#[cfg(target_os = "windows")]
fn display_resolution_supported(text: &str, w: u32, h: u32, freq: Option<u32>) -> bool {
    let displays = active_displays();
    if displays.is_empty() {
        return unsafe { mode_supported(std::ptr::null(), w, h, freq) };
    }
    pick_display(text, &displays).is_some_and(|d| monitor_mode_supported(d, w, h, freq))
}
#[cfg(not(target_os = "windows"))]
fn display_resolution_supported(_text: &str, _w: u32, _h: u32, _freq: Option<u32>) -> bool {
    false
}
fn dimensions(s: &str) -> Option<(u32, u32)> {
    let mut w = None;
    let mut h = None;
    for line in s.lines() {
        if let Some((k, v)) = line.split_once('=') {
            if k.trim() == "ResolutionSizeX" {
                w = v.trim().parse().ok()
            }
            if k.trim() == "ResolutionSizeY" {
                h = v.trim().parse().ok()
            }
        }
    }
    Some((w?, h?))
}
fn refresh_rate(s: &str) -> Option<u32> {
    s.lines().find_map(|l| {
        l.split_once('=')
            .and_then(|(k, v)| (k.trim() == "PreferredRefreshRate").then(|| v.trim().parse().ok()))
            .flatten()
    })
}
fn split_ending(line: &str) -> (&str, &str) {
    if let Some(body) = line.strip_suffix("\r\n") {
        (body, "\r\n")
    } else if let Some(body) = line.strip_suffix('\n') {
        (body, "\n")
    } else {
        (line, "")
    }
}
fn strip_source_display(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for line in text.split_inclusive('\n') {
        let (body, ending) = split_ending(line);
        if let Some((k, _)) = body.split_once('=') {
            if matches!(
                k.trim(),
                "ResolutionSizeX" | "ResolutionSizeY" | "PreferredRefreshRate"
            ) {
                continue;
            }
        }
        out.push_str(body);
        out.push_str(ending);
    }
    out
}
/// check: None = sem validação de hardware; Some(true) = modo suportado no
/// monitor selecionado; Some(false) = incompatível → preserva resolução e
/// frequência do destino (quando existirem), em vez de aplicar um modo que o
/// monitor de destino não oferece. É validação de capacidade: não confirma o
/// modo dentro do jogo.
fn merge_video_text(source: &str, target: &str, check: Option<bool>) -> R<String> {
    let mut src = source.to_string();
    if check == Some(false) {
        let (w, h) = dimensions(source).ok_or("Resolução da origem inválida")?;
        if dimensions(target).is_none() {
            return Err(format!(
                "Resolução não suportada pelo monitor selecionado: {w}x{h}"
            ));
        }
        src = strip_source_display(&src);
    }
    Ok(coordinate_video(&ini_merge(&src, target)))
}
fn merge_ini_file(source: &Path, target: &Path, check_display: bool) -> R<()> {
    if let Some(p) = target.parent() {
        fs::create_dir_all(p).map_err(error)?;
    }
    let s = fs::read_to_string(source).map_err(error)?;
    let t = if target.exists() {
        fs::read_to_string(target).map_err(error)?
    } else {
        String::new()
    };
    let is_video = source.file_name().and_then(|n| n.to_str()) == Some("GameUserSettings.ini");
    let merged = if is_video {
        let check = if check_display && dimensions(&s).is_some() {
            let (w, h) = dimensions(&s).unwrap();
            Some(display_resolution_supported(&t, w, h, refresh_rate(&s)))
        } else {
            None
        };
        merge_video_text(&s, &t, check)?
    } else {
        ini_merge(&s, &t)
    };
    fs::write(target, merged).map_err(error)?;
    Ok(())
}
fn transfer(source: &Path, target: &Path, check_display: bool) -> R<()> {
    if !source.is_file() {
        return Ok(());
    }
    if source
        .extension()
        .and_then(|x| x.to_str())
        .is_some_and(|x| x.eq_ignore_ascii_case("ini"))
    {
        merge_ini_file(source, target, check_display)
    } else {
        if let Some(p) = target.parent() {
            fs::create_dir_all(p).map_err(error)?;
        }
        fs::copy(source, target).map_err(error)?;
        Ok(())
    }
}
fn read_ini_tree(root: &Path) -> std::collections::BTreeMap<PathBuf, String> {
    let mut out = std::collections::BTreeMap::new();
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        let Ok(entries) = fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let Ok(kind) = entry.file_type() else {
                continue;
            };
            let path = entry.path();
            if kind.is_dir() {
                stack.push(path);
                continue;
            }
            if !kind.is_file()
                || !path
                    .extension()
                    .and_then(|x| x.to_str())
                    .is_some_and(|x| x.eq_ignore_ascii_case("ini"))
            {
                continue;
            }
            if fs::metadata(&path).map(|m| m.len() <= 1024 * 1024).unwrap_or(false) {
                if let Ok(text) = fs::read_to_string(&path) {
                    if let Ok(rel) = path.strip_prefix(root) {
                        out.insert(rel.to_path_buf(), text);
                    }
                }
            }
        }
    }
    out
}
pub struct Plan {
    target: PathBuf,
    stage: PathBuf,
    original: PathBuf,
    before: std::collections::BTreeMap<PathBuf, (u64, String)>,
    expected: std::collections::BTreeMap<PathBuf, (u64, String)>,
    full_restore: bool,
}
impl Drop for Plan {
    fn drop(&mut self) {
        if self.stage.exists() {
            let _ = fs::remove_dir_all(&self.stage);
        }
    }
}
/// Decisão única de restauração integral (mesma conta) versus transferência
/// portátil mesclada (outra conta ou origem desconhecida). Compartilhada entre
/// `prepare_native`, `apply_profile` e `apply_preview` para manter local,
/// nuvem e preview coerentes.
pub(crate) fn native_full_restore(
    source: &Path,
    subject: &str,
    source_subject: Option<&str>,
) -> bool {
    match (
        select_account(source, source_subject.unwrap_or(""), true).ok(),
        source_subject,
    ) {
        (Some(name), Some(s)) => {
            s.eq_ignore_ascii_case(subject)
                && name
                    .get(..36)
                    .is_some_and(|id| id.eq_ignore_ascii_case(subject))
        }
        (Some(name), None) => name
            .get(..36)
            .is_some_and(|id| id.eq_ignore_ascii_case(subject)),
        _ => false,
    }
}
impl Plan {
    pub(crate) fn full_restore(&self) -> bool {
        self.full_restore
    }
    /// Nomes (relativos à pasta pai de Config) do stage e do original, para o
    /// journal de recuperação poder reconciliar uma interrupção entre renames.
    pub(crate) fn dir_names(&self) -> (String, String) {
        (
            self.stage.file_name().unwrap().to_string_lossy().into_owned(),
            self.original.file_name().unwrap().to_string_lossy().into_owned(),
        )
    }
    /// Aplicação de um perfil NATIVO. Quando a conta de origem é a mesma da
    /// sessão atual, restaura integralmente o backup daquela conta (subárvore
    /// da conta + arquivos globais de vídeo), preservando as demais contas e o
    /// estado da máquina não coberto pelo backup. Entre contas diferentes (ou
    /// origem desconhecida), usa a transferência portátil mesclada — nunca
    /// substitui a árvore inteira (F01).
    pub fn prepare_native(
        source: &Path,
        target: &Path,
        subject: &str,
        source_subject: Option<&str>,
    ) -> R<Self> {
        uuid::Uuid::parse_str(subject).map_err(error)?;
        let same_account = native_full_restore(source, subject, source_subject);
        if !same_account {
            return Self::prepare_inner(source, target, subject, source_subject, true);
        }
        let src_account = select_account(source, source_subject.unwrap_or(""), true)?;
        let dst_account = select_account(target, subject, false)?;
        let parent = target.parent().ok_or("Caminho inválido")?;
        let id = uuid::Uuid::new_v4();
        let mut plan = Self {
            target: target.into(),
            stage: parent.join(format!("Config-stage-{id}")),
            original: parent.join(format!("Config-old-{id}")),
            before: file_map(target)?,
            expected: Default::default(),
            full_restore: true,
        };
        // Base = estado atual do destino (preserva outras contas e caches).
        copy_tree(target, &plan.stage)?;
        // Restaura apenas a subárvore da conta de origem, mesclando INIs com o
        // estado atual do destino (hardware/monitor/confirmados preservados) e
        // validando vídeo no monitor selecionado, como na transferência.
        let src_dir = source.join(&src_account);
        let dst_dir = plan.stage.join(&dst_account);
        let existing = read_ini_tree(&dst_dir);
        if dst_dir.exists() {
            fs::remove_dir_all(&dst_dir).map_err(error)?;
        }
        fs::create_dir_all(&dst_dir).map_err(error)?;
        for entry in walkdir::WalkDir::new(&src_dir) {
            let entry = entry.map_err(error)?;
            if entry.file_type().is_symlink() {
                return Err("Link simbólico em configurações".into());
            }
            if !entry.file_type().is_file() {
                continue;
            }
            let rel = entry.path().strip_prefix(&src_dir).map_err(error)?;
            let target_file = dst_dir.join(rel);
            if let Some(p) = target_file.parent() {
                fs::create_dir_all(p).map_err(error)?;
            }
            let is_ini = rel
                .extension()
                .and_then(|x| x.to_str())
                .is_some_and(|x| x.eq_ignore_ascii_case("ini"));
            if is_ini {
                let s = fs::read_to_string(entry.path()).map_err(error)?;
                let t = existing.get(rel).cloned().unwrap_or_default();
                let is_video =
                    rel.file_name().and_then(|n| n.to_str()) == Some("GameUserSettings.ini");
                let merged = if is_video {
                    let check = dimensions(&s).map(|(w, h)| {
                        display_resolution_supported(&t, w, h, refresh_rate(&s))
                    });
                    merge_video_text(&s, &t, check)?
                } else {
                    ini_merge(&s, &t)
                };
                fs::write(&target_file, merged).map_err(error)?;
            } else {
                fs::copy(entry.path(), &target_file).map_err(error)?;
            }
        }
        // Restaura os arquivos globais de vídeo/engine do backup com a mesma
        // proteção de hardware e validação de display.
        let src_global = source.join("WindowsClient");
        let dst_global = plan.stage.join("WindowsClient");
        if src_global.is_dir() {
            fs::create_dir_all(&dst_global).map_err(error)?;
            for entry in walkdir::WalkDir::new(&src_global) {
                let entry = entry.map_err(error)?;
                if entry.file_type().is_symlink() {
                    return Err("Link simbólico em configurações".into());
                }
                if !entry.file_type().is_file() {
                    continue;
                }
                let rel = entry.path().strip_prefix(&src_global).map_err(error)?;
                let target_file = dst_global.join(rel);
                let is_ini = rel
                    .extension()
                    .and_then(|x| x.to_str())
                    .is_some_and(|x| x.eq_ignore_ascii_case("ini"));
                if is_ini {
                    merge_ini_file(entry.path(), &target_file, true)?;
                } else {
                    if let Some(p) = target_file.parent() {
                        fs::create_dir_all(p).map_err(error)?;
                    }
                    fs::copy(entry.path(), &target_file).map_err(error)?;
                }
            }
        }
        plan.expected = file_map(&plan.stage)?;
        Ok(plan)
    }
    pub(crate) fn maps(
        &self,
    ) -> (
        &crate::apply_recovery::FileMap,
        &crate::apply_recovery::FileMap,
    ) {
        (&self.before, &self.expected)
    }
    pub(crate) fn verify_before(&self) -> R<()> {
        if file_map(&self.target)? != self.before || file_map(&self.stage)? != self.expected {
            return Err("As configurações locais mudaram durante a operação".into());
        }
        Ok(())
    }
    pub(crate) fn verify_after(&self) -> R<()> {
        if file_map(&self.target)? != self.expected {
            return Err("Falha na verificação das configurações locais".into());
        }
        Ok(())
    }
    pub fn prepare(source: &Path, target: &Path, subject: &str) -> R<Self> {
        Self::prepare_inner(source, target, subject, None, true)
    }
    fn prepare_inner(
        source: &Path,
        target: &Path,
        subject: &str,
        source_subject: Option<&str>,
        check_display: bool,
    ) -> R<Self> {
        uuid::Uuid::parse_str(subject).map_err(error)?;
        let src = select_account(source, source_subject.unwrap_or(subject), true)?;
        let dst = select_account(target, subject, false)?;
        let parent = target.parent().ok_or("Caminho inválido")?;
        let id = uuid::Uuid::new_v4();
        let mut plan = Self {
            target: target.into(),
            stage: parent.join(format!("Config-stage-{id}")),
            original: parent.join(format!("Config-old-{id}")),
            before: file_map(target)?,
            expected: Default::default(),
            full_restore: false,
        };
        copy_tree(target, &plan.stage)?;
        // Copy the known game settings files, not arbitrary foreign machine files.
        let mut count = 0;
        for rel in [
            "WindowsClient/GameUserSettings.ini",
            "WindowsClient/BackupKeybinds.json",
            "Windows/RiotUserSettings.ini",
        ] {
            let from = source.join(&src).join(rel);
            if from.is_file() {
                transfer(&from, &plan.stage.join(&dst).join(rel), check_display)?;
                count += 1;
            }
        }
        for rel in [
            "WindowsClient/GameUserSettings.ini",
            "WindowsClient/Engine.ini",
        ] {
            let from = source.join(rel);
            if from.is_file() {
                transfer(&from, &plan.stage.join(rel), check_display)?;
                count += 1;
            }
        }
        if count == 0 {
            return Err("Nenhuma configuração local portátil encontrada".into());
        }
        plan.expected = file_map(&plan.stage)?;
        Ok(plan)
    }

    pub fn prepare_shared(
        target: &Path,
        subject: &str,
        cloud: &serde_json::Value,
        video: &std::collections::BTreeMap<String, serde_json::Value>,
    ) -> R<Self> {
        uuid::Uuid::parse_str(subject).map_err(error)?;
        let dst = select_account(target, subject, false)?;
        let parent = target.parent().ok_or("Pasta de configuração inválida")?;
        let id = uuid::Uuid::new_v4();
        let mut plan = Self {
            target: target.into(),
            stage: parent.join(format!("Config-stage-{id}")),
            original: parent.join(format!("Config-old-{id}")),
            before: file_map(target)?,
            expected: Default::default(),
            full_restore: false,
        };
        copy_tree(target, &plan.stage)?;
        crate::portable::patch_shared_local(&plan.stage, &dst, cloud, video)?;
        plan.expected = file_map(&plan.stage)?;
        Ok(plan)
    }
    pub fn commit(&self) -> R<()> {
        self.verify_before()?;
        fs::rename(&self.target, &self.original).map_err(error)?;
        if let Err(e) = fs::rename(&self.stage, &self.target) {
            if matches!(fs::symlink_metadata(&self.target), Err(ref err) if err.kind() == std::io::ErrorKind::NotFound)
                && file_map(&self.original).ok().as_ref() == Some(&self.before)
            {
                fs::rename(&self.original, &self.target).map_err(error)?;
            }
            return Err(error(e));
        }
        if self.verify_after().is_err() {
            self.rollback()?;
            return Err("Falha na verificação das configurações locais".into());
        }
        Ok(())
    }
    pub fn rollback(&self) -> R<()> {
        const CONFLICT: &str =
            "Configurações ou backup alterados; dados preservados para recuperação";
        match fs::symlink_metadata(&self.original) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
            Err(e) => return Err(error(e)),
            Ok(_) => {}
        }
        if file_map(&self.original)? != self.before || file_map(&self.target)? != self.expected {
            return Err(CONFLICT.into());
        }
        // Do not reuse the staging directory: Drop could delete displaced data.
        let displaced = self
            .target
            .parent()
            .ok_or(CONFLICT)?
            .join(format!("Config-rollback-{}", uuid::Uuid::new_v4()));
        fs::rename(&self.target, &displaced).map_err(error)?;
        let restore_displaced = || {
            if matches!(fs::symlink_metadata(&self.target), Err(ref e) if e.kind() == std::io::ErrorKind::NotFound)
            {
                let _ = fs::rename(&displaced, &self.target);
            }
        };
        if file_map(&displaced).ok().as_ref() != Some(&self.expected)
            || file_map(&self.original).ok().as_ref() != Some(&self.before)
        {
            restore_displaced();
            return Err(CONFLICT.into());
        }
        if let Err(e) = fs::rename(&self.original, &self.target) {
            restore_displaced();
            return Err(error(e));
        }
        if file_map(&self.target)? != self.before {
            return Err(CONFLICT.into());
        }
        if file_map(&displaced).ok().as_ref() == Some(&self.expected) {
            let _ = fs::remove_dir_all(&displaced);
        }
        Ok(())
    }
    pub fn finish(&self) {
        if file_map(&self.original).ok().as_ref() == Some(&self.before) {
            let _ = fs::remove_dir_all(&self.original);
        }
    }
}

#[cfg(test)]
mod tests {

    #[test]
    fn ini_semantic_matches_ignores_protected_order_and_eol() {
        let profile = "[S]\r\nMouseSensitivity=0.7\r\nLastUserConfirmedResolutionSizeX=1920\r\nPreferredMonitorID=MON-A\r\n";
        let live = "[S]\nPreferredMonitorID=MON-B\nMouseSensitivity=0.7\nLastUserConfirmedResolutionSizeX=2560\nExtraUnknown=1\n";
        assert!(ini_semantic_matches(profile, live));
        let different = "[S]\nPreferredMonitorID=MON-B\nMouseSensitivity=0.3\n";
        assert!(!ini_semantic_matches(profile, different));
    }

    use super::*;
    use crate::testutil::TempDir;
    use uuid::Uuid;

    fn account(root: &Path, subject: &str, sensitivity: &str) {
        let dir = root.join(format!("{subject}-ap"));
        fs::create_dir_all(dir.join("WindowsClient")).unwrap();
        fs::create_dir_all(dir.join("Windows")).unwrap();
        fs::write(
            dir.join("WindowsClient/GameUserSettings.ini"),
            format!("[/Script/ShooterGame.ShooterGameUserSettings]\r\nMouseSensitivity={sensitivity}\r\n"),
        )
        .unwrap();
        fs::write(
            dir.join("Windows/RiotUserSettings.ini"),
            b"[Settings]\r\nMouseSensitivity=0.5\r\n",
        )
        .unwrap();
    }
    fn global_video(root: &Path, res: &str) {
        fs::create_dir_all(root.join("WindowsClient")).unwrap();
        fs::write(
            root.join("WindowsClient/GameUserSettings.ini"),
            format!("[/Script/Engine.GameUserSettings]\r\nResolutionSizeX={res}\r\n"),
        )
        .unwrap();
    }

    #[test]
    fn native_same_account_restores_only_that_account() {
        let subject = Uuid::new_v4().to_string();
        let other = Uuid::new_v4().to_string();
        let source = TempDir::new("src");
        let target = TempDir::new("dst");
        account(source.path(), &subject, "0.7");
        account(source.path(), &other, "0.9");
        account(target.path(), &subject, "0.3");
        account(target.path(), &other, "0.4");
        let plan =
            Plan::prepare_native(source.path(), target.path(), &subject, Some(&subject)).unwrap();
        assert!(plan.full_restore());
        plan.commit().unwrap();
        // Conta de origem restaurada.
        let restored = fs::read_to_string(
            target.path().join(format!("{subject}-ap/WindowsClient/GameUserSettings.ini")),
        )
        .unwrap();
        assert!(restored.contains("MouseSensitivity=0.7"));
        // Outra conta preservada intacta (F01).
        let untouched = fs::read_to_string(
            target.path().join(format!("{other}-ap/WindowsClient/GameUserSettings.ini")),
        )
        .unwrap();
        assert!(untouched.contains("MouseSensitivity=0.4"));
        plan.finish();
    }

    #[test]
    fn native_cross_account_uses_merge_not_full_replace() {
        let source_subject = Uuid::new_v4().to_string();
        let target_subject = Uuid::new_v4().to_string();
        let source = TempDir::new("src");
        let target = TempDir::new("dst");
        account(source.path(), &source_subject, "0.7");
        account(target.path(), &target_subject, "0.3");
        // Máquina destino tem um campo protegido que deve sobreviver.
        let dst_ini = target
            .path()
            .join(format!("{target_subject}-ap/WindowsClient/GameUserSettings.ini"));
        fs::write(
            &dst_ini,
            b"[/Script/ShooterGame.ShooterGameUserSettings]\r\nMouseSensitivity=0.3\r\nPreferredMonitorID=MON-XYZ\r\n",
        )
        .unwrap();
        let plan = Plan::prepare_native(
            source.path(),
            target.path(),
            &target_subject,
            Some(&source_subject),
        )
        .unwrap();
        assert!(!plan.full_restore());
        plan.commit().unwrap();
        let merged = fs::read_to_string(&dst_ini).unwrap();
        assert!(merged.contains("MouseSensitivity=0.7"));
        assert!(merged.contains("PreferredMonitorID=MON-XYZ"));
        plan.finish();
    }

    #[test]
    fn coordinate_video_aligns_confirmed_fields() {
        let text = "[/Script/Engine.GameUserSettings]\r\nResolutionSizeX=1920\r\nResolutionSizeY=1080\r\nFullscreenMode=1\r\nLastUserConfirmedResolutionSizeX=1280\r\nLastUserConfirmedResolutionSizeY=720\r\nLastConfirmedFullscreenMode=0\r\n";
        let out = coordinate_video(text);
        assert!(out.contains("LastUserConfirmedResolutionSizeX=1920"));
        assert!(out.contains("LastUserConfirmedResolutionSizeY=1080"));
        assert!(out.contains("LastConfirmedFullscreenMode=1"));
    }

    #[test]
    fn ini_merge_preserves_destination_hardware_and_unknown() {
        let source = "[S]\r\nMouseSensitivity=0.7\r\n";
        let target = "[S]\r\nMouseSensitivity=0.3\r\nPreferredMonitorID=MON\r\nCustomUnknown=keep\r\n";
        let merged = ini_merge(source, target);
        assert!(merged.contains("MouseSensitivity=0.7"));
        assert!(merged.contains("PreferredMonitorID=MON"));
        assert!(merged.contains("CustomUnknown=keep"));
    }

    #[test]
    fn select_account_disambiguates_by_subject() {
        let a = Uuid::new_v4().to_string();
        let b = Uuid::new_v4().to_string();
        let root = TempDir::new("multi");
        account(root.path(), &a, "0.5");
        account(root.path(), &b, "0.6");
        assert_eq!(select_account(root.path(), &a, true).unwrap(), format!("{a}-ap"));
        assert_eq!(select_account(root.path(), &b, false).unwrap(), format!("{b}-ap"));
        assert!(select_account(root.path(), "", true).is_err());
    }

    #[test]
    fn legacy_native_single_account_restores_scoped() {
        let subject = Uuid::new_v4().to_string();
        let other = Uuid::new_v4().to_string();
        let source = TempDir::new("legacy-src");
        let target = TempDir::new("legacy-dst");
        // Perfil legado sem source_subject: origem tem apenas a conta relevante.
        account(source.path(), &subject, "0.8");
        account(target.path(), &subject, "0.2");
        account(target.path(), &other, "0.4");
        let plan = Plan::prepare_native(source.path(), target.path(), &subject, None).unwrap();
        plan.commit().unwrap();
        let restored = fs::read_to_string(
            target.path().join(format!("{subject}-ap/WindowsClient/GameUserSettings.ini")),
        )
        .unwrap();
        assert!(restored.contains("MouseSensitivity=0.8"));
        let untouched = fs::read_to_string(
            target.path().join(format!("{other}-ap/WindowsClient/GameUserSettings.ini")),
        )
        .unwrap();
        assert!(untouched.contains("MouseSensitivity=0.4"));
        plan.finish();
    }

    #[test]
    fn video_transfer_preserves_monitor_and_coordinates_confirmation() {
        let dir = TempDir::new("video-transfer");
        let src = dir.path().join("src/GameUserSettings.ini");
        let dst = dir.path().join("dst/GameUserSettings.ini");
        fs::create_dir_all(src.parent().unwrap()).unwrap();
        fs::create_dir_all(dst.parent().unwrap()).unwrap();
        fs::write(
            &src,
            b"[/Script/Engine.GameUserSettings]\r\nResolutionSizeX=1920\r\nResolutionSizeY=1080\r\nFullscreenMode=1\r\nMouseSensitivity=0.7\r\n",
        )
        .unwrap();
        fs::write(
            &dst,
            b"[/Script/Engine.GameUserSettings]\r\nResolutionSizeX=2560\r\nResolutionSizeY=1440\r\nPreferredMonitorID=MON-B\r\nCustomUnknown=keep\r\nLastUserConfirmedResolutionSizeX=2560\r\nLastUserConfirmedResolutionSizeY=1440\r\nLastConfirmedFullscreenMode=0\r\n",
        )
        .unwrap();
        // check_display=false: nao consulta o monitor real; merge preserva o destino protegido.
        transfer(&src, &dst, false).unwrap();
        let merged = fs::read_to_string(&dst).unwrap();
        assert!(merged.contains("PreferredMonitorID=MON-B"));
        assert!(merged.contains("CustomUnknown=keep"));
        assert!(merged.contains("MouseSensitivity=0.7"));
        // Confirmacao coordenada a partir dos valores efetivos transferidos (F05/F09).
        assert!(merged.contains("LastUserConfirmedResolutionSizeX=1920"));
        assert!(merged.contains("LastUserConfirmedResolutionSizeY=1080"));
        assert!(merged.contains("LastConfirmedFullscreenMode=1"));
    }

    #[test]
    fn pick_display_uses_selected_monitor_and_primary_fallback() {
        let displays = vec![
            ActiveDisplay {
                name: "\\\\.\\DISPLAY1".into(),
                device_id: "D1".into(),
                primary: false,
            },
            ActiveDisplay {
                name: "\\\\.\\DISPLAY2".into(),
                device_id: "D2".into(),
                primary: true,
            },
        ];
        let by_id = "[S]\r\nDefaultMonitorDeviceID=D1\r\n";
        assert_eq!(pick_display(by_id, &displays).unwrap().name, "\\\\.\\DISPLAY1");
        let by_index = "[S]\r\nDefaultMonitorIndex=1\r\n";
        assert_eq!(pick_display(by_index, &displays).unwrap().name, "\\\\.\\DISPLAY2");
        // Sem identificação explícita: primário.
        let bare = "[S]\r\nMouseSensitivity=1\r\n";
        assert_eq!(pick_display(bare, &displays).unwrap().name, "\\\\.\\DISPLAY2");
        // Id explícito que não resolve em nenhum monitor ativo com múltiplos
        // monitores: não escolhe "qualquer um".
        let unknown = "[S]\r\nPreferredMonitorID=MON-XYZ\r\n";
        assert!(pick_display(unknown, &displays).is_none());
    }

    #[test]
    fn unsupported_mode_preserves_destination_video_and_hardware() {
        let source = "[/Script/Engine.GameUserSettings]\r\nResolutionSizeX=3840\r\nResolutionSizeY=2160\r\nPreferredRefreshRate=144\r\nFullscreenMode=1\r\nMouseSensitivity=0.7\r\n";
        let target = "[/Script/Engine.GameUserSettings]\r\nResolutionSizeX=1920\r\nResolutionSizeY=1080\r\nPreferredRefreshRate=60\r\nFullscreenMode=2\r\nPreferredMonitorID=MON-B\r\nMouseSensitivity=0.3\r\nLastUserConfirmedResolutionSizeX=1920\r\nLastUserConfirmedResolutionSizeY=1080\r\nLastConfirmedFullscreenMode=2\r\n";
        let merged = merge_video_text(source, target, Some(false)).unwrap();
        assert!(merged.contains("ResolutionSizeX=1920"));
        assert!(merged.contains("ResolutionSizeY=1080"));
        assert!(merged.contains("PreferredRefreshRate=60"));
        assert!(merged.contains("PreferredMonitorID=MON-B"));
        assert!(merged.contains("MouseSensitivity=0.7"));
        assert!(merged.contains("LastUserConfirmedResolutionSizeX=1920"));
        assert!(merged.contains("LastConfirmedFullscreenMode=1"));
        // Sem resolução no destino para preservar, a incompatibilidade é erro.
        let empty_target = "[/Script/Engine.GameUserSettings]\r\nMouseSensitivity=0.3\r\n";
        assert_eq!(
            merge_video_text(source, empty_target, Some(false)),
            Err("Resolução não suportada pelo monitor selecionado: 3840x2160".into())
        );
    }

    #[test]
    fn supported_mode_applies_source_resolution() {
        let source =
            "[/Script/Engine.GameUserSettings]\r\nResolutionSizeX=2560\r\nResolutionSizeY=1440\r\n";
        let target =
            "[/Script/Engine.GameUserSettings]\r\nResolutionSizeX=1920\r\nResolutionSizeY=1080\r\n";
        let merged = merge_video_text(source, target, Some(true)).unwrap();
        assert!(merged.contains("ResolutionSizeX=2560"));
        assert!(merged.contains("ResolutionSizeY=1440"));
    }

    #[test]
    fn native_same_account_preserves_hardware_and_checks_selected_monitor() {
        let subject = Uuid::new_v4().to_string();
        let source = TempDir::new("src-hw");
        let target = TempDir::new("dst-hw");
        let src_acc = source.path().join(format!("{subject}-ap"));
        fs::create_dir_all(src_acc.join("WindowsClient")).unwrap();
        fs::write(
            src_acc.join("WindowsClient/GameUserSettings.ini"),
            b"[/Script/ShooterGame.ShooterGameUserSettings]\r\nResolutionSizeX=12345\r\nResolutionSizeY=6789\r\nPreferredMonitorID=SRC-MON\r\nMouseSensitivity=0.7\r\n",
        )
        .unwrap();
        fs::create_dir_all(source.path().join("WindowsClient")).unwrap();
        fs::write(
            source.path().join("WindowsClient/GameUserSettings.ini"),
            b"[/Script/ShooterGame.ShooterGameUserSettings]\r\nResolutionSizeX=12345\r\nResolutionSizeY=6789\r\nMouseSensitivity=0.8\r\n",
        )
        .unwrap();
        let dst_acc = target.path().join(format!("{subject}-ap"));
        fs::create_dir_all(dst_acc.join("WindowsClient")).unwrap();
        fs::write(
            dst_acc.join("WindowsClient/GameUserSettings.ini"),
            b"[/Script/ShooterGame.ShooterGameUserSettings]\r\nResolutionSizeX=1920\r\nResolutionSizeY=1080\r\nPreferredMonitorID=DST-MON\r\nMouseSensitivity=0.3\r\nLastUserConfirmedResolutionSizeX=1920\r\nLastUserConfirmedResolutionSizeY=1080\r\n",
        )
        .unwrap();
        fs::create_dir_all(target.path().join("WindowsClient")).unwrap();
        fs::write(
            target.path().join("WindowsClient/GameUserSettings.ini"),
            b"[/Script/ShooterGame.ShooterGameUserSettings]\r\nResolutionSizeX=1920\r\nResolutionSizeY=1080\r\nPreferredMonitorID=DST-GLOBAL\r\nMouseSensitivity=0.1\r\n",
        )
        .unwrap();
        let plan =
            Plan::prepare_native(source.path(), target.path(), &subject, Some(&subject)).unwrap();
        assert!(plan.full_restore());
        plan.commit().unwrap();
        let acc = fs::read_to_string(dst_acc.join("WindowsClient/GameUserSettings.ini")).unwrap();
        assert!(acc.contains("MouseSensitivity=0.7"));
        assert!(acc.contains("ResolutionSizeX=1920"));
        assert!(acc.contains("PreferredMonitorID=DST-MON"));
        assert!(acc.contains("LastUserConfirmedResolutionSizeX=1920"));
        assert!(!acc.contains("12345"));
        let global =
            fs::read_to_string(target.path().join("WindowsClient/GameUserSettings.ini")).unwrap();
        assert!(global.contains("MouseSensitivity=0.8"));
        assert!(global.contains("ResolutionSizeX=1920"));
        assert!(global.contains("PreferredMonitorID=DST-GLOBAL"));
        assert!(!global.contains("12345"));
    }
}
