//! Ambiente de execução do aplicativo.
//!
//! - `Production`: build pública/instalador. Sempre estável e sem ferramentas de teste.
//! - `Sandbox`: build de desenvolvimento (padrão). Configuração local, nuvem Riot e
//!   bloqueios são simulados dentro de `PonkanDevData`; nunca toca dados reais.
//! - `Live`: build de desenvolvimento com ativação DELIBERADA (`PONKAN_ENV=live`,
//!   exposta pelo script `npm run desktop:live`). Usa a configuração real do jogo e
//!   a sessão Riot real, mantendo separados os dados próprios do aplicativo
//!   (`PonkanDevData`) e compartilhando o lock de operação com a versão publicada.
//!
//! O ambiente é decidido apenas pelo processo (variável de ambiente lida no início);
//! nunca por arquivos importados, links ou dados externos. Uma build de produção
//! ignora completamente `PONKAN_ENV` e qualquer override de caminho.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Environment {
    Production,
    Sandbox,
    Live,
}

/// Regra pura (testável sem alterar o processo).
pub fn resolve(debug_build: bool, env_value: Option<&str>) -> Environment {
    if !debug_build {
        return Environment::Production;
    }
    match env_value {
        Some("live") => Environment::Live,
        _ => Environment::Sandbox,
    }
}

pub fn current() -> Environment {
    if !cfg!(debug_assertions) {
        return Environment::Production;
    }
    resolve(true, std::env::var("PONKAN_ENV").ok().as_deref())
}

pub fn is_sandbox() -> bool {
    current() == Environment::Sandbox
}

pub fn is_live() -> bool {
    current() == Environment::Live
}

/// Identificador estável exposto à interface (`dev_environment`).
pub fn name() -> &'static str {
    match current() {
        Environment::Production => "production",
        Environment::Sandbox => "sandbox",
        Environment::Live => "live",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn production_never_switches_environment() {
        assert_eq!(resolve(false, None), Environment::Production);
        assert_eq!(resolve(false, Some("live")), Environment::Production);
        assert_eq!(resolve(false, Some("sandbox")), Environment::Production);
    }

    #[test]
    fn debug_defaults_to_sandbox_and_requires_exact_live_value() {
        assert_eq!(resolve(true, None), Environment::Sandbox);
        assert_eq!(resolve(true, Some("")), Environment::Sandbox);
        assert_eq!(resolve(true, Some("LIVE")), Environment::Sandbox);
        assert_eq!(resolve(true, Some("sandbox")), Environment::Sandbox);
        assert_eq!(resolve(true, Some("live")), Environment::Live);
    }
}
