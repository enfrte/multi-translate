export type FileStatus = "ok" | "missing" | "invalid";

export interface Entry {
  key: string;
  value: string;
  /** Comment keys that group this entry, outermost first. */
  group: string[];
}

export interface LinkedFileView {
  path: string;
  languageCode: string;
  flagCountryCode: string;
  status: FileStatus;
  error: string | null;
  errorLine: number | null;
  errorColumn: number | null;
  entries: Entry[];
  duplicateKeys: string[];
  isSource: boolean;
}

export interface KeyReportFile {
  path: string;
  status: FileStatus;
  missing: string[];
  extra: string[];
  duplicateKeys: string[];
  error: string | null;
}

export interface KeyReport {
  sourcePath: string | null;
  sourceStatus: FileStatus;
  sourceError: string | null;
  files: KeyReportFile[];
  hasIssues: boolean;
}

export interface AppState {
  linkedFiles: LinkedFileView[];
  sourcePath: string | null;
  keyReport: KeyReport;
  contactEmail: string | null;
  /** Number of translation rows shown per page. `0` disables pagination. */
  pageSize: number;
  logDir: string;
  settingsWarning: string | null;
}

export interface CommandError {
  code: string;
  message: string;
  path?: string;
  key?: string;
  line?: number;
  column?: number;
}

export interface TranslationResult {
  text: string;
  placeholderWarning: string | null;
}

export interface AddValue {
  path: string;
  value: string;
}

export interface FileWriteResult {
  path: string;
  ok: boolean;
  error: string | null;
}

export interface AddOutcome {
  state: AppState;
  results: FileWriteResult[];
}

export interface LogEntry {
  date: string;
  path: string;
  size: number;
}

export interface ErrorLogs {
  today: string | null;
  logs: LogEntry[];
}

export interface AppInfo {
  name: string;
  version: string;
  logDir: string;
  configDir: string;
}

export interface LinkedFile {
  path: string;
  languageCode: string;
  flagCountryCode: string;
}
