export type DownloadProviderKind = "official" | "bmclapi";

export interface ClientDownloadConfig {
  provider: DownloadProviderKind;
  fallbackToOfficial: boolean;
}

export type ClientDownloadStage =
  | "preparing"
  | "downloading"
  | "finalizing"
  | "completed"
  | "failed"
  | "cancelled";

export interface ClientDownloadProgress {
  taskId: string;
  versionId: string;
  stage: ClientDownloadStage;
  currentFile: string;
  completedFiles: number;
  totalFiles: number;
  downloadedBytes: number;
  totalBytes: number;
  percent: number;
  message: string;
}

export interface InstalledClient {
  id: string;
  clientSha1: string;
  clientBytes: number;
  assetIndexId: string;
  fileCount: number;
  totalBytes: number;
  source: string;
  installedAt: number;
}
