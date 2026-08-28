export type Locale = "zh" | "en";
export type QueueMode = "Serial" | "Parallel";
export type Theme = "system" | "light" | "dark";
export type Density = "comfortable" | "compact";

export interface QueueConfig {
  maxParallel: number;
  /** 直接指向 JDK 目录（含 bin\java.exe），不再经环境变量名间接解析。 */
  javaHome: string;
  /** JDK 扫描根目录：设置页下拉从这里实时列出可用 JDK。 */
  jdkRoot: string;
  waitMinutes: number;
  defaultMode: QueueMode;
  locale: Locale;
  theme: Theme;
  density: Density;
}

export interface JdkInfo {
  path: string;
  version: string;
}

export interface SlotView {
  index: number;
  busy: boolean;
  pid: number | null;
  mode: string;
  projectDir: string;
  currentTask: string;
  startedUtc: string;
  exeName: string;
  descendantCount: number;
}

export interface QueueItem {
  id: string;
  pid: number;
  projectDir: string;
  gradleArgs: string;
  mode: string;
  state: string;
  currentTask: string;
  createdUtc: string;
  cancelRequested: boolean;
}

export interface Identity {
  displayName: string;
  version: string;
}

export interface AppSnapshot {
  config: QueueConfig;
  slots: SlotView[];
  jobs: QueueItem[];
  hookInstalled: boolean;
  hookPath: string;
  javaHome: string | null;
  /** jdkRoot 下扫描到的全部 JDK（设置页下拉实时列表）。 */
  jdks: JdkInfo[];
  slotRoot: string;
  identity: Identity;
}

export interface TaskScan {
  projectDir: string;
  hasWrapper: boolean;
  tasks: string[];
  pending: boolean;
  error: string | null;
}

export interface EnqueueRequest {
  projectDir: string;
  task: string;
  extraArgs?: string;
}

/** 壳注入模块的会话投影。模块禁止 import 壳 store，也禁止直接 invoke。 */
export interface QueueSession {
  snapshot: AppSnapshot;
  status: string;
  loading: boolean;
  refresh: () => Promise<void>;
  saveConfig: (patch: Partial<QueueConfig>, ok?: string) => Promise<void>;
  installHook: (ok?: string) => Promise<void>;
  uninstallHook: (ok?: string) => Promise<void>;
  enqueue: (req: EnqueueRequest, ok?: string) => Promise<void>;
  cancel: (id: string, ok?: string) => Promise<void>;
  move: (id: string, delta: number, ok?: string) => Promise<void>;
  setArgs: (id: string, gradleArgs: string, ok?: string) => Promise<void>;
  previewTasks: (projectDir: string) => Promise<TaskScan>;
  scanTasks: (projectDir: string) => Promise<TaskScan>;
  stopPid: (pid: number, ok?: string) => Promise<void>;
  stopAll: (ok?: string) => Promise<void>;
  openPath: (path: string) => Promise<void>;
  pickDirectory: (title: string) => Promise<string | null>;
}

export const emptyConfig = (): QueueConfig => ({
  maxParallel: 2,
  javaHome: "D:\\Dev\\Env\\Java\\jdk-21",
  jdkRoot: "D:\\Dev\\Env\\Java",
  waitMinutes: 25,
  defaultMode: "Serial",
  locale: "zh",
  theme: "system",
  density: "comfortable",
});

export const emptySnapshot = (): AppSnapshot => ({
  config: emptyConfig(),
  slots: [],
  jobs: [],
  hookInstalled: false,
  hookPath: "",
  javaHome: null,
  jdks: [],
  slotRoot: "",
  identity: { displayName: "Gradle 队列", version: "0.1.0" },
});
