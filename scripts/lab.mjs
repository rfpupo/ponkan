#!/usr/bin/env node
// Laboratório permanente de validação do pon//kan.
//
// Uso:
//   node scripts/lab.mjs fast            testes unitários + laboratório isolado
//   node scripts/lab.mjs sandbox         fluxos completos no Dev Sandbox
//   node scripts/lab.mjs integration     import/export/share/atualização/portabilidade
//   node scripts/lab.mjs matrix          matriz de cobertura de campos (cloud/vídeo)
//   node scripts/lab.mjs recovery        recuperação, rollback, keep_current, falhas
//   node scripts/lab.mjs compat          compatibilidade com a versão publicada
//   node scripts/lab.mjs real-external   validação real externa (somente leitura) — exige --allow-real
//   node scripts/lab.mjs real-game       checklist/protocolo da validação dentro do jogo
//   node scripts/lab.mjs readiness       verificação de prontidão para publicação
//   node scripts/lab.mjs failed          repete apenas os testes que falharam no último relatório
//   node scripts/lab.mjs reports         lista relatórios gerados
//   node scripts/lab.mjs sandbox-ctl ... controla o estado simulado do Dev Sandbox
//
// Relatórios: src-tauri/target/lab-reports/ (fora do Git).
import { spawnSync } from "node:child_process";
import {
  existsSync,
  mkdirSync,
  readdirSync,
  readFileSync,
  renameSync,
  statSync,
  writeFileSync,
} from "node:fs";
import { createHash, randomUUID } from "node:crypto";
import path from "node:path";
import { fileURLToPath } from "node:url";
import zlib from "node:zlib";

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const manifest = path.join(root, "src-tauri", "Cargo.toml");
const reportsDir = path.join(root, "src-tauri", "target", "lab-reports");

function nowIso() {
  return new Date().toISOString();
}

function cargoBin() {
  if (process.env.CARGO && existsSync(process.env.CARGO)) return process.env.CARGO;
  const candidate = path.join(
    process.env.USERPROFILE || "",
    ".cargo",
    "bin",
    process.platform === "win32" ? "cargo.exe" : "cargo",
  );
  if (existsSync(candidate)) return candidate;
  return "cargo";
}

function cleanEnv(extra = {}) {
  const env = { ...process.env, ...extra };
  // O laboratório sempre roda em Dev Sandbox isolado.
  for (const key of [
    "PONKAN_ENV",
    "PONKAN_DATA_ROOT",
    "PONKAN_CONFIG_ROOT",
    "PONKAN_LOCKS_ROOT",
    "PONKAN_SANDBOX_STATE",
    "PONKAN_DEV_ALLOW_NETWORK",
    "PONKAN_DEV_ALLOW_STORE",
  ]) {
    delete env[key];
  }
  return env;
}

function runProcess(command, args, options = {}) {
  const started = Date.now();
  const result = spawnSync(command, args, {
    cwd: root,
    env: options.env || cleanEnv(),
    encoding: "utf8",
    windowsHide: true,
    maxBuffer: 64 * 1024 * 1024,
    shell: options.shell === true,
  });
  const stdout = result.stdout || "";
  const stderr = result.stderr || "";
  return {
    code: result.status ?? (result.error ? 1 : 0),
    error: result.error ? String(result.error.message || result.error) : null,
    stdout,
    stderr,
    output: `${stdout}${stderr}`,
    durationMs: Date.now() - started,
  };
}

function parseCargoTests(output) {
  const tests = [];
  const seen = new Map();
  for (const line of output.split(/\r?\n/)) {
    const match = /^test (.+?) \.\.\. (ok|FAILED|ignored)/.exec(line);
    if (!match) continue;
    const [, name, status] = match;
    seen.set(name, { name, status });
  }
  for (const entry of seen.values()) tests.push(entry);
  return tests;
}

function parseFailureText(output) {
  const index = output.indexOf("failures:");
  if (index < 0) return "";
  const tail = output.slice(index).trim();
  return tail.length > 6000 ? `${tail.slice(0, 6000)}\n…(truncado)` : tail;
}

function collectNotes(output) {
  return output
    .split(/\r?\n/)
    .filter((line) => line.startsWith("LAB_NOTE:"))
    .map((line) => line.slice("LAB_NOTE:".length).trim());
}

