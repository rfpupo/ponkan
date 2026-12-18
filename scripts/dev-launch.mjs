#!/usr/bin/env node
// Inicia o aplicativo em desenvolvimento no ambiente escolhido:
//   node scripts/dev-launch.mjs sandbox  (padrão) → Dev Sandbox isolado
//   node scripts/dev-launch.mjs live             → Dev Live (real, deliberado)
//
// O ambiente é definido SOMENTE por variável de ambiente do processo
// (PONKAN_ENV=live). Nunca por arquivo importado, link ou dado externo.
// Em builds de produção essa variável é ignorada pelo backend Rust.
import { spawn } from "node:child_process";
import { existsSync } from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const mode = (process.argv[2] || "sandbox").toLowerCase();
if (mode !== "sandbox" && mode !== "live") {
  console.error("Uso: node scripts/dev-launch.mjs <sandbox|live>");
  process.exit(2);
}

const env = { ...process.env };
// Limpa overrides/opções que poderiam tornar o ambiente ambíguo.
for (const key of [
  "PONKAN_ENV",
  "PONKAN_DEV_ALLOW_NETWORK",
  "PONKAN_DATA_ROOT",
  "PONKAN_CONFIG_ROOT",
  "PONKAN_LOCKS_ROOT",
  "PONKAN_SANDBOX_STATE",
]) {
  delete env[key];
}
if (mode === "live") env.PONKAN_ENV = "live";

if (mode === "live") {
  console.log(
    "[ponkan] Ambiente: DEV LIVE — usa sessão Riot real e configuração REAL do VALORANT " +
      "(dados próprios do app seguem em PonkanDevData). Ativação deliberada; " +
      "o lock de operação é compartilhado com o app publicado.",
  );
} else {
  console.log(
    "[ponkan] Ambiente: DEV SANDBOX — dados em PonkanDevData, Config e Riot simuladas; " +
      "nenhum dado real do VALORANT/Riot é acessado.",
  );
}

const npm = process.platform === "win32" ? "npm.cmd" : "npm";
const child = spawn(npm, ["run", "desktop:dev"], {
  cwd: root,
  env,
  stdio: "inherit",
  shell: process.platform === "win32",
});
child.on("exit", (code) => process.exit(code ?? 0));
child.on("error", (error) => {
  console.error(`[ponkan] Falha ao iniciar: ${error.message}`);
  process.exit(1);
});

// Ajuda: garante que o script não seja confundido com verificação de ambiente.
void existsSync;
