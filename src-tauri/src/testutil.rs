//! Utilitários compartilhados pelos testes automatizados.
//!
//! Os diretórios temporários ficam sob `src-tauri/target/test-scratch`
//! (ignorado pelo Git) e são removidos ao final de cada teste. Nenhum teste
//! toca `%LOCALAPPDATA%`, a configuração real do VALORANT ou a conta Riot.
use std::path::{Path, PathBuf};

pub(crate) struct TempDir(PathBuf);

impl TempDir {
    pub(crate) fn new(tag: &str) -> Self {
        let base = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("target")
            .join("test-scratch");
        let path = base.join(format!("{tag}-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&path).expect("criar diretório temporário de teste");
        Self(path)
    }

    pub(crate) fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Alias usado por parte dos testes; mesmo diretório temporário isolado.
pub(crate) type TempRoot = TempDir;

/// Serializa testes que alteram variáveis de ambiente do processo (lab e
/// validações reais). Evita que um teste Sandbox rode com PONKAN_ENV=live de
/// outro teste e alcance Config/nuvem reais.
pub(crate) static ENV_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());
