import { useCallback, useEffect, useRef, useState, type FormEvent } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { TrashPage } from "./TrashPage";
import type {
  Profile,
  PknPreview,
  Modal,
  DesktopPrefs,
  MainPage,
  TrashEntry,
  TrashConfirmation,
  ApplyPreview,
  MatchState,
  ProfileMatch,
  RecoveryStatus,
  RecoveryAction,
} from "./types";
import { preferenceKey, readPreference } from "./preferences";
import { HomePage } from "./pages/HomePage";
import { SettingsPage } from "@/pages/SettingsPage";
import { StorePage } from "@/pages/StorePage";
import { ProfileRow } from "./components/ProfileRow";
import { AppContextMenu, readClipboard, writeClipboard } from "./AppContextMenu";
import type { Action } from "./contextPolicy";
import { getVersion } from "@tauri-apps/api/app";
import {
  Save,
  Pencil,
  Trash2,
  Users,
  Cat,
  UserPlus,
  Heart,
  Settings,
  Search,
  Play,
  LoaderCircle,
  Check,
  FileUp,
  FileDown,
  House,
  ArrowLeft,
  X,
  ArrowDownAZ,
  ArrowDownZA,
  Clock,
  Link2,
  Share2,
  Clipboard,
  Copy,
  ShieldAlert,
  Archive,
} from "lucide-react";
import { toast } from "sonner";
import { Button } from "@/components/ui/button";
import {
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from "@/components/ui/select";
import {
  readLanguage,
  translate,
  translateError,
  notificationError,
  type Language,
} from "./i18n";
import { Empty, EmptyHeader, EmptyMedia, EmptyTitle, EmptyContent } from "@/components/ui/empty";
import ponkanEmpty from "./ponkan-empty-hd.webp";
import ponkanEmptyLight from "./ponkan-empty-light.png";
import { Avatar, AvatarImage, AvatarFallback } from "@/components/ui/avatar";
import { Item, ItemGroup, ItemMedia, ItemContent, ItemTitle } from "@/components/ui/item";

import {
  Dialog,
  DialogClose,
  DialogContent,
  DialogHeader,
  DialogTitle,
  DialogFooter,
  DialogDescription,
} from "@/components/ui/dialog";
import {
  AlertDialog,
  AlertDialogAction,
  AlertDialogCancel,
  AlertDialogContent,
  AlertDialogDescription,
  AlertDialogFooter,
  AlertDialogHeader,
  AlertDialogTitle,
} from "@/components/ui/alert-dialog";
import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuItem,
  DropdownMenuTrigger,
} from "@/components/ui/dropdown-menu";
import { Input } from "@/components/ui/input";
import { Toaster } from "@/components/ui/sonner";
import ponkanLogo from "./ponkan-logo.png";
import ponkanLogoLight from "./ponkan-logo-light.png";
import { TitleBar } from "./TitleBar";
import {
  loadProfileImage,
  removeProfileImage,
  saveProfileImage,
  storeProfileImageValue,
} from "./profileImages";
import "./App.css";
import "./MenuPolish.css";

const trashTrackingKey = "ponkan-trash-tracked";
function trackedTrash(): string[] {
  try {
    const a: unknown = JSON.parse(localStorage.getItem(trashTrackingKey) || "[]");
    return Array.isArray(a) ? a.filter((x): x is string => typeof x === "string") : [];
  } catch {
    return [];
  }
}

/** Estágio de lançamento definido para a distribuição atual (não derivar da versão). */
const RELEASE_STAGE = "BETA";

