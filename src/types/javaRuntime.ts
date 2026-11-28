export type OsType = "windows" | "linux" | "macos";
export type ArchType = "x64" | "x86" | "arm64" | "unknown";
export type RuntimeKind = "jre" | "jdk" | "unknown";
export type RuntimeOrigin = "managed" | "localEnv" | "localScan" | "manual";
export type VerificationStatus = "verified" | "unverified";
export type ChecksumAlgorithm = "sha256" | "sha1";
export type PackageFormat = "zipArchive" | "mojangManifest";
export type MirrorMode = "fallbackOnly" | "preferMirror";
export type InstallStage =
  | "queryMetadata"
  | "downloading"
  | "verifyingChecksum"
  | "extracting"
  | "postInstallProbe"
  | "finalizing"
  | "completed"
  | "cancelled";

export interface PlatformTarget {
  os: OsType;
  arch: ArchType;
}

export interface ChecksumSpec {
  algorithm: ChecksumAlgorithm;
  value: string;
}

export interface ProviderDescriptor {
  id: string;
  displayName: string;
  description: string;
  supportedPlatforms: PlatformTarget[];
  supportedMajors: number[];
  documentationUrl: string;
  defaultEnabled: boolean;
  optional: boolean;
}

export interface ProviderConfig {
  id: string;
  enabled: boolean;
  priority: number;
  customEndpoint?: string | null;
}

export interface MirrorRule {
  name: string;
  enabled: boolean;
  providerIds: string[];
  matchPrefix: string;
  replacePrefix?: string | null;
  mirrorRoot?: string | null;
}

export interface MirrorConfig {
  enabled: boolean;
  mode: MirrorMode;
  rules: MirrorRule[];
}

export type JavaSelectionRef =
  { type: "managedId"; value: string } | { type: "manualPath"; value: string };

export interface InstanceJavaOverride {
  useGlobalDefault: boolean;
  selection?: JavaSelectionRef | null;
  forcedMajor?: number | null;
}

export interface MinecraftJavaRule {
  id: string;
  description: string;
  loaders: string[];
  minVersion?: string | null;
  maxVersionExclusive?: string | null;
  minSnapshot?: string | null;
  maxSnapshotExclusive?: string | null;
  recommendedMajor: number;
  compatibleMajors: number[];
  referenceSource: string;
}

export interface JavaRuntimeConfig {
  providers: ProviderConfig[];
  mirror: MirrorConfig;
  autoDownload: boolean;
  globalDefault?: JavaSelectionRef | null;
  instanceOverrides: Record<string, InstanceJavaOverride>;
  managedInstallDir: string;
  manualPaths: string[];
  versionRules: MinecraftJavaRule[];
}

export interface JavaBuildPackage {
  providerId: string;
  providerName: string;
  supportedPlatforms: PlatformTarget[];
  platform: PlatformTarget;
  majorVersion: number;
  fullVersion: string;
  releaseName: string;
  runtimeKind: RuntimeKind;
  downloadUrl: string;
  checksum: ChecksumSpec;
  fileSize: number;
  format: PackageFormat;
  component?: string | null;
}

export interface JavaRuntimeEntry {
  id: string;
  path: string;
  homeDir?: string | null;
  majorVersion?: number | null;
  fullVersion: string;
  vendor: string;
  arch: ArchType;
  is64bit: boolean;
  runtimeKind: RuntimeKind;
  origin: RuntimeOrigin;
  sourceDetail: string;
  providerId?: string | null;
  verificationStatus: VerificationStatus;
  verificationError?: string | null;
  isManaged: boolean;
  isDefault: boolean;
  installedAt?: number | null;
}

export interface DownloadProgressEvent {
  taskId: string;
  majorVersion: number;
  providerId: string;
  providerName: string;
  stage: InstallStage;
  downloadedBytes: number;
  totalBytes?: number | null;
  percent: number;
  message: string;
}

export interface VersionMatchResult {
  minecraftVersion: string;
  loader?: string | null;
  recommendedMajor: number;
  compatibleMajors: number[];
  ruleId: string;
  ruleDescription: string;
  referenceSource: string;
}

export interface JavaResolveRequest {
  minecraftVersion: string;
  loader?: string | null;
  instanceId?: string | null;
  forcedMajor?: number | null;
  forcedPath?: string | null;
  dryRun?: boolean | null;
}

export type ResolutionSource =
  | "forcedPath"
  | "forcedMajorReused"
  | "forcedMajorDownloaded"
  | "instanceOverride"
  | "globalDefault"
  | "localReused"
  | "autoDownloaded";

export interface ResolvedJavaResult {
  runtime: JavaRuntimeEntry;
  requiredMajor: number;
  compatibleMajors: number[];
  resolutionSource: ResolutionSource;
  matchedRule?: VersionMatchResult | null;
  summary: string;
}
