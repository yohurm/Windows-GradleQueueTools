export type Locale = "zh" | "en";
export type Theme = "system" | "light" | "dark";
export type Density = "comfortable" | "compact";
export type DaemonIsolation = "auto" | "shared" | "perLane";
export type GuardMode = "agentOnly" | "strict" | "off";
export type JobWeight = "light" | "normal" | "heavy";
export type JobState =
  | "queued"
  | "running"
  | "draining"
  | "succeeded"
  | "failed"
  | "cancelled"
  | "stalled"
  | "timedOut";

export interface QueueConfig {
  /** 最大并行车道数（1 = 严格全机串行；默认 2 = 跨项目并行，同项目互斥）。 */
  maxLanes: number;
  /** 全机资源权重预算（Light=1, Normal=2, Heavy=4；默认 4）。 */
  weightBudget: number;
  /** 内存水位准入阈值（MB），低于此值时动态降级为单车道。 */
  minFreeRamMb: number;
  /** 构建期无输出看门狗超时（秒）。 */
  idleTimeoutSec: number;
  /** 单次构建硬超时（分钟）。 */
  maxBuildMinutes: number;
  /** Broker 空闲自动退出时间（秒）。 */
  brokerIdleExitSec: number;
  /** Daemon 池隔离策略（auto / shared / perLane）。 */
  daemonIsolation: DaemonIsolation;
  /** Fail-Fast 防绕过守卫策略（agentOnly / strict / off）。 */
  guardMode: GuardMode;
  /** 可选：每条车道分配独立 GRADLE_USER_HOME。 */
  isolateGradleUserHome: boolean;
  /** 本机 JAVA_HOME。只保存，不作为编译默认。 */
  javaHome: string;
  /** JDK 扫描根（自身 + 一层子目录）。 */
  jdkRoots: string[];
  /** 是否并入常见安装位置 / JAVA_HOME* / JavaSoft。 */
  scanWellKnownJdks: boolean;
  locale: Locale;
  theme: Theme;
  density: Density;
}

export interface SystemResources {
  totalRamMb: number;
  availRamMb: number;
  cpuCores: number;
}

export interface JdkInfo {
  path: string;
  version: string;
  major: number;
  source: string;
}

export interface LaneView {
  id: number;
  busy: boolean;
  draining: boolean;
  jobId: string | null;
  pid: number | null;
  projectDir: string;
  currentTask: string;
  weight: JobWeight | null;
  startedUtc: string;
  daemonDir: string;
}

export interface JobView {
  id: string;
  projectDir: string;
  projectKey: string;
  gradleArgs: string;
  gradleArgv: string[];
  javaHome: string;
  weight: JobWeight;
  state: JobState;
  laneId: number | null;
  pid: number | null;
  currentTask: string;
  createdUtc: string;
  startedUtc: string | null;
  finishedUtc: string | null;
  exitCode: number | null;
  logPath: string;
  coalescedCount: number;
  workspaceMutated: boolean;
  error: string | null;
}

export interface LogsResponse {
  jobId: string;
  logPath: string;
  content: string;
}

export interface AgentSkillTarget {
  host: string;
  path: string;
  hostExists: boolean;
  installed: boolean;
}

export interface SetupStatus {
  exePath: string;
  guardPath: string;
  guardInstalled: boolean;
  guardMode: GuardMode;
  skills: AgentSkillTarget[];
}

export interface Identity {
  displayName: string;
  version: string;
}

export interface AppSnapshot {
  brokerPid: number;
  config: QueueConfig;
  resources: SystemResources;
  usedWeight: number;
  effectiveMaxLanes: number;
  lanes: LaneView[];
  jobs: JobView[];
  /** 设置里的 JAVA_HOME（合法 JDK 时才有值）。编译仍自动匹配。 */
  javaHome: string | null;
  /** 本机扫描到的全部 JDK。 */
  jdks: JdkInfo[];
  setup: SetupStatus;
  dataRoot: string;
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
  enqueue: (req: EnqueueRequest, ok?: string) => Promise<void>;
  cancel: (id: string, ok?: string) => Promise<void>;
  move: (id: string, delta: number, ok?: string) => Promise<void>;
  setArgs: (id: string, gradleArgs: string, ok?: string) => Promise<void>;
  logs: (id: string, tailLines?: number) => Promise<LogsResponse>;
  previewTasks: (projectDir: string) => Promise<TaskScan>;
  scanTasks: (projectDir: string) => Promise<TaskScan>;
  cancelAll: (ok?: string) => Promise<void>;
  stopLaneDaemons: (laneId?: number, ok?: string) => Promise<void>;
  applySetup: (ok?: string) => Promise<void>;
  teardownSetup: (ok?: string) => Promise<void>;
  openPath: (path: string) => Promise<void>;
  pickDirectory: (title: string) => Promise<string | null>;
}

export const emptyConfig = (): QueueConfig => ({
  maxLanes: 0,
  weightBudget: 4,
  minFreeRamMb: 4096,
  idleTimeoutSec: 360,
  maxBuildMinutes: 30,
  brokerIdleExitSec: 1800,
  daemonIsolation: "auto",
  guardMode: "agentOnly",
  isolateGradleUserHome: false,
  javaHome: "",
  jdkRoots: ["D:\\Dev\\Env\\Java"],
  scanWellKnownJdks: true,
  locale: "zh",
  theme: "system",
  density: "comfortable",
});

export const emptySnapshot = (): AppSnapshot => ({
  brokerPid: 0,
  config: emptyConfig(),
  resources: { totalRamMb: 0, availRamMb: 0, cpuCores: 0 },
  usedWeight: 0,
  effectiveMaxLanes: 1,
  lanes: [],
  jobs: [],
  javaHome: null,
  jdks: [],
  setup: {
    exePath: "",
    guardPath: "",
    guardInstalled: false,
    guardMode: "agentOnly",
    skills: [],
  },
  dataRoot: "",
  identity: { displayName: "Gradle 队列", version: "0.1.0" },
});