function App() {
  const [language, setLanguage] = useState<Language>(readLanguage);
  const t = (key: string) => translate(language, key);
  const languageRef = useRef(language);
  languageRef.current = language;
  const errorText = useCallback((err: unknown) => notificationError(languageRef.current, err), []);
  useEffect(() => {
    localStorage.setItem("ponkan-language", language);
    document.documentElement.lang = language;
  }, [language]);
  const [autoBackup, setAutoBackup] = useState(
    () => localStorage.getItem("ponkan-auto-backup") !== "false",
  );
  useEffect(() => {
    localStorage.setItem("ponkan-auto-backup", String(autoBackup));
  }, [autoBackup]);
  const [profiles, setProfiles] = useState<Profile[]>([]);
  const [busy, setBusy] = useState(false);
  const [initializing, setInitializing] = useState(true);
  const [listReady, setListReady] = useState(false);
  const [modal, setModal] = useState<Modal>(null);
  const [name, setName] = useState("");
  const [target, setTarget] = useState<Profile | null>(null);
  const [applying, setApplying] = useState<Profile | null>(null);
  const [applyPreview, setApplyPreview] = useState<ApplyPreview | null>(null);
  const applyEpoch = useRef(0);
  const [importPreview, setImportPreview] = useState<PknPreview | null>(null);
  const [importName, setImportName] = useState("");
  const [codeImport, setCodeImport] = useState(false);
  const [shareCode, setShareCode] = useState("");
  const [pastingCode, setPastingCode] = useState(false);
  const codeImportEpoch = useRef(0);
  function openCodeImport() {
    codeImportEpoch.current++;
    setShareCode("");
    setCodeImport(true);
  }
  function closeCodeImport() {
    codeImportEpoch.current++;
    setCodeImport(false);
    setShareCode("");
  }
  async function pasteCode() {
    const epoch = codeImportEpoch.current;
    setPastingCode(true);
    try {
      const value = (await readClipboard()).trim();
      if (epoch !== codeImportEpoch.current) return;
      if (value) setShareCode(value.slice(0, 8704));
      else toast.info(t("Área de transferência vazia."));
    } catch (e) {
      toast.error(errorText(e));
    } finally {
      setPastingCode(false);
    }
  }
  async function finishCodeImport(event: FormEvent) {
    event.preventDefault();
    if (!shareCode.trim() || busy) return;
    const ok = await task(
      () => invoke("import_share_code", { input: shareCode.trim() }),
      t("Perfil importado"),
    );
    if (ok) {
      closeCodeImport();
      setQuery("");
      setPage("profiles");
    }
  }
  const [shareTarget, setShareTarget] = useState<Profile | null>(null);
  const [copyingOffline, setCopyingOffline] = useState(false);
  const [sharing, setSharing] = useState(false);
  const [generatedCode, setGeneratedCode] = useState("");
  const [copiedCode, setCopiedCode] = useState(false);
  const [copyingCode, setCopyingCode] = useState(false);
  // Consulta local do escopo de compartilhamento não é necessária na
  // apresentação atual; a geração só acontece por ação explícita.
  function openShare(p: Profile) {
    setGeneratedCode("");
    setCopiedCode(false);
    setShareTarget(p);
  }
  function closeShare() {
    setShareTarget(null);
    setGeneratedCode("");
    setCopiedCode(false);
  }
  // Alternativa local: PKN1 completo copiado sem rede (A11).
  async function copyOfflineCode(p: Profile) {
    if (copyingOffline || sharing || busy) return;
    setCopyingOffline(true);
    try {
      const payload = await invoke<string>("share_payload", { id: p.id });
      await writeClipboard(payload);
      toast.success(t("Código offline copiado"));
    } catch (err) {
      toast.error(errorText(err));
    } finally {
      setCopyingOffline(false);
    }
  }
  async function copyGeneratedCode() {
    if (!generatedCode || copyingCode) return;
    setCopyingCode(true);
    try {
      await writeClipboard(generatedCode);
      setCopiedCode(true);
      toast.success(t("Código copiado"));
    } catch (e) {
      toast.error(errorText(e));
    } finally {
      setCopyingCode(false);
    }
  }
  const [exportTarget, setExportTarget] = useState<Profile | null>(null);
  const [exportDescription, setExportDescription] = useState("");
  async function chooseImport() {
    if (lock.current) return;
    lock.current = true;
    setBusy(true);
    try {
      const p = await invoke<PknPreview | null>("select_pkn");
      if (p) {
        if (p.avatar) {
          const img = await createImageBitmap(await (await fetch(p.avatar)).blob());
          img.close();
        }
        setImportName(p.suggested_name);
        setImportPreview(p);
      }
    } catch (err) {
      void invoke("cancel_pkn").catch(() => {});
      toast.error(errorText(err));
    } finally {
      lock.current = false;
      setBusy(false);
    }
  }
  function closeImport() {
    if (!busy) {
      setImportPreview(null);
      void invoke("cancel_pkn").catch(() => {});
    }
  }
  async function finishImport(event: FormEvent) {
    event.preventDefault();
    const p = importPreview;
    if (!p || !importName.trim()) return;
    const ok = await task(async () => {
      const imported = await invoke<Profile>("import_pkn", { name: importName.trim() });
      if (p.avatar) {
        try {
          const b = await (await fetch(p.avatar)).blob();
          await saveProfileImage(imported.id, new File([b], "avatar", { type: b.type }));
        } catch {
          toast.warning(t("Perfil importado, mas não foi possível salvar a imagem."));
        }
      }
    }, t("Perfil importado"));
    if (ok) setImportPreview(null);
  }
  function showExport(p: Profile) {
    setExportDescription(p.description ?? "");
    setExportTarget(p);
  }
  const shareCopyLock = useRef(false);
  async function generateShareCode(p: Profile) {
    if (shareCopyLock.current) {
      toast.info(t("Aguarde a cópia do código."));
      return;
    }
    shareCopyLock.current = true;
    setSharing(true);
    try {
      const code = await invoke<string>("generate_share_code", { id: p.id });
      setGeneratedCode(code);
      setCopiedCode(false);
    } catch (err) {
      toast.error(errorText(err));
    } finally {
      shareCopyLock.current = false;
      setSharing(false);
    }
  }
  async function finishExport(event: FormEvent) {
    event.preventDefault();
    if (!exportTarget || lock.current) return;
    lock.current = true;
    setBusy(true);
    try {
      const done = await invoke<boolean>("export_pkn", {
        id: exportTarget.id,
        avatar: avatars[exportTarget.id] ?? null,
        author: null,
        description: exportDescription.trim() || null,
      });
      if (done) {
        toast.success(t("Perfil exportado"));
        setExportTarget(null);
      }
    } catch (err) {
      toast.error(errorText(err), { duration: 6500 });
    } finally {
      lock.current = false;
      setBusy(false);
    }
  }
  const [deleting, setDeleting] = useState<Profile | null>(null);

  const [page, setPage] = useState<MainPage>("home");
  const [settingsFrom, setSettingsFrom] = useState<Exclude<MainPage, "settings">>("home");
  const [trashFrom, setTrashFrom] = useState<"home" | "profiles" | "settings">("profiles");
  function openTrash(from: "home" | "profiles" | "settings") {
    if (from !== "settings" || settingsFrom !== "trash") setTrashFrom(from);
    setPage("trash");
  }
  const [desktop, setDesktop] = useState<DesktopPrefs | null>(null);
  const [desktopBusy, setDesktopBusy] = useState(false);
  const desktopLock = useRef(false);
  const pageRef = useRef(page);
  pageRef.current = page;
  const [trashEntries, setTrashEntries] = useState<TrashEntry[]>([]);
  const [trashConfirmation, setTrashConfirmation] = useState<TrashConfirmation | null>(null);
  const [trashLoaded, setTrashLoaded] = useState(false);
  function openSettings() {
    if (page === "settings") return;
    if (page !== "trash" || trashFrom !== "settings") setSettingsFrom(page);
    setPage("settings");
  }
  function openStore() {
    setPage("store");
  }
  const updateDesktop = useCallback(
    async (key: string, value: boolean | number | string) => {
      if (desktopLock.current) return;
      desktopLock.current = true;
      setDesktopBusy(true);
      try {
        setDesktop(await invoke<DesktopPrefs>("update_desktop_preference", { key, value }));
      } catch (e) {
        toast.error(errorText(e));
      } finally {
        desktopLock.current = false;
        setDesktopBusy(false);
      }
    },
    [errorText],
  );
  useEffect(() => {
    void invoke<DesktopPrefs>("desktop_preferences")
      .then(setDesktop)
      .catch((e) => toast.error(errorText(e)));
  }, [errorText]);
  const trayLanguageAttempt = useRef("");
  const desktopLanguage = desktop?.language;
  useEffect(() => {
    if (
      desktopLanguage !== undefined &&
      desktopLanguage !== language &&
      !desktopBusy &&
      trayLanguageAttempt.current !== language
    ) {
      trayLanguageAttempt.current = language;
      void updateDesktop("language", language);
    } else if (desktopLanguage === language) {
      trayLanguageAttempt.current = "";
    }
  }, [desktopLanguage, language, desktopBusy, updateDesktop]);
  useEffect(() => {
    let disposed = false;
    const stops: (() => void)[] = [];
    const add = (event: string, handler: () => void) => {
      void listen(event, handler)
        .then((stop) => {
          if (disposed) stop();
          else stops.push(stop);
        })
        .catch(() => {});
    };
    add("ponkan-open-settings", () => {
      const current = pageRef.current;
      if (current !== "settings") {
        if (current !== "trash" || trashFrom !== "settings") setSettingsFrom(current);
        setPage("settings");
      }
    });
    add("ponkan-desktop-busy", () =>
      toast.info(translate(language, "Aguarde a operação atual terminar.")),
    );
    return () => {
      disposed = true;
      stops.forEach((stop) => stop());
    };
  }, [language, trashFrom]);
  const backPage: MainPage =
    page === "settings" ? settingsFrom : page === "trash" ? trashFrom : "home";
  const backLabel =
    backPage === "settings"
      ? "Voltar às configurações"
      : backPage === "trash"
        ? "Voltar à lixeira"
        : backPage === "profiles"
          ? "Voltar aos perfis"
          : "Voltar ao início";
  const [aboutOpen, setAboutOpen] = useState(false);
  const [appVersion, setAppVersion] = useState("");
  function openAbout() {
    setAboutOpen(true);
    void getVersion()
      .then(setAppVersion)
      .catch(() => setAppVersion(""));
  }
  async function openGithub() {
    try {
      await invoke("open_github");
    } catch (err) {
      toast.error(errorText(err));
    }
  }
  const [query, setQuery] = useState("");
  const [sort, setSort] = useState("az");
  const [theme, setTheme] = useState(() => readPreference(localStorage, "theme") || "dark");
  const [confirmSave, setConfirmSave] = useState(
    () => readPreference(localStorage, "confirmSave") !== "false",
  );
  const [confirmLoad, setConfirmLoad] = useState(
    () => readPreference(localStorage, "confirmLoad") !== "false",
  );
  const [saving, setSaving] = useState<Profile | null>(null);
  const [favorites, setFavorites] = useState<string[]>(() => {
    try {
      const value: unknown = JSON.parse(localStorage.getItem("ponkan-favorites") || "[]");
      return Array.isArray(value) ? value.filter((x): x is string => typeof x === "string") : [];
    } catch {
      return [];
    }
  });
  const [matches, setMatches] = useState<Record<string, ProfileMatch>>({});
  const [avatars, setAvatars] = useState<Record<string, string>>({});
  const avatarInput = useRef<HTMLInputElement>(null);
  const avatarTarget = useRef<string | null>(null);
  function chooseAvatar(id: string) {
    avatarTarget.current = id;
    avatarInput.current?.click();
  }
  function clearAvatar(id: string) {
    try {
      removeProfileImage(id);
      setAvatars((old) => {
        const next = { ...old };
        delete next[id];
        return next;
      });
    } catch (err) {
      toast.error(errorText(err));
    }
  }
  async function changeAvatar(file: File | undefined) {
    const id = avatarTarget.current;
    avatarTarget.current = null;
    if (!file || !id || !previousProfiles.current.some((p) => p.id === id)) return;
    try {
      const value = await saveProfileImage(id, file);
      if (!value) return; // A6: quota cheia — aviso já exibido, sem exceção.
      if (!previousProfiles.current.some((p) => p.id === id)) {
        removeProfileImage(id);
        return;
      }
      setAvatars((old) => ({ ...old, [id]: value }));
    } catch (err) {
      toast.error(errorText(err));
    }
  }
  const [operation, setOperation] = useState<{ id: string; kind: "save" | "load" } | null>(null);
  const [loaded, setLoaded] = useState<string | null>(null);
  const [leaving, setLeaving] = useState<Profile[]>([]);
  const previousProfiles = useRef<Profile[]>([]);
  const removalTimer = useRef<ReturnType<typeof setTimeout> | null>(null);
  const loadTimer = useRef<ReturnType<typeof setTimeout> | null>(null);
  const checkSequence = useRef(0);
  const lock = useRef(false);
  useEffect(() => {
    localStorage.setItem("ponkan-favorites", JSON.stringify(favorites));
  }, [favorites]);
  useEffect(
    () => () => {
      if (removalTimer.current) clearTimeout(removalTimer.current);
      if (loadTimer.current) clearTimeout(loadTimer.current);
    },
    [],
  );
  function toggleFavorite(id: string) {
    const wasFavorite = favorites.includes(id);
    setFavorites((old) => (old.includes(id) ? old.filter((x) => x !== id) : [...old, id]));
    const toastId = "favorite-" + id;
    if (wasFavorite) {
      toast.dismiss(toastId);
    } else {
      toast.success(t("Perfil favoritado"), {
        id: toastId,
        duration: 2000,
        icon: <Heart size={16} fill="currentColor" aria-hidden="true" />,
        className: "ponkan-favorite-toast",
      });
    }
  }
  // A12/A14: manter o último estado conhecido em blur/visibility/erro transitório;
  // apenas perfis removidos da lista perdem o indicador.
  useEffect(() => {
    if (initializing) return;
    setMatches((old) => {
      const ids = new Set(profiles.map((p) => p.id));
      let changed = false;
      const next: Record<string, ProfileMatch> = {};
      for (const [id, m] of Object.entries(old)) {
        if (ids.has(id)) next[id] = m;
        else changed = true;
      }
      return changed ? next : old;
    });
    if (busy || page !== "profiles") return;
    let disposed = false;
    let checking = false;
    async function check() {
      if (
        checking ||
        disposed ||
        !document.hasFocus() ||
        document.visibilityState !== "visible" ||
        lock.current
      )
        return;
      checking = true;
      const seq = ++checkSequence.current;
      try {
        const result = await invoke<ProfileMatch[]>("matching_profiles");
        if (!disposed && seq === checkSequence.current)
          setMatches((old) => {
            const next = { ...old };
            for (const m of result) next[m.id] = m;
            return next;
          });
      } catch {
        // Erro transitório não apaga o indicador (A14).
      } finally {
        checking = false;
      }
    }
    function visibility() {
      if (document.visibilityState === "visible") void check();
    }
    window.addEventListener("focus", check);
    document.addEventListener("visibilitychange", visibility);
    const timer = setInterval(check, 60000);
    void check();
    return () => {
      disposed = true;
      ++checkSequence.current;
      clearInterval(timer);
      window.removeEventListener("focus", check);
      document.removeEventListener("visibilitychange", visibility);
    };
  }, [busy, initializing, page, profiles]);
  useEffect(() => {
    document.documentElement.classList.toggle(
      "dark",
      theme === "dark" ||
        (theme === "system" && matchMedia("(prefers-color-scheme: dark)").matches),
    );
    localStorage.setItem(preferenceKey("theme"), theme);
    localStorage.setItem(preferenceKey("confirmSave"), String(confirmSave));
    localStorage.setItem(preferenceKey("confirmLoad"), String(confirmLoad));
  }, [theme, confirmSave, confirmLoad]);
  const emptyProfiles = listReady && !initializing && profiles.length === 0;
  const favoriteCount = profiles.filter((p) => favorites.includes(p.id)).length;
  const lastSaved = [...profiles].sort((a, b) => b.updated_at.localeCompare(a.updated_at))[0];
  function openProfiles() {
    setQuery("");
    setPage("profiles");
  }
  const visible = profiles
    .filter((p) => p.name.toLocaleLowerCase().includes(query.toLocaleLowerCase()))
    .sort(
      (a, b) =>
        Number(favorites.includes(b.id)) - Number(favorites.includes(a.id)) ||
        (sort === "az"
          ? a.name.localeCompare(b.name)
          : sort === "za"
            ? b.name.localeCompare(a.name)
            : b.updated_at.localeCompare(a.updated_at)),
    );
  const refresh = useCallback(async () => {
    const result = await invoke<Profile[]>("list_profiles");
    const removed = previousProfiles.current.filter((p) => !result.some((x) => x.id === p.id));
    if (removed.length) {
      setLeaving(removed);
      if (removalTimer.current) clearTimeout(removalTimer.current);
      removalTimer.current = setTimeout(() => setLeaving([]), 160);
    }
    setAvatars(
      Object.fromEntries(
        result.flatMap((p) => {
          const img = loadProfileImage(p.id);
          return img ? [[p.id, img]] : [];
        }),
      ),
    );
    previousProfiles.current = result;
    setProfiles(result);
    setListReady(true);
    try {
      const entries = await invoke<TrashEntry[]>("list_trash");
      setTrashEntries(entries);
      setTrashLoaded(true);
      const active = new Set(result.map((x) => x.id)),
        trashed = new Set(entries.map((x) => x.profile.id));
      const tracked = trackedTrash(),
        gone = tracked.filter((id) => !active.has(id) && !trashed.has(id));
      if (gone.length) {
        for (const id of gone) {
          try {
            removeProfileImage(id);
          } catch (error) {
            console.warn("Could not remove cached profile image", error);
          }
        }
        setFavorites((old) => old.filter((id) => !gone.includes(id)));
      }
      localStorage.setItem(
        trashTrackingKey,
        JSON.stringify(tracked.filter((id) => trashed.has(id))),
      );
    } catch (e) {
      setTrashLoaded(false);
      console.warn("Trash refresh", e);
    }
  }, []);
  // N01/N02 — recuperação assistida de aplicação interrompida.
  const [recovery, setRecovery] = useState<RecoveryStatus | null>(null);
  const [recoveryBusy, setRecoveryBusy] = useState(false);
  const [recoveryAction, setRecoveryAction] = useState<RecoveryAction | null>(null);
  const [recoveryHelp, setRecoveryHelp] = useState(false);
  const [recoveryRetry, setRecoveryRetry] = useState(false);
  const [quarantineConfirm, setQuarantineConfirm] = useState(false);
  const [keepConfirm, setKeepConfirm] = useState(false);
  const recoveryLock = useRef(false);
  const checkRecovery = useCallback(async () => {
    try {
      const status = await invoke<RecoveryStatus>("apply_recovery_status");
      setRecovery(status.state === "none" ? null : status);
    } catch (err) {
      // Comando ainda indisponível ou falha transitória: não bloquear o app.
      console.warn("apply_recovery_status", err);
    }
  }, []);
  async function resolveRecovery(action: RecoveryAction) {
    if (recoveryLock.current) return;
    recoveryLock.current = true;
    setRecoveryBusy(true);
    setRecoveryAction(action);
    try {
      const status = await invoke<RecoveryStatus>("resolve_apply_recovery", { action });
      setQuarantineConfirm(false);
      setKeepConfirm(false);
      if (status.state === "none") {
        setRecovery(null);
        setRecoveryHelp(false);
        toast.success(t("Recuperação concluída"));
        await refresh().catch(() => {});
      } else {
        setRecovery(status);
      }
    } catch (err) {
      toast.error(errorText(err), { duration: 6500 });
      setKeepConfirm(false);
      try {
        // Recalcula o que ainda é possível para indicar a etapa bloqueada.
        const status = await invoke<RecoveryStatus>("retry_apply_recovery");
        setRecovery(status.state === "none" ? null : status);
      } catch {
        // Mantém o estado atual; o journal e os dados permanecem intactos.
      }
    } finally {
      recoveryLock.current = false;
      setRecoveryBusy(false);
      setRecoveryAction(null);
    }
  }
  async function retryRecovery() {
    if (recoveryLock.current) return;
    recoveryLock.current = true;
    setRecoveryRetry(true);
    try {
      const status = await invoke<RecoveryStatus>("retry_apply_recovery");
      if (status.state === "none") {
        setRecovery(null);
        setRecoveryHelp(false);
        toast.success(t("Recuperação concluída"));
        await refresh().catch(() => {});
      } else {
        setRecovery(status);
      }
    } catch (err) {
      toast.error(errorText(err), { duration: 6500 });
    } finally {
      recoveryLock.current = false;
      setRecoveryRetry(false);
    }
  }
  function closeRecovery() {
    if (recoveryBusy || recoveryRetry) return;
    setRecovery(null);
    setRecoveryHelp(false);
    setKeepConfirm(false);
  }
  function recoveryBlockedText(code: string | null | undefined): string {
    switch (code) {
      case "game_open":
        return t("Ainda não foi possível: o VALORANT está aberto.");
      case "riot_unavailable":
        return t("Ainda não foi possível: não foi possível conectar ao Riot Client.");
      case "account_mismatch":
        return t("Ainda não foi possível: a conta Riot mudou depois da interrupção.");
      case "cloud_unavailable":
        return t("Ainda não foi possível verificar as configurações na nuvem.");
      case "state_unverifiable":
        return t("Ainda não foi possível: as configurações do jogo mudaram depois da interrupção.");
      case "cloud_mismatch":
        return t("Ainda não foi possível: a nuvem está em um estado diferente do esperado.");
      default:
        return t("Ainda não foi possível concluir a verificação. Tente novamente.");
    }
  }
  async function copyRecoveryInfo() {
    if (!recovery || recovery.state === "none") return;
    let version = appVersion;
    if (!version) {
      try {
        version = await getVersion();
        setAppVersion(version);
      } catch {
        version = "";
      }
    }
    const lines = [
      "pon//kan — diagnóstico de recuperação",
      `versão: ${version || "desconhecida"}`,
      `idioma: ${language}`,
    ];
    if (recovery.state === "pending") {
      lines.push(
        "estado: pending",
        `classificação: ${recovery.classification}`,
        `backup: ${recovery.backup_available ? "ok" : "indisponível"}`,
        `configurações locais: ${recovery.config_present ? "presentes" : "ausentes"}`,
        `restaurar anteriores: ${recovery.can_restore_before ? "sim" : "não"}`,
        `manter atuais: ${recovery.can_keep_current ? "sim" : "não"}`,
        `concluir aplicação: ${recovery.can_complete_after ? "sim" : "não"}`,
        `quarentena: ${recovery.can_quarantine ? "sim" : "não"}`,
        `bloqueio: ${recovery.blocked ?? "nenhum"}`,
        `detalhe: ${recovery.detail}`,
      );
    } else {
      lines.push(
        "estado: invalid",
        `quarentena: ${recovery.can_quarantine ? "sim" : "não"}`,
        `detalhe: ${recovery.detail}`,
      );
    }
    try {
      // Apenas estado/versão/idioma; nunca conta, identificadores ou configurações.
      await writeClipboard(lines.join("\n"));
      toast.success(t("Informações copiadas"));
    } catch (err) {
      toast.error(errorText(err));
    }
  }
  useEffect(() => {
    let disposed = false;
    let stop: (() => void) | undefined;
    void listen("ponkan-trash-changed", () => {
      if (!lock.current) void refresh().catch(() => {});
    })
      .then((f) => {
        if (disposed) f();
        else stop = f;
      })
      .catch(() => {});
    return () => {
      disposed = true;
      stop?.();
    };
  }, [refresh]);
  useEffect(() => {
    if (page === "trash") void refresh().catch((e) => toast.error(errorText(e)));
  }, [page, refresh, errorText]);
  function moveToTrash(p: Profile) {
    return task(async () => {
      const tracked = trackedTrash();
      if (!tracked.includes(p.id))
        localStorage.setItem(trashTrackingKey, JSON.stringify([...tracked, p.id]));
      await invoke("delete_profile", {
        id: p.id,
        avatar: loadProfileImage(p.id) ?? null,
        favorite: favorites.includes(p.id),
      });
    }, t("Perfil movido para a lixeira"));
  }
  async function restoreTrash(ids: string[]) {
    const ok = await task(
      async () => {
        for (const id of ids) {
          const e = await invoke<TrashEntry>("restore_trash", { id });
          if (e.avatar) {
            try {
              storeProfileImageValue(id, e.avatar);
            } catch {
              toast.warning(t("Perfil restaurado, mas não foi possível salvar a imagem."));
            }
          }
          setFavorites((old) =>
            e.favorite ? [...new Set([...old, id])] : old.filter((x) => x !== id),
          );
        }
      },
      t(ids.length === 1 ? "Perfil restaurado" : "Perfis restaurados"),
    );
    if (!ok) await refresh().catch(() => {});
    return ok;
  }
  async function purgeTrash(ids: string[]) {
    const ok = await task(async () => {
      for (const id of ids) {
        await invoke("purge_trash", { id });
        // A imagem em cache é removida pelo cleanup de órfãos do refresh().
        setFavorites((old) => old.filter((x) => x !== id));
      }
    }, t("Perfis excluídos permanentemente"));
    if (!ok) await refresh().catch(() => {});
    return ok;
  }

  useEffect(() => {
    refresh()
      .catch((err) => toast.error(errorText(err)))
      .finally(() => {
        setInitializing(false);
        void checkRecovery();
      });
  }, [refresh, errorText, checkRecovery]);

  useEffect(() => {
    if (initializing) return;
    let disposed = false;
    async function receive() {
      if (
        disposed ||
        lock.current ||
        document.visibilityState !== "visible" ||
        !document.hasFocus()
      )
        return;
      let pending: boolean;
      try {
        pending = await invoke<boolean>("has_pending_share");
      } catch {
        return;
      }
      if (!pending || disposed || lock.current) return;
      lock.current = true;
      try {
        const p = await invoke<Profile | null>("import_next_share");
        if (p && !disposed) {
          await refresh();
          setQuery("");
          setPage("profiles");
          toast.success(translate(language, "Perfil importado"));
        }
      } catch (err) {
        if (!disposed) toast.error(notificationError(language, err));
      } finally {
        lock.current = false;
      }
    }
    const timer = setInterval(() => void receive(), 1000);
    const wake = () => {
      void receive();
    };
    document.addEventListener("visibilitychange", wake);
    window.addEventListener("focus", wake);
    void receive();
    return () => {
      disposed = true;
      clearInterval(timer);
      document.removeEventListener("visibilitychange", wake);
      window.removeEventListener("focus", wake);
    };
  }, [initializing, refresh, language]);

  async function task(
    action: () => Promise<unknown>,
    success: string,
    feedback?: { id: string; kind: "save" | "load" },
  ) {
    if (lock.current) return false;
    lock.current = true;
    ++checkSequence.current;
    setLoaded(null);
    if (loadTimer.current) clearTimeout(loadTimer.current);
    setOperation(feedback ?? null);
    setBusy(true);
    try {
      await action();
      await refresh();
      toast.success(success);
      if (feedback?.kind === "load") {
        setLoaded(feedback.id);
        loadTimer.current = setTimeout(() => setLoaded(null), 1000);
      }
      return true;
    } catch (err) {
      toast.error(errorText(err), { duration: 6500 });
      const raw = err instanceof Error ? err.message : String(err);
      if (raw.includes("aplicação interrompida")) void checkRecovery();
      return false;
    } finally {
      lock.current = false;
      setOperation(null);
      setBusy(false);
    }
  }

  // Aplicação confirmada com texto curto; avisos reais de limitação vêm do backend.
  async function requestApply(p: Profile) {
    if (busy || lock.current) return;
    const epoch = ++applyEpoch.current;
    let preview: ApplyPreview | null = null;
    try {
      preview = await invoke<ApplyPreview>("apply_preview", { id: p.id });
    } catch (err) {
      console.warn("apply_preview", err);
    }
    if (epoch !== applyEpoch.current) return;
    // Sem confirmação configurada: aplicar direto apenas na restauração integral
    // da mesma conta, sem avisos; demais origens sempre mostram o escopo.
    if (
      !confirmLoad &&
      !p.portable &&
      preview &&
      preview.full_restore &&
      !preview.cross_account &&
      preview.warnings.length === 0
    ) {
      void task(
        () => invoke("apply_profile", { id: p.id, autoBackup }),
        t("Perfil carregado"),
        { id: p.id, kind: "load" },
      );
      return;
    }
    setApplyPreview(preview);
    setApplying(p);
  }
  function closeApply() {
    ++applyEpoch.current;
    setApplying(null);
    setApplyPreview(null);
  }

  async function submitModal(event: FormEvent) {
    event.preventDefault();
    const clean = name.trim();
    if (!clean) return;
    const ok = await task(
      modal === "rename" && target
        ? () => invoke("rename_profile", { id: target.id, name: clean })
        : () => invoke("save_profile", { name: clean, id: null }),
      modal === "rename" ? t("Nome atualizado") : t("Perfil salvo"),
    );
    if (ok) setModal(null);
  }

  function showModal(kind: Modal, profile: Profile | null = null) {
    setTarget(profile);
    setName(profile?.name ?? "");
    setModal(kind);
  }

  function contextAction(action: Action | "import-file" | "import-code", id?: string) {
    const p = profiles.find((x) => x.id === id),
      entry = trashEntries.find((x) => x.profile.id === id);
    if (action === "profiles") {
      openProfiles();
      return;
    }
    if (action === "settings") {
      openSettings();
      return;
    }
    if (action === "trash") {
      openTrash("home");
      return;
    }
    if (action === "about") {
      openAbout();
      return;
    }
    if (busy || lock.current || sharing) return;
    switch (action) {
      case "new":
        showModal("create");
        break;
      case "import-file":
        void chooseImport();
        break;
      case "import-code":
        openCodeImport();
        break;
      case "share":
        if (p) openShare(p);
        break;
      case "rename":
        if (p) showModal("rename", p);
        break;
      case "delete":
        if (p) setDeleting(p);
        break;
      case "restore":
        if (entry) void restoreTrash([entry.profile.id]);
        break;
      case "purge":
        if (entry) setTrashConfirmation({ ids: [entry.profile.id], name: entry.profile.name });
        break;
      case "empty":
        if (trashEntries.length)
          setTrashConfirmation({ ids: trashEntries.map((e) => e.profile.id) });
        break;
    }
  }
  const recoveryPending = recovery?.state === "pending" ? recovery : null;
  const recoveryHasActions =
    !!recoveryPending &&
    (recoveryPending.can_restore_before ||
      recoveryPending.can_keep_current ||
      recoveryPending.can_complete_after);
  const recoveryFirstAction = recoveryPending?.can_restore_before
    ? "restore_before"
    : recoveryPending?.can_keep_current
      ? "keep_current"
      : "complete_after";
  const recoveryCanQuarantine =
    recovery?.state === "pending"
      ? recovery.can_quarantine
      : recovery?.state === "invalid"
        ? recovery.can_quarantine
        : false;
  return (
    <AppContextMenu
      page={page}
      busy={busy || sharing}
      hasTrash={trashEntries.length > 0}
      t={t}
      onAction={contextAction}
      onError={(e) => toast.error(errorText(e))}
    >
      <div className="ponkan-window">
        <TitleBar t={t} />
        <input
          ref={avatarInput}
          type="file"
          accept="image/png,image/jpeg,image/webp"
          hidden
          onChange={(event) => {
            const file = event.currentTarget.files?.[0];
            event.currentTarget.value = "";
            void changeAvatar(file);
          }}
        />
        <div
          className={`linear-shell ${theme === "dark" || (theme === "system" && matchMedia("(prefers-color-scheme: dark)").matches) ? "dark" : ""}`}
        >
          <aside className="linear-sidebar ponkan-sidebar-hidden" hidden>
            <div className="linear-brand">
              <img src={ponkanLogo} alt="pon//kan." draggable={false} />
            </div>
            <nav>
              <button className={page === "home" ? "selected" : ""} onClick={() => setPage("home")}>
                <House size={18} />
                {t("Início")}
              </button>
              <button
                className={page === "profiles" ? "selected" : ""}
                onClick={() => setPage("profiles")}
              >
                <Users size={18} />
                {t("Perfis")}
              </button>
              <button className={page === "settings" ? "selected" : ""} onClick={openSettings}>
                <Settings size={18} />
                {t("Configurações")}
              </button>
            </nav>
          </aside>
          <div className="ponkan-page-frame">
            {page !== "home" && (
              <Button
                variant="ghost"
                size="icon"
                className="ponkan-home-back"
                aria-label={t(backLabel)}
                title={t(backLabel)}
                onClick={() => setPage(backPage)}
              >
                <ArrowLeft size={18} />
              </Button>
            )}
            <main
              className={`linear-main ponkan-page${page === "home" ? " ponkan-home-page" : ""}${page === "profiles" && emptyProfiles ? " ponkan-empty-page" : ""}${page === "trash" && trashLoaded && trashEntries.length === 0 ? " ponkan-empty-page ponkan-trash-empty-page" : ""}`}
              key={page}
            >
              {page !== "home" && page !== "store" && (
                <header className="linear-header profiles-heading">
                  <h1>
                    {page === "profiles"
                      ? t("PERFIS")
                      : page === "trash"
                        ? t("Lixeira")
                        : t("Configurações")}
                  </h1>
                  {page !== "settings" && (
                    <div className="ponkan-profile-header-actions">
                      {page === "profiles" && profiles.length > 0 && (
                        <Button
                          className="new-profile-action"
                          disabled={busy}
                          onClick={() => showModal("create")}
                        >
                          <UserPlus size={16} /> {t("Novo perfil")}
                        </Button>
                      )}
                      {page === "profiles" && (
                        <Button
                            size="icon-lg"
                            variant="ghost"
                            className="ponkan-trash-shortcut"
                            aria-label={t("Lixeira")}
                            title={t("Lixeira")}
                            onClick={() => openTrash("profiles")}
                          >
                            <Trash2 size={21} />
                          </Button>
                      )}
                      <Button
                        size="icon-lg"
                        variant="ghost"
                        className="ponkan-settings-shortcut"
                        aria-label={t("Configurações")}
                        title={t("Configurações")}
                        onClick={openSettings}
                      >
                        <Settings size={21} />
                      </Button>
                    </div>
                  )}
                </header>
              )}
              {page === "home" ? (
                <HomePage
                  t={t}
                  language={language}
                  setLanguage={setLanguage}
                  openProfiles={openProfiles}
                  openStore={openStore}
                  openAbout={openAbout}
                  openSettings={openSettings}
                  listReady={listReady}
                  initializing={initializing}
                  profiles={profiles}
                  favoriteCount={favoriteCount}
                  lastSaved={lastSaved}
                />
              ) : page === "profiles" ? (
                emptyProfiles ? (
                  <Empty className="ponkan-empty-state">
                    <EmptyHeader>
                      <EmptyMedia>
                        <img
                          className="ponkan-theme-dark"
                          src={ponkanEmpty}
                          alt=""
                          draggable={false}
                        />
                        <img
                          className="ponkan-theme-light"
                          src={ponkanEmptyLight}
                          alt=""
                          draggable={false}
                        />
                      </EmptyMedia>
                      <EmptyTitle>{t("Nenhum perfil por aqui...")}</EmptyTitle>
                    </EmptyHeader>
                    <EmptyContent className="ponkan-empty-actions">
                      <Button disabled={busy} onClick={() => showModal("create")}>
                        <UserPlus size={16} /> {t("Novo perfil")}
                      </Button>
                      <div className="ponkan-import-actions">
                        <DropdownMenu>
                          <DropdownMenuTrigger asChild>
                            <Button variant="outline" disabled={busy}>
                              <FileUp size={16} /> {t("Importar")}
                            </Button>
                          </DropdownMenuTrigger>
                          <DropdownMenuContent align="end">
                            <DropdownMenuItem onSelect={() => void chooseImport()}>
                              <FileUp size={16} /> {t("Importar arquivo (.pkn)")}
                            </DropdownMenuItem>
                            <DropdownMenuItem onSelect={openCodeImport}>
                              <Link2 size={16} /> {t("Importar código")}
                            </DropdownMenuItem>
                          </DropdownMenuContent>
                        </DropdownMenu>
                      </div>
                    </EmptyContent>
                  </Empty>
                ) : (
                  <>
                    {profiles.length > 0 && (
                      <div className="linear-toolbar">
                        <label className="linear-search">
                          <Search size={16} />
                          <input
                            aria-label={t("Buscar perfil")}
                            placeholder={t("Buscar perfil...")}
                            value={query}
                            onChange={(e) => setQuery(e.target.value)}
                          />
                        </label>
                        <Select value={sort} onValueChange={setSort}>
                          <SelectTrigger
                            aria-label={t("Ordenar perfis")}
                            className="ponkan-sort-trigger"
                          >
                            <SelectValue />
                          </SelectTrigger>
                          <SelectContent>
                            <SelectItem value="az">
                              <ArrowDownAZ size={16} aria-hidden="true" />
                              {t("Nome (A – Z)")}
                            </SelectItem>
                            <SelectItem value="za">
                              <ArrowDownZA size={16} aria-hidden="true" />
                              {t("Nome (Z – A)")}
                            </SelectItem>
                            <SelectItem value="recent">
                              <Clock size={16} aria-hidden="true" />
                              {t("Mais recentes")}
                            </SelectItem>
                          </SelectContent>
                        </Select>
                        <div className="ponkan-import-actions">
                          <DropdownMenu>
                            <DropdownMenuTrigger asChild>
                              <Button variant="outline" disabled={busy}>
                                <FileUp size={16} /> {t("Importar")}
                              </Button>
                            </DropdownMenuTrigger>
                            <DropdownMenuContent align="end">
                              <DropdownMenuItem onSelect={() => void chooseImport()}>
                                <FileUp size={16} /> {t("Importar arquivo (.pkn)")}
                              </DropdownMenuItem>
                              <DropdownMenuItem onSelect={openCodeImport}>
                                <Link2 size={16} /> {t("Importar código")}
                              </DropdownMenuItem>
                            </DropdownMenuContent>
                          </DropdownMenu>
                        </div>
                      </div>
                    )}
                    <ItemGroup className="linear-list" aria-label={t("Perfis salvos")}>
                      {!initializing && profiles.length > 0 && visible.length === 0 && (
                        <div className="linear-empty">{t("Nenhum perfil encontrado.")}</div>
                      )}
                      {visible.map((profile) => {
                        const m = matches[profile.id];
                        // Importados/compartilhados não mostram indicador; durante operações, 'busy'.
                        const matchState: MatchState | null = profile.portable
                          ? null
                          : busy
                            ? "busy"
                            : (m?.state ?? null);
                        const matchReason =
                          !profile.portable && !busy && m?.reason
                            ? translateError(language, m.reason)
                            : null;
                        return (
                          <ProfileRow
                            key={profile.id}
                            profile={profile}
                            t={t}
                            favorite={favorites.includes(profile.id)}
                            matchState={matchState}
                            matchReason={matchReason}
                            avatar={avatars[profile.id]}
                            busy={busy}
                            operationKind={operation?.id === profile.id ? operation.kind : null}
                            loaded={loaded === profile.id}
                            onFavorite={() => toggleFavorite(profile.id)}
                            onApply={() => void requestApply(profile)}
                            onSave={() =>
                              confirmSave
                                ? setSaving(profile)
                                : void task(
                                    () =>
                                      invoke("save_profile", { id: profile.id, name: profile.name }),
                                    t("Perfil atualizado"),
                                    { id: profile.id, kind: "save" },
                                  )
                            }
                            onRename={() => showModal("rename", profile)}
                            onAvatarChange={() => chooseAvatar(profile.id)}
                            onAvatarClear={() => clearAvatar(profile.id)}
                            onShare={() => openShare(profile)}
                            onDelete={() => setDeleting(profile)}
                          />
                        );
                      })}
                      {leaving.map((p) => (
                        <Item
                          variant="outline"
                          className="linear-row ponkan-profile-item ponkan-leaving"
                          key={`leaving-${p.id}`}
                          aria-hidden="true"
                        >
                          <span className="profile-status-slot" />
                          <span className="favorite-action-placeholder" />
                          <ItemMedia>
                            <Avatar size="lg">
                              <AvatarFallback>
                                <Cat size={20} />
                              </AvatarFallback>
                            </Avatar>
                          </ItemMedia>
                          <ItemContent>
                            <ItemTitle>{p.name}</ItemTitle>
                          </ItemContent>
                        </Item>
                      ))}
                    </ItemGroup>
                  </>
                )
              ) : page === "trash" ? (
                <TrashPage
                  entries={trashEntries}
                  busy={busy}
                  loaded={trashLoaded}
                  language={language}
                  t={t}
                  restore={restoreTrash}
                  purge={purgeTrash}
                  confirmation={trashConfirmation}
                  setConfirmation={setTrashConfirmation}
                />
              ) : page === "store" ? (
                <StorePage t={t} language={language} />
              ) : (
                <SettingsPage
                  t={t}
                  theme={theme}
                  setTheme={setTheme}
                  language={language}
                  setLanguage={setLanguage}
                  confirmLoad={confirmLoad}
                  setConfirmLoad={setConfirmLoad}
                  confirmSave={confirmSave}
                  setConfirmSave={setConfirmSave}
                  autoBackup={autoBackup}
                  setAutoBackup={setAutoBackup}
                  desktop={desktop}
                  desktopBusy={desktopBusy}
                  updateDesktop={updateDesktop}
                  openTrash={openTrash}
                />
              )}
            </main>
          </div>
          <AlertDialog
            open={!!saving}
            onOpenChange={(open) => {
              if (!open && !busy) setSaving(null);
            }}
          >
            <AlertDialogContent>
              <AlertDialogHeader>
                <AlertDialogTitle className="ponkan-dialog-title">
                  <Save size={19} /> {t("Sobrescrever")} {saving?.name}?
                </AlertDialogTitle>
                <AlertDialogDescription>
                  {t("As configurações atuais substituirão o perfil salvo.")}
                </AlertDialogDescription>
              </AlertDialogHeader>
              <AlertDialogFooter>
                <AlertDialogCancel disabled={busy}>{t("Cancelar")}</AlertDialogCancel>
                <AlertDialogAction
                  disabled={busy}
                  onClick={(e) => {
                    e.preventDefault();
                    const p = saving;
                    if (p)
                      void task(
                        () => invoke("save_profile", { id: p.id, name: p.name }),
                        t("Perfil atualizado"),
                        { id: p.id, kind: "save" },
                      ).then((ok) => {
                        if (ok) setSaving(null);
                      });
                  }}
                >
                  {operation?.kind === "save" && <LoaderCircle size={16} className="ponkan-spin" />}
                  {t("Salvar")}
                </AlertDialogAction>
              </AlertDialogFooter>
            </AlertDialogContent>
          </AlertDialog>
          <Dialog
            open={modal !== null}
            onOpenChange={(open) => {
              if (!open && !busy) setModal(null);
            }}
          >
            <DialogContent closeLabel={t("Fechar")} className="sm:max-w-[390px]">
              <DialogHeader>
                <DialogTitle className="ponkan-dialog-title">
                  {modal === "rename" ? <Pencil size={19} /> : <UserPlus size={19} />}{" "}
                  {modal === "rename" ? t("Renomear perfil") : t("Salvar perfil")}
                </DialogTitle>
              </DialogHeader>
              <form onSubmit={(event) => void submitModal(event)} className="space-y-5">
                <Input
                  autoFocus
                  value={name}
                  maxLength={48}
                  onChange={(event) => setName(event.target.value)}
                  placeholder={t("Nome do perfil")}
                />
                <DialogFooter>
                  <Button
                    variant="outline"
                    type="button"
                    onClick={() => setModal(null)}
                    disabled={busy}
                  >
                    {t("Cancelar")}
                  </Button>
                  <Button type="submit" disabled={busy || !name.trim()}>
                    {modal === "rename" ? t("Renomear") : t("Salvar")}
                  </Button>
                </DialogFooter>
              </form>
            </DialogContent>
          </Dialog>

          <AlertDialog
            open={!!applying}
            onOpenChange={(open) => {
              if (!open && !busy) closeApply();
            }}
          >
            <AlertDialogContent className="ponkan-profile-modal sm:max-w-[420px]">
              <AlertDialogHeader>
                <AlertDialogTitle className="ponkan-dialog-title">
                  <Play size={19} /> {t("Aplicar")} {applying?.name}?
                </AlertDialogTitle>
                <AlertDialogDescription>
                  {t("Suas configurações serão atualizadas com as deste perfil.")}
                </AlertDialogDescription>
              </AlertDialogHeader>
              {applyPreview && applyPreview.warnings.length > 0 && (
                <ul className="ponkan-apply-warnings">
                  {applyPreview.warnings.map((warning) => (
                    <li key={warning}>{translateError(language, warning)}</li>
                  ))}
                </ul>
              )}
              <AlertDialogFooter className="ponkan-modal-footer">
                <AlertDialogCancel disabled={busy}>{t("Cancelar")}</AlertDialogCancel>
                <AlertDialogAction
                  disabled={busy}
                  onClick={(event) => {
                    event.preventDefault();
                    const p = applying;
                    if (p)
                      void task(
                        () => invoke("apply_profile", { id: p.id, autoBackup }),
                        t("Perfil carregado"),
                        { id: p.id, kind: "load" },
                      ).then((ok) => {
                        if (ok) closeApply();
                      });
                  }}
                >
                  {operation?.kind === "load" && <LoaderCircle size={16} className="ponkan-spin" />}
                  {t("Aplicar")}
                </AlertDialogAction>
              </AlertDialogFooter>
            </AlertDialogContent>
          </AlertDialog>

          <AlertDialog
            open={!!deleting}
            onOpenChange={(open) => {
              if (!open && !busy) setDeleting(null);
            }}
          >
            <AlertDialogContent>
              <AlertDialogHeader>
                <AlertDialogTitle className="ponkan-dialog-title ponkan-dialog-destructive">
                  <Trash2 size={19} /> {t("Excluir")} {deleting?.name}?
                </AlertDialogTitle>
                <AlertDialogDescription>
                  {t("O perfil será movido para a lixeira.")}
                </AlertDialogDescription>
              </AlertDialogHeader>
              <AlertDialogFooter>
                <AlertDialogCancel disabled={busy}>{t("Cancelar")}</AlertDialogCancel>
                <AlertDialogAction
                  disabled={busy}
                  onClick={(event) => {
                    event.preventDefault();
                    const p = deleting;
                    if (p)
                      void moveToTrash(p).then((ok) => {
                        if (ok) setDeleting(null);
                      });
                  }}
                >
                  {t("Excluir")}
                </AlertDialogAction>
              </AlertDialogFooter>
            </AlertDialogContent>
          </AlertDialog>
          <Dialog
            open={codeImport}
            onOpenChange={(open) => {
              if (!open && !busy) closeCodeImport();
            }}
          >
            <DialogContent closeLabel={t("Fechar")} className="sm:max-w-[390px]">
              <DialogHeader>
                <DialogTitle className="ponkan-dialog-title">
                  <Link2 size={19} /> {t("Importar código")}
                </DialogTitle>
              </DialogHeader>
              <form onSubmit={finishCodeImport} className="space-y-4">
                <div className="ponkan-code-input">
                  <Input
                    aria-label={t("Código do perfil")}
                    placeholder="pkn.Perfi!a8K2m7#"
                    value={shareCode}
                    onChange={(e) => setShareCode(e.target.value)}
                    autoComplete="off"
                    spellCheck={false}
                    maxLength={8704}
                    disabled={busy}
                  />
                  <Button
                    type="button"
                    variant="outline"
                    size="icon"
                    aria-label={t("Colar")}
                    title={t("Colar")}
                    disabled={busy || pastingCode}
                    onClick={() => void pasteCode()}
                  >
                    <Clipboard size={17} />
                  </Button>
                </div>
                <DialogFooter>
                  <Button variant="outline" type="button" disabled={busy} onClick={closeCodeImport}>
                    {t("Cancelar")}
                  </Button>
                  <Button type="submit" disabled={busy || !shareCode.trim()}>
                    {busy && <LoaderCircle size={16} className="ponkan-spin" />}
                    {t("Importar")}
                  </Button>
                </DialogFooter>
              </form>
            </DialogContent>
          </Dialog>
          <Dialog
            open={!!importPreview}
            onOpenChange={(open) => {
              if (!open) closeImport();
            }}
          >
            <DialogContent
              closeLabel={t("Fechar")}
              className="ponkan-profile-modal sm:max-w-[420px]"
            >
              <DialogHeader>
                <DialogTitle className="ponkan-dialog-title">
                  <FileUp size={19} /> {t("Importar perfil")}
                </DialogTitle>
              </DialogHeader>
              {importPreview && (
                <form onSubmit={finishImport} className="ponkan-modal-form">
                  <div className="ponkan-import-head">
                    <Avatar size="lg">
                      {importPreview.avatar && <AvatarImage src={importPreview.avatar} alt="" />}
                      <AvatarFallback>
                        <Cat size={20} />
                      </AvatarFallback>
                    </Avatar>
                    <div className="min-w-0">
                      <div className="ponkan-import-title">{importPreview.manifest.name}</div>
                      <div className="ponkan-import-format">
                        {importPreview.origin === "shared"
                          ? t("Código compartilhado")
                          : t("Arquivo .pkn")}
                      </div>
                    </div>
                  </div>
                  {importPreview.manifest.description && (
                    <div className="ponkan-modal-field">
                      <span className="ponkan-modal-label">{t("Descrição")}</span>
                      <p className="ponkan-import-description">
                        {importPreview.manifest.description}
                      </p>
                    </div>
                  )}
                  <label className="ponkan-modal-field">
                    <span className="ponkan-modal-label">{t("Nome do perfil")}</span>
                    <Input
                      className="ponkan-modal-input"
                      value={importName}
                      maxLength={48}
                      onChange={(e) => setImportName(e.target.value)}
                    />
                  </label>
                  {importPreview.duplicate && (
                    <p className="ponkan-modal-note">
                      {t("Já existe um perfil semelhante. Será criada uma cópia independente.")}
                    </p>
                  )}
                  <DialogFooter className="ponkan-modal-footer">
                    <Button variant="outline" type="button" disabled={busy} onClick={closeImport}>
                      {t("Cancelar")}
                    </Button>
                    <Button type="submit" disabled={busy || !importName.trim()}>
                      {busy && <LoaderCircle size={16} className="ponkan-spin" />}
                      {t("Importar perfil")}
                    </Button>
                  </DialogFooter>
                </form>
              )}
            </DialogContent>
          </Dialog>
          <Dialog
            open={!!shareTarget}
            onOpenChange={(open) => {
              if (!open && !sharing && !copyingCode && !copyingOffline) closeShare();
            }}
          >
            <DialogContent
              closeLabel={t("Fechar")}
              showCloseButton={!sharing && !copyingOffline}
              className="ponkan-profile-modal sm:max-w-[420px]"
            >
              <DialogHeader>
                <DialogTitle className="ponkan-dialog-title">
                  {generatedCode ? <Link2 size={19} /> : <Share2 size={19} />}{" "}
                  {t(generatedCode ? "Compartilhe seu perfil" : "Compartilhar perfil")}
                </DialogTitle>
              </DialogHeader>
              {generatedCode ? (
                <div className="ponkan-modal-form">
                  <div className="ponkan-code-row">
                    <Input
                      aria-label={t("Código de compartilhamento")}
                      value={generatedCode}
                      readOnly
                      onFocus={(e) => e.currentTarget.select()}
                      spellCheck={false}
                    />
                    <Button
                      type="button"
                      size="icon"
                      variant="outline"
                      aria-label={t("Copiar código")}
                      title={t("Copiar código")}
                      disabled={copyingCode}
                      onClick={() => void copyGeneratedCode()}
                    >
                      {copiedCode ? <Check size={17} /> : <Copy size={17} />}
                    </Button>
                  </div>
                  <p className="ponkan-code-notice">
                    <strong>{t("Não inclui:")}</strong>{" "}
                    {t(
                      "resolução, modo de exibição, monitor, taxa de atualização e atalhos personalizados.",
                    )}
                  </p>
                </div>
              ) : (
                <div className="ponkan-modal-form">
                  <div className="ponkan-share-options">
                    <button
                      type="button"
                      className="ponkan-action-option primary"
                      disabled={sharing || copyingOffline || busy || !shareTarget}
                      onClick={() => {
                        if (shareTarget) void generateShareCode(shareTarget);
                      }}
                    >
                      {sharing ? (
                        <LoaderCircle size={18} className="ponkan-action-icon ponkan-spin" />
                      ) : (
                        <Link2 size={18} className="ponkan-action-icon" />
                      )}
                      <span className="ponkan-action-text">
                        <span className="ponkan-action-title">{t("Gerar link")}</span>
                        <span className="ponkan-action-sub">{t("Público · Não expira")}</span>
                      </span>
                    </button>
                    <button
                      type="button"
                      className="ponkan-action-option"
                      disabled={sharing || copyingOffline || busy || !shareTarget}
                      onClick={() => {
                        if (shareTarget) {
                          const profile = shareTarget;
                          closeShare();
                          showExport(profile);
                        }
                      }}
                    >
                      <FileDown size={18} className="ponkan-action-icon" />
                      <span className="ponkan-action-text">
                        <span className="ponkan-action-title">
                          {t("Exportar arquivo (.pkn)")}
                        </span>
                        <span className="ponkan-action-sub">
                          {t("Mais completo, salvo no computador")}
                        </span>
                      </span>
                    </button>
                    <button
                      type="button"
                      className="ponkan-action-option"
                      disabled={sharing || copyingOffline || busy || !shareTarget}
                      onClick={() => {
                        if (shareTarget) void copyOfflineCode(shareTarget);
                      }}
                    >
                      {copyingOffline ? (
                        <LoaderCircle size={18} className="ponkan-action-icon ponkan-spin" />
                      ) : (
                        <Clipboard size={18} className="ponkan-action-icon" />
                      )}
                      <span className="ponkan-action-text">
                        <span className="ponkan-action-title">
                          {t("Copiar código offline")}
                        </span>
                        <span className="ponkan-action-sub">
                          {t("Sem publicar na internet")}
                        </span>
                      </span>
                    </button>
                  </div>
                  <p className="ponkan-privacy-note">
                    {t(
                      "O link gerado é público e não expira. Compartilhe apenas com pessoas de confiança.",
                    )}
                  </p>
                </div>
              )}
            </DialogContent>
          </Dialog>
          <Dialog
            open={!!exportTarget}
            onOpenChange={(open) => {
              if (!open && !busy) setExportTarget(null);
            }}
          >
            <DialogContent
              closeLabel={t("Fechar")}
              className="ponkan-profile-modal sm:max-w-[420px]"
            >
              <DialogHeader>
                <DialogTitle className="ponkan-dialog-title">
                  <FileDown size={19} /> {t("Exportar perfil")}
                </DialogTitle>
              </DialogHeader>
              <form onSubmit={finishExport} className="ponkan-modal-form">
                <div className="ponkan-import-title truncate">{exportTarget?.name}</div>
                <label className="ponkan-modal-field">
                  <span className="ponkan-modal-label">{t("Descrição (opcional)")}</span>
                  <textarea
                    className="ponkan-modal-textarea"
                    maxLength={512}
                    value={exportDescription}
                    onChange={(e) => setExportDescription(e.target.value)}
                  />
                </label>
                {!exportTarget?.shared && (
                  <p className="ponkan-modal-note">
                    {t(
                      "O arquivo inclui dados originais de configuração e pode conter identificadores da conta e do computador. Compartilhe somente com pessoas de confiança.",
                    )}
                  </p>
                )}
                <DialogFooter className="ponkan-modal-footer">
                  <Button
                    variant="outline"
                    type="button"
                    disabled={busy}
                    onClick={() => setExportTarget(null)}
                  >
                    {t("Cancelar")}
                  </Button>
                  <Button type="submit" disabled={busy}>
                    {busy && <LoaderCircle size={16} className="ponkan-spin" />}
                    {t("Exportar (.pkn)")}
                  </Button>
                </DialogFooter>
              </form>
            </DialogContent>
          </Dialog>
          <Dialog
            open={!!recovery}
            onOpenChange={(open) => {
              if (!open) closeRecovery();
            }}
          >
            <DialogContent
              closeLabel={t("Fechar")}
              showCloseButton={!recoveryBusy && !recoveryRetry}
              className="ponkan-profile-modal ponkan-recovery-dialog sm:max-w-[460px]"
            >
              {recoveryPending && recoveryHasActions ? (
                <>
                  <DialogHeader>
                    <DialogTitle className="ponkan-dialog-title">
                      <ShieldAlert size={19} /> {t("Recuperar configurações")}
                    </DialogTitle>
                    <DialogDescription className="ponkan-recovery-description">
                      <span>{t("A aplicação do perfil foi interrompida.")}</span>
                      <span>{t("Escolha quais configurações deseja manter.")}</span>
                    </DialogDescription>
                  </DialogHeader>
                  <div className="ponkan-recovery-actions">
                    {recoveryPending.can_restore_before && (
                      <button
                        type="button"
                        className={`ponkan-action-option${recoveryFirstAction === "restore_before" ? " primary" : ""}`}
                        disabled={recoveryBusy}
                        onClick={() => void resolveRecovery("restore_before")}
                      >
                        {recoveryBusy && recoveryAction === "restore_before" && (
                          <LoaderCircle size={18} className="ponkan-action-icon ponkan-spin" />
                        )}
                        <span className="ponkan-action-text">
                          <span className="ponkan-action-title">
                            {t("Restaurar configurações anteriores")}
                          </span>
                          <span className="ponkan-action-sub">
                            {t("Voltar às configurações de antes da aplicação.")}
                          </span>
                        </span>
                      </button>
                    )}
                    {recoveryPending.can_keep_current && (
                      <button
                        type="button"
                        className={`ponkan-action-option${recoveryFirstAction === "keep_current" ? " primary" : ""}`}
                        disabled={recoveryBusy}
                        onClick={() => setKeepConfirm(true)}
                      >
                        <span className="ponkan-action-text">
                          <span className="ponkan-action-title">
                            {t("Manter configurações atuais")}
                          </span>
                          <span className="ponkan-action-sub">
                            {t("Continuar com as configurações que estão no jogo.")}
                          </span>
                        </span>
                      </button>
                    )}
                    {!recoveryPending.can_keep_current && recoveryPending.can_complete_after && (
                      <button
                        type="button"
                        className={`ponkan-action-option${recoveryFirstAction === "complete_after" ? " primary" : ""}`}
                        disabled={recoveryBusy}
                        onClick={() => void resolveRecovery("complete_after")}
                      >
                        {recoveryBusy && recoveryAction === "complete_after" && (
                          <LoaderCircle size={18} className="ponkan-action-icon ponkan-spin" />
                        )}
                        <span className="ponkan-action-text">
                          <span className="ponkan-action-title">{t("Concluir aplicação")}</span>
                          <span className="ponkan-action-sub">
                            {t("Finalizar a aplicação com as configurações já gravadas.")}
                          </span>
                        </span>
                      </button>
                    )}
                  </div>
                  <div className="ponkan-recovery-later">
                    <Button variant="ghost" disabled={recoveryBusy} onClick={closeRecovery}>
                      {t("Mais tarde")}
                    </Button>
                  </div>
                </>
              ) : (
                <>
                  <DialogHeader>
                    <DialogTitle className="ponkan-dialog-title">
                      <ShieldAlert size={19} /> {t("Recuperação pendente")}
                    </DialogTitle>
                    <DialogDescription className="ponkan-recovery-description">
                      <span>{t("Não foi possível recuperar suas configurações.")}</span>
                      <span>{t("Tente novamente para voltar a usar seus perfis.")}</span>
                    </DialogDescription>
                  </DialogHeader>
                  {recoveryPending?.blocked && (
                    <p className="ponkan-recovery-blocked" role="status">
                      {recoveryBlockedText(recoveryPending.blocked)}
                    </p>
                  )}
                  <div className="ponkan-recovery-actions">
                    <button
                      type="button"
                      className="ponkan-action-option primary"
                      disabled={recoveryBusy || recoveryRetry}
                      onClick={() => void retryRecovery()}
                    >
                      {recoveryRetry && (
                        <LoaderCircle size={18} className="ponkan-action-icon ponkan-spin" />
                      )}
                      <span className="ponkan-action-text">
                        <span className="ponkan-action-title">{t("Tentar novamente")}</span>
                        <span className="ponkan-action-sub">
                          {t("Verificar se a recuperação já pode ser concluída.")}
                        </span>
                      </span>
                    </button>
                    <button
                      type="button"
                      className="ponkan-action-option"
                      disabled={recoveryBusy || recoveryRetry}
                      aria-expanded={recoveryHelp}
                      aria-controls="ponkan-recovery-help"
                      onClick={() => setRecoveryHelp((open) => !open)}
                    >
                      <span className="ponkan-action-text">
                        <span className="ponkan-action-title">{t("Como resolver?")}</span>
                        <span className="ponkan-action-sub">
                          {t("Veja o que fazer se o problema continuar.")}
                        </span>
                      </span>
                    </button>
                  </div>
                  {recoveryHelp && (
                    <section id="ponkan-recovery-help" className="ponkan-recovery-help">
                      <h3>{t("Como voltar a usar seus perfis")}</h3>
                      <ol className="ponkan-recovery-steps">
                        <li>
                          <span className="ponkan-step-number">1</span>
                          <div>
                            <div className="ponkan-step-title">{t("Feche o VALORANT")}</div>
                            <p className="ponkan-step-text">
                              {t("Mantenha o Riot Client aberto e conectado.")}
                            </p>
                          </div>
                        </li>
                        <li>
                          <span className="ponkan-step-number">2</span>
                          <div>
                            <div className="ponkan-step-title">
                              {t("Clique em Tentar novamente")}
                            </div>
                            <p className="ponkan-step-text">
                              {t("O app vai verificar suas configurações.")}
                            </p>
                          </div>
                        </li>
                        <li>
                          <span className="ponkan-step-number">3</span>
                          <div>
                            <div className="ponkan-step-title">{t("Se ainda não funcionar")}</div>
                            <p className="ponkan-step-text">
                              {t("Copie as informações do erro para pedir ajuda.")}
                            </p>
                          </div>
                        </li>
                      </ol>
                      <Button
                        variant="outline"
                        className="ponkan-help-copy"
                        onClick={() => void copyRecoveryInfo()}
                      >
                        <Copy size={15} /> {t("Copiar informações do erro")}
                      </Button>
                    </section>
                  )}
                  {recoveryCanQuarantine && (
                    <div className="ponkan-recovery-quarantine">
                      <p>
                        {t(
                          "Se nada funcionar, guarde os dados da recuperação em quarentena. As configurações atuais do jogo não são alteradas.",
                        )}
                      </p>
                      <Button
                        variant="outline"
                        className="ponkan-quarantine-button"
                        disabled={recoveryBusy || recoveryRetry}
                        onClick={() => setQuarantineConfirm(true)}
                      >
                        <Archive size={15} /> {t("Guardar dados em quarentena")}
                      </Button>
                    </div>
                  )}
                  <div className="ponkan-recovery-later">
                    <Button
                      variant="ghost"
                      disabled={recoveryBusy || recoveryRetry}
                      onClick={closeRecovery}
                    >
                      {t("Mais tarde")}
                    </Button>
                  </div>
                </>
              )}
            </DialogContent>
          </Dialog>
          <AlertDialog
            open={keepConfirm}
            onOpenChange={(open) => {
              if (!recoveryBusy) setKeepConfirm(open);
            }}
          >
            <AlertDialogContent className="ponkan-profile-modal sm:max-w-[420px]">
              <AlertDialogHeader>
                <AlertDialogTitle className="ponkan-dialog-title">
                  <ShieldAlert size={19} /> {t("Manter configurações atuais?")}
                </AlertDialogTitle>
                <AlertDialogDescription className="ponkan-keep-description">
                  {t("Suas")} <strong>{t("configurações atuais")}</strong>{" "}
                  {t("serão mantidas. Os")} <strong>{t("dados da recuperação")}</strong>{" "}
                  {t("ficarão guardados.")}
                </AlertDialogDescription>
              </AlertDialogHeader>
              <AlertDialogFooter className="ponkan-modal-footer">
                <AlertDialogCancel disabled={recoveryBusy}>{t("Cancelar")}</AlertDialogCancel>
                <AlertDialogAction
                  disabled={recoveryBusy}
                  onClick={(event) => {
                    event.preventDefault();
                    void resolveRecovery("keep_current");
                  }}
                >
                  {recoveryBusy && recoveryAction === "keep_current" && (
                    <LoaderCircle size={16} className="ponkan-spin" />
                  )}
                  {t("Manter")}
                </AlertDialogAction>
              </AlertDialogFooter>
            </AlertDialogContent>
          </AlertDialog>
          <AlertDialog
            open={quarantineConfirm}
            onOpenChange={(open) => {
              if (!recoveryBusy) setQuarantineConfirm(open);
            }}
          >
            <AlertDialogContent className="ponkan-profile-modal sm:max-w-[420px]">
              <AlertDialogHeader>
                <AlertDialogTitle className="ponkan-dialog-title">
                  <Archive size={19} /> {t("Guardar dados em quarentena?")}
                </AlertDialogTitle>
                <AlertDialogDescription>
                  {t(
                    "Os dados da recuperação serão movidos para uma pasta separada e mantidos. As configurações atuais do jogo não serão alteradas.",
                  )}
                </AlertDialogDescription>
              </AlertDialogHeader>
              <AlertDialogFooter className="ponkan-modal-footer">
                <AlertDialogCancel disabled={recoveryBusy}>{t("Cancelar")}</AlertDialogCancel>
                <AlertDialogAction
                  disabled={recoveryBusy}
                  onClick={(event) => {
                    event.preventDefault();
                    void resolveRecovery("quarantine");
                  }}
                >
                  {recoveryBusy && recoveryAction === "quarantine" && (
                    <LoaderCircle size={16} className="ponkan-spin" />
                  )}
                  {t("Guardar em quarentena")}
                </AlertDialogAction>
              </AlertDialogFooter>
            </AlertDialogContent>
          </AlertDialog>
          <Dialog open={aboutOpen} onOpenChange={setAboutOpen}>
            <DialogContent
              closeLabel={t("Fechar")}
              showCloseButton={false}
              className="ponkan-about-dialog"
            >
              <DialogHeader className="ponkan-about-header">
                <DialogTitle className="ponkan-dialog-title ponkan-about-title">
                  <span className="ponkan-about-info" aria-hidden="true">
                    i
                  </span>{" "}
                  {t("Sobre")}
                </DialogTitle>
                <DialogClose asChild>
                  <button
                    type="button"
                    className="ponkan-about-close"
                    aria-label={t("Fechar")}
                    title={t("Fechar")}
                  >
                    <X size={16} strokeWidth={1.7} />
                  </button>
                </DialogClose>
              </DialogHeader>
              <div className="ponkan-about-brand">
                <img src={ponkanLogoLight} alt="pon//kan." draggable={false} />
                <div className="ponkan-about-version">
                  <span className="ponkan-about-stage">{RELEASE_STAGE}</span>
                  {appVersion && <span className="ponkan-about-number">v{appVersion}</span>}
                </div>
              </div>
              <div className="ponkan-about-description-block">
                <p>
                  {t("Ponkan é")}{" "}
                  <strong className="ponkan-about-accent">
                    {t("gratuito e de código aberto")}
                  </strong>
                  {t(
                    ". Salve, aplique e compartilhe perfis de configuração do VALORANT e consulte as ofertas da sua loja.",
                  )}
                </p>
              </div>
              <section className="ponkan-about-legal">
                <p>
                  {t("Este é um")} <strong>{t("projeto independente")}</strong>
                  {", "}
                  <strong>{t("sem endosso da Riot Games")}</strong>.
                </p>
                <p>
                  {t(
                    "Não representa as opiniões da empresa nem das pessoas oficialmente envolvidas na produção ou administração de suas propriedades.",
                  )}
                </p>
                <p>
                  <strong>VALORANT</strong>
                  {t(
                    " e demais propriedades associadas são marcas comerciais ou registradas da Riot Games, Inc.",
                  )}
                </p>
              </section>
              <footer className="ponkan-about-footer">
                <a
                  className="ponkan-about-github"
                  href="https://github.com/rfpupo/ponkan"
                  title="GitHub"
                  aria-label={t("Abrir repositório no GitHub")}
                  onClick={(event) => {
                    event.preventDefault();
                    void openGithub();
                  }}
                >
                  <svg viewBox="0 0 16 16" fill="currentColor" aria-hidden="true">
                    <path d="M8 0C3.58 0 0 3.58 0 8c0 3.54 2.29 6.53 5.47 7.59.4.07.55-.17.55-.38 0-.19-.01-.82-.01-1.49-2.01.37-2.53-.49-2.69-.94-.09-.23-.48-.94-.82-1.13-.28-.15-.68-.52-.01-.53.63-.01 1.08.58 1.23.82.72 1.21 1.87.87 2.33.66.07-.52.28-.87.51-1.07-1.78-.2-3.64-.89-3.64-3.95 0-.87.31-1.59.82-2.15-.08-.2-.36-1.02.08-2.12 0 0 .67-.21 2.2.82A7.65 7.65 0 0 1 8 3.86c.68 0 1.36.09 2 .27 1.53-1.04 2.2-.82 2.2-.82.44 1.1.16 1.92.08 2.12.51.56.82 1.27.82 2.15 0 3.07-1.87 3.75-3.65 3.95.29.25.54.73.54 1.48 0 1.07-.01 1.93-.01 2.2 0 .21.15.46.55.38A8.013 8.013 0 0 0 16 8c0-4.42-3.58-8-8-8Z" />
                  </svg>
                  <span>/rfpupo/ponkan</span>
                </a>
              </footer>
            </DialogContent>
          </Dialog>
          <Toaster richColors position="bottom-right" />
        </div>
      </div>
    </AppContextMenu>
  );
}

export default App;