function summarize(tests, processResults) {
  const passed = tests.filter((t) => t.status === "ok").length;
  const failed = tests.filter((t) => t.status === "failed").length;
  const ignored = tests.filter((t) => t.status === "ignored").length;
  const processFailed = processResults.some((r) => r.code !== 0);
  return {
    passed,
    failed,
    ignored,
    status: failed === 0 && !processFailed ? "ok" : "failed",
  };
}

function writeReport(name, report) {
  mkdirSync(reportsDir, { recursive: true });
  const stamp = report.startedAt.replace(/[:.]/g, "-");
  const base = `${stamp}-${name}`;
  const jsonPath = path.join(reportsDir, `${base}.json`);
  const mdPath = path.join(reportsDir, `${base}.md`);
  writeFileSync(jsonPath, JSON.stringify(report, null, 2));
  writeFileSync(path.join(reportsDir, `latest-${name}.json`), JSON.stringify(report, null, 2));
  writeFileSync(path.join(reportsDir, `latest.json`), JSON.stringify(report, null, 2));

  const lines = [];
  lines.push(`# Relatório do laboratório — ${name}`);
  lines.push("");
  lines.push(`- Início: ${report.startedAt}`);
  lines.push(`- Duração: ${(report.durationMs / 1000).toFixed(1)}s`);
  lines.push(`- Resultado: **${report.summary.status.toUpperCase()}**`);
  if (typeof report.summary.passed === "number") {
    lines.push(
      `- Testes: ${report.summary.passed} aprovados, ${report.summary.failed} falhos, ${report.summary.ignored} ignorados`,
    );
  }
  if (report.steps?.length) {
    lines.push("");
    lines.push("## Etapas");
    lines.push("");
    lines.push("| Etapa | Resultado | Duração |");
    lines.push("|---|---|---|");
    for (const step of report.steps) {
      lines.push(
        `| ${step.name} | ${step.status.toUpperCase()} | ${(step.durationMs / 1000).toFixed(1)}s |`,
      );
    }
  }
  if (report.tests?.length) {
    lines.push("");
    lines.push("## Testes");
    lines.push("");
    lines.push("| Teste | Resultado |");
    lines.push("|---|---|");
    for (const test of report.tests) {
      lines.push(`| \`${test.name}\` | ${test.status.toUpperCase()} |`);
    }
  }
  if (report.notes?.length) {
    lines.push("");
    lines.push("## Observações");
    lines.push("");
    for (const note of report.notes) lines.push(`- ${note}`);
  }
  if (report.failureOutput) {
    lines.push("");
    lines.push("## Falhas (detalhe)");
    lines.push("");
    lines.push("```");
    lines.push(report.failureOutput);
    lines.push("```");
  }
  writeFileSync(mdPath, lines.join("\n"));
  return { jsonPath, mdPath };
}

function printSummary(name, report, paths) {
  const s = report.summary;
  const parts = [];
  if (typeof s.passed === "number") parts.push(`${s.passed} aprovados`);
  if (typeof s.failed === "number") parts.push(`${s.failed} falhos`);
  if (typeof s.ignored === "number") parts.push(`${s.ignored} ignorados`);
  console.log(
    `[lab:${name}] ${s.status.toUpperCase()} em ${(report.durationMs / 1000).toFixed(1)}s` +
      (parts.length ? ` — ${parts.join(", ")}` : ""),
  );
  for (const note of report.notes || []) console.log(`  nota: ${note}`);
  if (report.failureOutput) {
    console.log("  falhas:");
    console.log(
      report.failureOutput
        .split(/\r?\n/)
        .slice(0, 25)
        .map((l) => `    ${l}`)
        .join("\n"),
    );
  }
  if (paths) console.log(`  relatório: ${paths.mdPath}`);
}

function runCargoSuite(name, { filter, ignored = false, extraEnv = {}, exact = null } = {}) {
  const started = nowIso();
  const startMs = Date.now();
  const args = ["test", "--manifest-path", manifest, "--locked", "--lib"];
  if (filter) args.push(filter);
  args.push("--", "--test-threads=1");
  if (ignored) args.push("--ignored", "--show-output");
  if (exact) args.push("--exact");
  const result = runProcess(cargoBin(), args, { env: cleanEnv(extraEnv) });
  const tests = parseCargoTests(result.output);
  const summary = summarize(tests, [result]);
  const report = {
    command: name,
    startedAt: started,
    finishedAt: nowIso(),
    durationMs: Date.now() - startMs,
    cargoArgs: args,
    summary,
    tests,
    notes: collectNotes(result.output),
    failureOutput: summary.failed > 0 || result.code !== 0 ? parseFailureText(result.output) || result.output.slice(-4000) : "",
  };
  const paths = writeReport(name, report);
  printSummary(name, report, paths);
  return { report, paths, result };
}

