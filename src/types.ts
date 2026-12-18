export type Profile = {
  id: string;
  name: string;
  updated_at: string;
  portable?: boolean;
  shared?: boolean;
  author?: string;
  description?: string;
  /** PUUID da conta de origem (nativo); ausente em perfis portáteis/legados. */
  source_subject?: string | null;
};
export type PknPreview = {
  manifest: { name: string; author?: string; description?: string; updated_at: string };
  edited: boolean;
  duplicate: boolean;
  suggested_name: string;
  avatar?: string | null;
  /** Contrato §1.5 (aditivo; ausente em backends antigos). */
  origin?: "imported" | "shared";
  inventory?: {
    cloud_fields: number;
    video_fields: number;
    categories: string[];
    resolution: { width: number; height: number } | null;
    display_mode: string | null;
    includes_bindings: boolean;
    excluded: string[];
  };
  duplicate_of?: string | null;
};
/** Contrato §3 — escopo honesto da aplicação por origem. */
export type ApplyPreview = {
  kind: "native" | "imported" | "shared";
  cross_account: boolean;
  full_restore: boolean;
  includes_video: boolean;
  resolution: { width: number; height: number } | null;
  /** Chaves i18n pt-BR literais. */
  warnings: string[];
};
/** Contrato §1.6 — indicador de perfil ativo explicável. */
export type MatchState =
  | "match"
  | "partial"
  | "divergent"
  | "unknown"
  | "unavailable"
  | "busy";
export type ProfileMatch = { id: string; state: MatchState; reason: string | null };
/** Contrato §1.2 — recuperação assistida de aplicação interrompida. */
export type RecoveryStatus =
  | { state: "none" }
  | {
      state: "pending";
      classification: "before" | "after" | "ambiguous";
      subject: string;
      config_present: boolean;
      backup_available: boolean;
      can_restore_before: boolean;
      can_complete_after: boolean;
      can_keep_current: boolean;
      can_quarantine: boolean;
      blocked: string | null;
      detail: string;
    }
  | { state: "invalid"; detail: string; can_quarantine: boolean };
export type RecoveryAction = "restore_before" | "complete_after" | "keep_current" | "quarantine";
/** Contrato §1.5 — divulgação de escopo do compartilhamento. */
export type SharePreview = {
  settings_count: number;
  video_count: number;
  excluded: string[];
  includes_resolution: false;
};
export type Modal = "create" | "rename" | null;
export type DesktopPrefs = {
  autostart: boolean;
  start_minimized: boolean;
  close_to_tray: boolean;
  retention_days: number;
  language: string;
};
export type MainPage = "home" | "profiles" | "trash" | "settings" | "store";
export type TrashEntry = {
  profile: Profile;
  deleted_at: string;
  avatar?: string | null;
  favorite: boolean;
};
export type TrashConfirmation = { ids: string[]; name?: string };