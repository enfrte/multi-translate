import { invoke } from "@tauri-apps/api/core";
import type {
  AddOutcome,
  AddValue,
  AppInfo,
  AppState,
  CommandError,
  ErrorLogs,
  TranslationResult,
} from "./types";

export function normalizeError(error: unknown): CommandError {
  if (error && typeof error === "object") {
    const candidate = error as Partial<CommandError>;
    if (typeof candidate.message === "string") {
      return {
        code: typeof candidate.code === "string" ? candidate.code : "error",
        message: candidate.message,
        path: candidate.path,
        key: candidate.key,
        line: candidate.line,
        column: candidate.column,
      };
    }
  }
  if (error instanceof Error) {
    return { code: "error", message: error.message };
  }
  return { code: "error", message: String(error) };
}

async function call<T>(
  command: string,
  args?: Record<string, unknown>,
): Promise<T> {
  try {
    return await invoke<T>(command, args);
  } catch (error) {
    throw normalizeError(error);
  }
}

export function getAppState(): Promise<AppState> {
  return call("get_app_state");
}

export function getAppInfo(): Promise<AppInfo> {
  return call("get_app_info");
}

export function linkFile(
  path: string,
  languageCode: string,
  flagCountryCode: string,
): Promise<AppState> {
  return call("link_file", { path, languageCode, flagCountryCode });
}

export function relinkFile(
  oldPath: string,
  newPath: string,
): Promise<AppState> {
  return call("relink_file", { oldPath, newPath });
}

export function unlinkFile(path: string): Promise<AppState> {
  return call("unlink_file", { path });
}

export function reloadFile(path: string): Promise<AppState> {
  return call("reload_file", { path });
}

export function setSourceFile(path: string): Promise<AppState> {
  return call("set_source_file", { path });
}

export function saveTranslation(
  path: string,
  key: string,
  value: string,
): Promise<AppState> {
  return call("save_translation", { path, key, value });
}

export function addTranslation(
  key: string,
  values: AddValue[],
): Promise<AddOutcome> {
  return call("add_translation", { key, values });
}

export function translateText(
  text: string,
  from: string,
  to: string,
): Promise<TranslationResult> {
  return call("translate_text", { text, from, to });
}

export function updateSettings(
  contactEmail: string | null,
  pageSize: number,
): Promise<AppState> {
  return call("update_settings", { contactEmail, pageSize });
}

export function updateFileMeta(
  path: string,
  languageCode: string,
  flagCountryCode: string,
): Promise<AppState> {
  return call("update_file_meta", { path, languageCode, flagCountryCode });
}

export function getErrorLogs(): Promise<ErrorLogs> {
  return call("get_error_logs");
}

export function openLog(path: string): Promise<void> {
  return call("open_log", { path });
}

export function openLogFolder(): Promise<void> {
  return call("open_log_folder");
}

export function openUrl(url: string): Promise<void> {
  return call("open_url", { url });
}