function cmdCargo(name, options) {
  const { report } = runCargoSuite(name, options);
  process.exit(report.summary.status === "ok" ? 0 : 1);
}

// ---------------------------------------------------------------- real-external
function cmdRealExternal(argv) {
  const allowed = argv.includes("--allow-real") || process.env.PONKAN_LAB_REAL === "1";
  if (!allowed) {
    console.error(
      "[lab:real-external] Validação real externa (somente leitura de configuração local do VALORANT e capacidades de exibição).\n" +
        "Exige autorização explícita: repita com --allow-real (ou PONKAN_LAB_REAL=1).\n" +
        "Nenhuma modificação é feita e nenhum valor privado é registrado nos relatórios.",
    );
    process.exit(2);
  }
  const { report } = runCargoSuite("real-external", {
    filter: "lab::real_external",
    ignored: true,
    extraEnv: { PONKAN_LAB_REAL: "1" },
  });
  process.exit(report.summary.status === "ok" ? 0 : 1);
}

// ---------------------------------------------------------------- real-game
function gameRunning() {
  if (process.platform !== "win32") return false;
  const r = runProcess(
    "powershell",
    [
      "-NoProfile",
      "-Command",
      "Get-Process -Name 'VALORANT-Win64-Shipping','VALORANT' -ErrorAction SilentlyContinue | Select-Object -ExpandProperty Name",
    ],
    {},
  );
  return r.output.trim().length > 0;
}

function cmdRealGame() {
  const started = nowIso();
  const startMs = Date.now();
  const running = gameRunning();
  const notes = [
    "Nível 3 (dentro do VALORANT) não é automatizado: exige autorização explícita e abertura única planejada.",
    running
      ? "VALORANT está em execução agora: NÃO iniciar testes de escrita nem interferir em partida ativa."
      : "VALORANT não está em execução.",
    "Protocolo: capturar estado original → backup verificável → aplicar perfil de teste (jogo fechado) → abrir o jogo UMA vez (autorizado) → observar itens → fechar → restaurar configurações originais (jogo fechado) → confirmar restauração local e nuvem.",
    "Itens que dependem do jogo (permanecem PENDENTES até a abertura autorizada): resolução efetivamente carregada, modo de exibição ativo, persistência após inicialização, valores visíveis nos menus, normalizações feitas pelo jogo.",
    "Nunca contornar restrições da Riot, nunca interferir em partida ativa, nunca abrir/fechar repetidamente.",
  ];
  const report = {
    command: "real-game",
    startedAt: started,
    finishedAt: nowIso(),
    durationMs: Date.now() - startMs,
    summary: { status: "ok", passed: 0, failed: 0, ignored: 0 },
    tests: [],
    notes,
  };
  const paths = writeReport("real-game", report);
  printSummary("real-game", report, paths);
  process.exit(0);
}

