import { tick } from "svelte";
import { open } from "@tauri-apps/plugin-dialog";
import * as api from "./api";
import { normalizeError } from "./api";
import { dialogs, type AlertLink } from "./dialogs.svelte";
import type {
  AddValue,
  AppInfo,
  AppState,
  Entry,
  ErrorLogs,
  FileStatus,
  FileWriteResult,
  LinkedFileView,
} from "./types";

type ToastKind = "error" | "success" | "info";

function cssEscape(value: string): string {
  if (typeof CSS !== "undefined" && typeof CSS.escape === "function") {
    return CSS.escape(value);
  }
  return value.replace(/["\\]/g, "\\$&");
}

class AppStore {
  state = $state<AppState | null>(null);
  info = $state<AppInfo | null>(null);
  loading = $state(true);
  refreshing = $state(false);
  fatalError = $state<string | null>(null);
  search = $state("");
  expandedKeys = $state<string[]>([]);
  toast = $state<{ message: string; kind: ToastKind } | null>(null);
  private toastTimer: ReturnType<typeof setTimeout> | undefined;

  get linkedFiles(): LinkedFileView[] {
    return this.state?.linkedFiles ?? [];
  }

  get sourceFile(): LinkedFileView | null {
    if (!this.state?.sourcePath) return null;
    return (
      this.state.linkedFiles.find(
        (file) => file.path === this.state?.sourcePath,
      ) ?? null
    );
  }

  get sourceEntries(): Entry[] {
    return this.sourceFile?.entries ?? [];
  }

  get rows(): Entry[] {
    const source = this.sourceFile;
    if (!source || source.status !== "ok") return [];
    const query = this.search.trim().toLocaleLowerCase();
    if (!query) return source.entries;

    return source.entries.filter((entry) => {
      if (entry.key.toLocaleLowerCase().includes(query)) return true;
      return this.linkedFiles.some((file) => {
        if (file.status !== "ok") return false;
        const value =
          file.entries.find((candidate) => candidate.key === entry.key)?.value ??
          "";
        return value.toLocaleLowerCase().includes(query);
      });
    });
  }

  async init(): Promise<boolean> {
    this.loading = true;
    this.fatalError = null;
    try {
      const [state, info] = await Promise.all([
        api.getAppState(),
        api.getAppInfo().catch(() => null),
      ]);
      this.state = state;
      this.info = info;
      if (state.settingsWarning) {
        this.showToast(state.settingsWarning, "error");
      }
      return state.linkedFiles.length === 0;
    } catch (error) {
      this.fatalError = normalizeError(error).message;
      return false;
    } finally {
      this.loading = false;
    }
  }

  applyState(state: AppState) {
    this.state = state;
  }

  showToast(message: string, kind: ToastKind = "info") {
    this.toast = { message, kind };
    if (this.toastTimer) clearTimeout(this.toastTimer);
    this.toastTimer = setTimeout(() => {
      this.toast = null;
    }, 4500);
  }

  async pickJsonFile(): Promise<string | null> {
    const selected = await open({
      multiple: false,
      directory: false,
      filters: [{ name: "JSON translation files", extensions: ["json"] }],
    });
    return typeof selected === "string" ? selected : null;
  }

  async linkFile(
    path: string,
    languageCode: string,
    flagCountryCode: string,
  ): Promise<void> {
    this.applyState(await api.linkFile(path, languageCode, flagCountryCode));
  }

  async relink(oldPath: string): Promise<void> {
    try {
      const newPath = await this.pickJsonFile();
      if (!newPath) return;
      this.applyState(await api.relinkFile(oldPath, newPath));
      this.showToast("Translation file relinked", "success");
    } catch (error) {
      this.showToast(normalizeError(error).message, "error");
    }
  }

  async remove(path: string): Promise<void> {
    const file = this.linkedFiles.find((candidate) => candidate.path === path);
    const ok = await dialogs.confirm({
      title: "Remove linked file?",
      message: `Remove ${file?.languageCode.toUpperCase() ?? "this file"} from the linked files? The file on disk is not deleted.`,
      confirmLabel: "Remove",
      danger: true,
    });
    if (!ok) return;
    try {
      this.applyState(await api.unlinkFile(path));
      this.showToast("File removed from the linked list", "success");
    } catch (error) {
      this.showToast(normalizeError(error).message, "error");
    }
  }

  async refresh(): Promise<void> {
    if (this.refreshing || this.linkedFiles.length === 0) return;
    this.refreshing = true;
    try {
      this.applyState(await api.getAppState());
      this.showToast("Reloaded from disk", "success");
    } catch (error) {
      this.showToast(normalizeError(error).message, "error");
    } finally {
      this.refreshing = false;
    }
  }

  async reload(path: string): Promise<void> {
    try {
      this.applyState(await api.reloadFile(path));
      const file = this.linkedFiles.find((candidate) => candidate.path === path);
      if (file?.status === "ok") {
        this.showToast("File reloaded", "success");
      } else {
        this.showToast(file?.error ?? "The file is still not valid", "error");
      }
    } catch (error) {
      this.showToast(normalizeError(error).message, "error");
    }
  }

  async setSource(path: string): Promise<void> {
    try {
      this.applyState(await api.setSourceFile(path));
      this.showToast("Source file changed", "success");
    } catch (error) {
      this.showToast(normalizeError(error).message, "error");
    }
  }

  async updateEmail(email: string | null): Promise<void> {
    try {
      this.applyState(await api.updateContactEmail(email));
      this.showToast("Settings saved", "success");
    } catch (error) {
      this.showToast(normalizeError(error).message, "error");
      throw error;
    }
  }

  async updateFileMeta(
    path: string,
    languageCode: string,
    flagCountryCode: string,
  ): Promise<void> {
    try {
      this.applyState(
        await api.updateFileMeta(path, languageCode, flagCountryCode),
      );
    } catch (error) {
      this.showToast(normalizeError(error).message, "error");
    }
  }

  async saveValue(path: string, key: string, value: string): Promise<void> {
    this.applyState(await api.saveTranslation(path, key, value));
  }

  translate(text: string, from: string, to: string) {
    return api.translateText(text, from, to);
  }

  confirm(options: Parameters<typeof dialogs.confirm>[0]) {
    return dialogs.confirm(options);
  }

  alert(title: string, message: string, links?: AlertLink[]) {
    return dialogs.alert(title, message, links);
  }

  async addKey(key: string, values: AddValue[]): Promise<FileWriteResult[]> {
    const outcome = await api.addTranslation(key, values);
    this.applyState(outcome.state);
    return outcome.results;
  }

  async openLogFolder(): Promise<void> {
    try {
      await api.openLogFolder();
    } catch (error) {
      this.showToast(normalizeError(error).message, "error");
    }
  }

  async errorLogs(): Promise<ErrorLogs | null> {
    try {
      const logs = await api.getErrorLogs();
      if (logs.today) {
        await api.openLog(logs.today);
        return null;
      }
      return logs;
    } catch (error) {
      this.showToast(normalizeError(error).message, "error");
      return null;
    }
  }

  isExpanded(key: string): boolean {
    return this.expandedKeys.includes(key);
  }

  toggleExpanded(key: string) {
    this.expandedKeys = this.isExpanded(key)
      ? this.expandedKeys.filter((candidate) => candidate !== key)
      : [...this.expandedKeys, key];
  }

  async revealKey(key: string) {
    this.search = "";
    if (!this.isExpanded(key)) {
      this.expandedKeys = [...this.expandedKeys, key];
    }
    await tick();
    const element = document.querySelector<HTMLElement>(
      `[data-key="${cssEscape(key)}"]`,
    );
    if (!element) return;
    element.scrollIntoView({ behavior: "smooth", block: "center" });
    element.classList.add("row-flash");
    setTimeout(() => element.classList.remove("row-flash"), 1500);
  }

  fileStatus(path: string): FileStatus {
    return (
      this.linkedFiles.find((file) => file.path === path)?.status ?? "missing"
    );
  }
}

export const app = new AppStore();
