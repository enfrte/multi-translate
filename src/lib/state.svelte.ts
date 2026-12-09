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

/** Minimum trimmed query length required before search filtering runs. */
const MIN_SEARCH_LENGTH = 2;

/** Per-file lookup index built once per app state. */
interface IndexedFile {
  byKey: Map<string, { value: string; lower: string }>;
}

interface IndexedRow {
  entry: Entry;
  keyLower: string;
  /** Lowercased values aligned with the readable files; empty when absent. */
  valueLowers: string[];
}

interface SearchIndex {
  rows: IndexedRow[];
}

function filterIndexedRows(index: SearchIndex, query: string): Entry[] {
  const rows: Entry[] = [];
  outer: for (const row of index.rows) {
    if (row.keyLower.includes(query)) {
      rows.push(row.entry);
      continue;
    }
    for (const value of row.valueLowers) {
      if (value.includes(query)) {
        rows.push(row.entry);
        continue outer;
      }
    }
  }
  return rows;
}

function cssEscape(value: string): string {
  if (typeof CSS !== "undefined" && typeof CSS.escape === "function") {
    return CSS.escape(value);
  }
  return value.replace(/["\\]/g, "\\$&");
}

class AppStore {
  // The whole state object is replaced on every load, so a non-proxied raw
  // state avoids deep proxying of every entry while still being reactive.
  state = $state.raw<AppState | null>(null);
  info = $state<AppInfo | null>(null);
  loading = $state(true);
  refreshing = $state(false);
  fatalError = $state<string | null>(null);
  search = $state("");
  page = $state(1);
  expandedKeys = $state<string[]>([]);
  toast = $state<{ message: string; kind: ToastKind } | null>(null);
  private toastTimer: ReturnType<typeof setTimeout> | undefined;
  private fileCache: { state: AppState | null; files: Map<string, IndexedFile> } | null =
    null;
  private indexCache: { state: AppState | null; index: SearchIndex } | null =
    null;
  private rowsCache: {
    state: AppState | null;
    search: string;
    rows: Entry[];
  } | null = null;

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
    // Read reactive fields first so the cached result is invalidated when the
    // app state or the query changes.
    const state = this.state;
    const search = this.search;
    const cached = this.rowsCache;
    if (cached && cached.state === state && cached.search === search) {
      return cached.rows;
    }

    const query = search.trim().toLocaleLowerCase();
    let rows: Entry[];
    if (query.length < MIN_SEARCH_LENGTH) {
      // Don't build the search index until a real query is entered.
      const source = this.sourceFile;
      rows = source?.status === "ok" ? source.entries : [];
    } else {
      rows = filterIndexedRows(this.searchIndex(), query);
    }

    this.rowsCache = { state, search, rows };
    return rows;
  }

  /** Looks up a value without scanning the file's entry list. */
  valueFor(path: string, key: string): string | null {
    return this.fileIndex(path)?.byKey.get(key)?.value ?? null;
  }

  private fileIndex(path: string): IndexedFile | null {
    const state = this.state;
    let cache = this.fileCache;
    if (!cache || cache.state !== state) {
      cache = { state, files: new Map() };
      this.fileCache = cache;
    }

    const existing = cache.files.get(path);
    if (existing) return existing;

    const file = state?.linkedFiles.find((candidate) => candidate.path === path);
    if (!file || file.status !== "ok") return null;

    const byKey = new Map<string, { value: string; lower: string }>();
    for (const entry of file.entries) {
      byKey.set(entry.key, {
        value: entry.value,
        lower: entry.value.toLocaleLowerCase(),
      });
    }
    const index: IndexedFile = { byKey };
    cache.files.set(path, index);
    return index;
  }

  private searchIndex(): SearchIndex {
    const state = this.state;
    if (this.indexCache && this.indexCache.state === state) {
      return this.indexCache.index;
    }

    const rows: IndexedRow[] = [];

    if (state) {
      const readable = state.linkedFiles.filter((file) => file.status === "ok");
      const fileIndexes = readable.map((file) => this.fileIndex(file.path));
      const source = state.linkedFiles.find(
        (file) => file.path === state.sourcePath,
      );
      if (source && source.status === "ok") {
        for (const entry of source.entries) {
          rows.push({
            entry,
            keyLower: entry.key.toLocaleLowerCase(),
            valueLowers: fileIndexes.map(
              (index) => index?.byKey.get(entry.key)?.lower ?? "",
            ),
          });
        }
      }
    }

    const index: SearchIndex = { rows };
    this.indexCache = { state, index };
    return index;
  }

  /** Configured page size; `0` means pagination is disabled. */
  get pageSize(): number {
    return this.state?.pageSize ?? 100;
  }

  get totalPages(): number {
    const size = this.pageSize;
    if (size <= 0) return 1;
    return Math.max(1, Math.ceil(this.rows.length / size));
  }

  get currentPage(): number {
    return Math.min(Math.max(1, this.page), this.totalPages);
  }

  get pageRows(): Entry[] {
    const size = this.pageSize;
    const rows = this.rows;
    if (size <= 0) return rows;
    const start = (this.currentPage - 1) * size;
    return rows.slice(start, start + size);
  }

  setSearch(value: string) {
    this.search = value;
    this.page = 1;
  }

  setPage(value: number) {
    this.page = Math.min(Math.max(1, value), this.totalPages);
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
    const previousSource = this.state?.sourcePath ?? null;
    this.state = state;
    if (previousSource !== state.sourcePath) {
      this.page = 1;
    } else {
      this.page = Math.min(Math.max(1, this.page), this.totalPages);
    }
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

  async updateSettings(email: string | null, pageSize: number): Promise<void> {
    try {
      this.applyState(await api.updateSettings(email, pageSize));
      this.page = 1;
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
    this.setSearch("");
    const index = this.rows.findIndex((entry) => entry.key === key);
    const size = this.pageSize;
    this.page = size > 0 && index >= 0 ? Math.floor(index / size) + 1 : 1;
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