// ---------------------------------------------------------------- readiness
function cmdReadiness() {
  const started = nowIso();
  const startMs = Date.now();
  const steps = [];
  const notes = [];

  const step = (name, fn) => {
    const t0 = Date.now();
    let status = "ok";
    let detail = "";
    try {
      detail = fn() || "";
    } catch (error) {
      status = "failed";
      detail = String(error.message || error);
    }
    steps.push({ name, status, durationMs: Date.now() - t0, detail });
    return detail;
  };

  step("verify-public-source", () => {
    const r = runProcess(process.execPath, [path.join(root, "scripts", "verify-public-source.mjs")]);
    if (r.code !== 0) throw new Error(r.output.trim() || "falhou");
    return r.output.trim();
  });

  step("npm run build (tsc + vite)", () => {
    const npm = process.platform === "win32" ? "npm.cmd" : "npm";
    const r = runProcess(npm, ["run", "build"], { shell: process.platform === "win32" });
    if (r.code !== 0) throw new Error(r.output.slice(-2000));
    return "";
  });

  step("dist sem Agentation (dev-only)", () => {
    const dist = path.join(root, "dist");
    if (!existsSync(dist)) throw new Error("dist/ ausente");
    let found = 0;
    const walk = (dir) => {
      for (const entry of readdirSync(dir, { withFileTypes: true })) {
        const p = path.join(dir, entry.name);
        if (entry.isDirectory()) walk(p);
        else if (/\.(js|html|css)$/.test(entry.name)) {
          const text = readFileSync(p, "utf8");
          if (/agentation/i.test(text)) found += 1;
        }
      }
    };
    walk(dist);
    if (found > 0) throw new Error(`referência(s) a Agentation em ${found} arquivo(s) de dist/`);
    return "";
  });

  let testSummary = null;
  step("cargo test --locked --lib", () => {
    const r = runProcess(cargoBin(), [
      "test",
      "--manifest-path",
      manifest,
      "--locked",
      "--lib",
      "--",
      "--test-threads=1",
    ]);
    const tests = parseCargoTests(r.output);
    testSummary = {
      passed: tests.filter((t) => t.status === "ok").length,
      failed: tests.filter((t) => t.status === "failed").length,
      ignored: tests.filter((t) => t.status === "ignored").length,
      output: r.output,
    };
    if (r.code !== 0 || testSummary.failed > 0) {
      throw new Error(parseFailureText(r.output) || r.output.slice(-2000));
    }
    return "";
  });

  step("instalador candidato (release)", () => {
    const bundleDir = path.join(root, "src-tauri", "target", "release", "bundle", "nsis");
    if (!existsSync(bundleDir)) {
      notes.push("Instalador candidato ainda não gerado (src-tauri/target/release/bundle/nsis ausente).");
      return "ausente";
    }
    const installers = readdirSync(bundleDir).filter((f) => f.toLowerCase().endsWith(".exe"));
    if (installers.length === 0) {
      notes.push("Nenhum .exe encontrado no diretório de bundle NSIS.");
      return "ausente";
    }
    for (const file of installers) {
      const full = path.join(bundleDir, file);
      const bytes = readFileSync(full);
      const hash = createHash("sha256").update(bytes).digest("hex");
      notes.push(`Instalador: ${file} (${statSync(full).size} bytes, sha256 ${hash})`);
    }
    return installers.join(", ");
  });

  const tests = testSummary
    ? []
    : [];
  const failedSteps = steps.filter((s) => s.status !== "ok").length;
  const report = {
    command: "readiness",
    startedAt: started,
    finishedAt: nowIso(),
    durationMs: Date.now() - startMs,
    summary: {
      status: failedSteps === 0 ? "ok" : "failed",
      passed: testSummary ? testSummary.passed : 0,
      failed: (testSummary ? testSummary.failed : 0),
      ignored: testSummary ? testSummary.ignored : 0,
    },
    steps: steps.map(({ name, status, durationMs }) => ({ name, status, durationMs })),
    tests,
    notes,
    failureOutput: steps
      .filter((s) => s.status !== "ok")
      .map((s) => `# ${s.name}\n${s.detail}`)
      .join("\n\n"),
  };
  const paths = writeReport("readiness", report);
  printSummary("readiness", report, paths);
  for (const s of steps) console.log(`  ${s.status === "ok" ? "✓" : "✗"} ${s.name} (${(s.durationMs / 1000).toFixed(1)}s)`);
  process.exit(report.summary.status === "ok" ? 0 : 1);
}

// ---------------------------------------------------------------- failed
function cmdFailed() {
  const latest = path.join(reportsDir, "latest.json");
  if (!existsSync(latest)) {
    console.error("[lab:failed] Nenhum relatório encontrado em target/lab-reports.");
    process.exit(2);
  }
  const previous = JSON.parse(readFileSync(latest, "utf8"));
  const failedNames = (previous.tests || [])
    .filter((t) => t.status === "failed")
    .map((t) => t.name);
  if (failedNames.length === 0) {
    console.log("[lab:failed] O último relatório não possui testes falhos.");
    process.exit(0);
  }
  let anyFailed = false;
  for (const name of failedNames) {
    const r = runProcess(cargoBin(), [
      "test",
      "--manifest-path",
      manifest,
      "--locked",
      "--lib",
      "--",
      "--exact",
      name,
      "--test-threads=1",
    ]);
    console.log(`[lab:failed] ${name}: ${r.code === 0 ? "ok" : "FALHOU"}`);
    if (r.code !== 0) {
      anyFailed = true;
      console.log(r.output.slice(-1500));
    }
  }
  process.exit(anyFailed ? 1 : 0);
}

