import { toast } from "sonner";
import { readLanguage, translate } from "./i18n";

const PREFIX = "ponkan-avatar:";
export function loadProfileImage(id: string): string | undefined {
  try {
    const value = localStorage.getItem(PREFIX + id);
    return value?.startsWith("data:image/jpeg;base64,") ? value : undefined;
  } catch {
    return undefined;
  }
}
export function removeProfileImage(id: string) {
  try {
    localStorage.removeItem(PREFIX + id);
  } catch {
    // Storage indisponível: nada a remover.
  }
}
function isQuotaError(err: unknown): boolean {
  return (
    err instanceof DOMException &&
    (err.name === "QuotaExceededError" ||
      err.name === "NS_ERROR_DOM_QUOTA_REACHED" ||
      err.code === 22 ||
      err.code === 1014)
  );
}
/** A6: quota cheia vira aviso, nunca exceção não tratada. */
export function storeProfileImageValue(id: string, value: string): boolean {
  try {
    localStorage.setItem(PREFIX + id, value);
    return true;
  } catch (err) {
    if (isQuotaError(err)) {
      toast.warning(
        translate(
          readLanguage(),
          "Não foi possível salvar a imagem: o armazenamento local está cheio.",
        ),
      );
      return false;
    }
    throw err;
  }
}
export async function saveProfileImage(id: string, file: File): Promise<string | null> {
  if (
    !["image/png", "image/jpeg", "image/webp"].includes(file.type) ||
    file.size > 10 * 1024 * 1024
  ) {
    throw new Error("Escolha uma imagem PNG, JPEG ou WebP de até 10 MB.");
  }
  const bitmap = await createImageBitmap(file);
  try {
    const canvas = document.createElement("canvas");
    canvas.width = canvas.height = 128;
    const ctx = canvas.getContext("2d");
    if (!ctx) throw new Error("Não foi possível preparar a imagem.");
    const side = Math.min(bitmap.width, bitmap.height);
    ctx.fillStyle = "#0c0c0c";
    ctx.fillRect(0, 0, 128, 128);
    ctx.drawImage(
      bitmap,
      (bitmap.width - side) / 2,
      (bitmap.height - side) / 2,
      side,
      side,
      0,
      0,
      128,
      128,
    );
    const value = canvas.toDataURL("image/jpeg", 0.86);
    return storeProfileImageValue(id, value) ? value : null;
  } finally {
    bitmap.close();
  }
}