// ---------------------------------------------------------------- reports
function cmdReports() {
  if (!existsSync(reportsDir)) {
    console.log("[lab:reports] Nenhum relatório gerado ainda.");
    return;
  }
  const files = readdirSync(reportsDir)
    .filter((f) => f.endsWith(".json") && !f.startsWith("latest"))
    .sort()
    .reverse();
  if (files.length === 0) console.log("[lab:reports] Nenhum relatório gerado ainda.");
  for (const file of files.slice(0, 20)) {
    const data = JSON.parse(readFileSync(path.join(reportsDir, file), "utf8"));
    console.log(
      `${file}  ${data.summary.status.toUpperCase()}  ` +
        `${data.summary.passed ?? 0} ok / ${data.summary.failed ?? 0} falhos / ${data.summary.ignored ?? 0} ignorados  ` +
        `(${(data.durationMs / 1000).toFixed(1)}s)`,
    );
  }
}

// ---------------------------------------------------------------- sandbox-ctl
function sandboxStatePath() {
  if (process.env.PONKAN_SANDBOX_STATE) return process.env.PONKAN_SANDBOX_STATE;
  if (process.env.PONKAN_DATA_ROOT) {
    return path.join(process.env.PONKAN_DATA_ROOT, "sandbox", "riot-state.json");
  }
  const base = process.env.LOCALAPPDATA;
  if (!base) throw new Error("LOCALAPPDATA não encontrado");
  return path.join(base, "PonkanDevData", "sandbox", "riot-state.json");
}

function defaultCloud() {
  const cloud = {
    floatSettings: [
      { settingEnum: "EAresFloatSettingName::MouseSensitivity", value: 0.35 },
      { settingEnum: "EAresFloatSettingName::MouseSensitivityADS", value: 0.8 },
    ],
    boolSettings: [{ settingEnum: "EAresBoolSettingName::LeftHanded", value: false }],
    intSettings: [],
    stringSettings: [],
    actionMappings: [],
  };
  return encodeCloud(cloud);
}

function encodeCloud(cloud) {
  return zlib.deflateRawSync(Buffer.from(JSON.stringify(cloud), "utf8")).toString("base64");
}

function decodeCloud(blob) {
  if (!blob) return { floatSettings: [], boolSettings: [], intSettings: [], stringSettings: [], actionMappings: [] };
  return JSON.parse(zlib.inflateRawSync(Buffer.from(blob, "base64")).toString("utf8"));
}

function defaultState() {
  return {
    version: 1,
    subject: "00000000-0000-4000-8000-000000000001",
    cloud: defaultCloud(),
    game_open: false,
    riot_unavailable: false,
    fail_writes: false,
    fail_writes_after_persist: false,
    write_confirm_mismatch: false,
  };
}

function readState() {
  const file = sandboxStatePath();
  if (!existsSync(file)) return defaultState();
  return { ...defaultState(), ...JSON.parse(readFileSync(file, "utf8")) };
}

function writeState(state) {
  const file = sandboxStatePath();
  mkdirSync(path.dirname(file), { recursive: true });
  const tmp = `${file}.${randomUUID()}.tmp`;
  writeFileSync(tmp, JSON.stringify(state, null, 2));
  // rename atômico
  try {
    renameSync(tmp, file);
  } catch {
    writeFileSync(file, JSON.stringify(state, null, 2));
  }
}

function parseBool(value) {
  if (value === "true" || value === "1") return true;
  if (value === "false" || value === "0") return false;
  throw new Error(`Valor booleano inválido: ${value}`);
}

function cmdSandboxCtl(argv) {
  const sub = argv[0] || "show";
  if (sub === "show") {
    const state = readState();
    const cloud = decodeCloud(state.cloud);
    const sensitivity = (cloud.floatSettings || []).find(
      (f) => f.settingEnum === "EAresFloatSettingName::MouseSensitivity",
    );
    console.log(
      JSON.stringify(
        {
          statePath: sandboxStatePath(),
          subject: state.subject,
          cloudSensitivity: sensitivity ? sensitivity.value : null,
          cloudFields: (cloud.floatSettings || []).length + (cloud.boolSettings || []).length,
          gameOpen: state.game_open,
          riotUnavailable: state.riot_unavailable,
          failWrites: state.fail_writes,
          failWritesAfterPersist: state.fail_writes_after_persist,
          writeConfirmMismatch: state.write_confirm_mismatch,
        },
        null,
        2,
      ),
    );
    return;
  }
  if (sub === "reset") {
    writeState(defaultState());
    console.log(`[sandbox-ctl] estado redefinido em ${sandboxStatePath()}`);
    return;
  }
  if (sub === "set") {
    const state = readState();
    for (let i = 1; i < argv.length; i += 2) {
      const flag = argv[i];
      const value = argv[i + 1];
      switch (flag) {
        case "--game-open":
          state.game_open = parseBool(value);
          break;
        case "--riot-down":
          state.riot_unavailable = parseBool(value);
          break;
        case "--fail-writes":
          state.fail_writes = parseBool(value);
          break;
        case "--fail-after-persist":
          state.fail_writes_after_persist = parseBool(value);
          break;
        case "--mismatch":
          state.write_confirm_mismatch = parseBool(value);
          break;
        case "--switch-account": {
          const subject = value && /^[0-9a-f-]{36}$/i.test(value) ? value : randomUUID();
          state.subject = subject;
          break;
        }
        default:
          throw new Error(`Opção desconhecida: ${flag}`);
      }
    }
    writeState(state);
    console.log(
      JSON.stringify(
        {
          subject: state.subject,
          gameOpen: state.game_open,
          riotUnavailable: state.riot_unavailable,
          failWrites: state.fail_writes,
          failWritesAfterPersist: state.fail_writes_after_persist,
          writeConfirmMismatch: state.write_confirm_mismatch,
        },
        null,
        2,
      ),
    );
    return;
  }
  if (sub === "cloud") {
    const state = readState();
    const cloud = decodeCloud(state.cloud);
    for (let i = 1; i < argv.length; i += 2) {
      const flag = argv[i];
      const value = argv[i + 1];
      if (flag === "--sensitivity") {
        const n = Number(value);
        if (!Number.isFinite(n) || n < 0.01 || n > 10) throw new Error("Sensibilidade fora da faixa");
        cloud.floatSettings = cloud.floatSettings || [];
        const entry = cloud.floatSettings.find(
          (f) => f.settingEnum === "EAresFloatSettingName::MouseSensitivity",
        );
        if (entry) entry.value = n;
        else cloud.floatSettings.push({ settingEnum: "EAresFloatSettingName::MouseSensitivity", value: n });
      } else if (flag === "--fps") {
        const n = Number(value);
        if (!Number.isFinite(n) || n < 30 || n > 1000) throw new Error("FPS fora da faixa");
        // FPS fica no arquivo local (GameUserSettings.ini); usado apenas como aviso.
        console.log("[sandbox-ctl] --fps pertence à configuração local; edite o ini do sandbox se necessário.");
      } else {
        throw new Error(`Opção desconhecida: ${flag}`);
      }
    }
    state.cloud = encodeCloud(cloud);
    writeState(state);
    console.log(`[sandbox-ctl] nuvem simulada atualizada (${sandboxStatePath()})`);
    return;
  }
  console.error("Uso: node scripts/lab.mjs sandbox-ctl <show|reset|set|cloud> [opções]");
  process.exit(2);
}

// ---------------------------------------------------------------- main
const [command, ...argv] = process.argv.slice(2);
switch (command) {
  case "fast":
    cmdCargo("fast", {});
    break;
  case "sandbox":
    cmdCargo("sandbox", { filter: "lab::" });
    break;
  case "integration":
    cmdCargo("integration", { filter: "lab::integration" });
    break;
  case "matrix":
    cmdCargo("matrix", { filter: "lab::matrix" });
    break;
  case "recovery":
    cmdCargo("recovery", { filter: "recovery" });
    break;
  case "compat":
    cmdCargo("compat", { filter: "lab_compat::" });
    break;
  case "real-external":
    cmdRealExternal(argv);
    break;
  case "real-game":
    cmdRealGame();
    break;
  case "readiness":
    cmdReadiness();
    break;
  case "failed":
    cmdFailed();
    break;
  case "reports":
    cmdReports();
    break;
  case "sandbox-ctl":
    try {
      cmdSandboxCtl(argv);
    } catch (error) {
      console.error(`[sandbox-ctl] ${error.message || error}`);
      process.exit(1);
    }
    break;
  default:
    console.log(
      "Uso: node scripts/lab.mjs <fast|sandbox|integration|matrix|recovery|compat|real-external|real-game|readiness|failed|reports|sandbox-ctl>",
    );
    process.exit(command ? 2 : 0);
}
