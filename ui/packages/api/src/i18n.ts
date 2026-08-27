import type { Locale } from "./types";

const STRINGS = {
  app_name: { zh: "Gradle 队列", en: "Gradle Queue" },
  nav_modules: { zh: "模块", en: "Modules" },
  nav_queue: { zh: "队列", en: "Queue" },
  nav_slots: { zh: "槽位", en: "Slots" },
  nav_settings: { zh: "设置", en: "Settings" },
  nav_system: { zh: "系统", en: "System" },
  rail_collapse: { zh: "收起侧栏", en: "Collapse sidebar" },
  rail_expand: { zh: "展开侧栏", en: "Expand sidebar" },
  queue_title: { zh: "编译队列", en: "Build queue" },
  queue_hint: {
    zh: "串行时一次只编一套。排队顺序可添加、调整、取消。入队会拉起同一份 exe 的 run，关掉窗口不会丢掉槽位。",
    en: "Serial runs one build at a time. Enqueue starts the same exe with run; closing the window does not drop the slot.",
  },
  queue_empty: { zh: "队列为空", en: "Queue is empty" },
  queue_empty_desc: { zh: "选择工程与 Gradle 任务后加入队列。", en: "Pick a project and a Gradle task to enqueue." },
  project_dir: { zh: "工程目录", en: "Project dir" },
  project_dir_ph: { zh: "仓库绝对路径", en: "Absolute repo path" },
  browse: { zh: "浏览", en: "Browse" },
  gradle_task: { zh: "Gradle 任务", en: "Gradle task" },
  extra_args: { zh: "附加参数", en: "Extra args" },
  extra_args_ph: { zh: "可选，例如 --console=plain", en: "Optional, e.g. --console=plain" },
  enqueue: { zh: "加入队列", en: "Enqueue" },
  pick_task: { zh: "选择任务", en: "Select task" },
  scanning: { zh: "正在扫描 Gradle 任务…", en: "Scanning Gradle tasks…" },
  no_gradlew: { zh: "未找到 gradlew.bat", en: "gradlew.bat not found" },
  no_tasks: { zh: "未发现可用任务", en: "No tasks found" },
  scan_failed: { zh: "扫描失败", en: "Scan failed" },
  col_pos: { zh: "序号", en: "#" },
  col_state: { zh: "状态", en: "State" },
  col_project: { zh: "工程", en: "Project" },
  col_task: { zh: "任务", en: "Task" },
  col_args: { zh: "参数", en: "Args" },
  col_pid: { zh: "PID", en: "PID" },
  col_slot: { zh: "槽", en: "Slot" },
  col_mode: { zh: "模式", en: "Mode" },
  col_action: { zh: "操作", en: "Action" },
  running: { zh: "编译中", en: "Running" },
  waiting: { zh: "等待", en: "Waiting" },
  busy: { zh: "占用", en: "Busy" },
  free: { zh: "空闲", en: "Free" },
  move_up: { zh: "上移", en: "Move up" },
  move_down: { zh: "下移", en: "Move down" },
  remove: { zh: "移除", en: "Remove" },
  save_args: { zh: "保存任务", en: "Save task" },
  added: { zh: "已加入队列", en: "Enqueued" },
  removed: { zh: "已从队列移除", en: "Removed from queue" },
  slots_title: { zh: "槽位", en: "Slots" },
  slots_busy: { zh: "占用槽位", en: "Busy slots" },
  slots_hint: {
    zh: "清理会结束占用该槽的进程及其子进程；内核随后释放锁。",
    en: "Stop ends the slot owner and its child processes; the kernel then releases the lock.",
  },
  cleanup: { zh: "清理进程", en: "Stop process" },
  cleanup_all: { zh: "清理全部槽位", en: "Stop all slots" },
  cleaned: { zh: "已终止槽位进程", en: "Stopped slot process" },
  refresh: { zh: "刷新", en: "Refresh" },
  children: { zh: "子进程", en: "children" },
  settings_title: { zh: "设置", en: "Settings" },
  settings_queue: { zh: "队列", en: "Queue" },
  settings_hook: { zh: "拦截钩子", en: "Init hook" },
  settings_appearance: { zh: "外观", en: "Appearance" },
  settings_about: { zh: "关于", en: "About" },
  mode: { zh: "模式", en: "Mode" },
  serial: { zh: "串行", en: "Serial" },
  parallel: { zh: "并行", en: "Parallel" },
  parallel_hint: {
    zh: "并行：每个工程占 1 个槽。run 会自动加 --no-daemon；直接 gradlew 请自行加上，否则同一 daemon 仍会串行。",
    en: "Parallel: one slot per build. run adds --no-daemon; pass it yourself on raw gradlew or the same daemon stays serial.",
  },
  max_parallel: { zh: "最大并行", en: "Max parallel" },
  wait_minutes: { zh: "等待（分钟）", en: "Wait (min)" },
  java_home_var: { zh: "JAVA_HOME 变量", en: "JAVA_HOME var" },
  jdk: { zh: "JDK", en: "JDK" },
  jdk_missing: { zh: "JDK 未找到", en: "JDK missing" },
  hook_on: { zh: "已安装（直接跑 gradlew 也会排队）", en: "Installed (raw gradlew is queued)" },
  hook_off: { zh: "未安装（默认；仅本工具排队）", en: "Not installed (default; only this tool is queued)" },
  hook_default: {
    zh: "默认不安装。未安装时直接跑仓库里的 gradlew.bat 与从前完全相同。只有需要拦截绕过本工具的编译时才安装。",
    en: "Not installed by default. Raw gradlew.bat is unchanged until you explicitly install the hook.",
  },
  hook_path: { zh: "钩子路径", en: "Hook path" },
  install_hook: { zh: "安装拦截", en: "Install hook" },
  remove_hook: { zh: "卸载拦截", en: "Remove hook" },
  hook_badge: { zh: "钩子开", en: "Hook on" },
  slots_folder: { zh: "槽位目录", en: "Slots folder" },
  language: { zh: "语言", en: "Language" },
  theme: { zh: "主题", en: "Theme" },
  theme_system: { zh: "跟随系统", en: "System" },
  theme_light: { zh: "浅色", en: "Light" },
  theme_dark: { zh: "深色", en: "Dark" },
  density: { zh: "密度", en: "Density" },
  density_comfortable: { zh: "舒适（默认）", en: "Comfortable" },
  density_compact: { zh: "紧凑", en: "Compact" },
  effect_now: { zh: "立即生效", en: "Immediate" },
  config_saved: { zh: "配置已保存", en: "Config saved" },
  hook_installed: { zh: "已安装拦截钩子", en: "Installed init hook" },
  hook_removed: { zh: "已卸载拦截钩子", en: "Removed init hook" },
  open: { zh: "打开", en: "Open" },
  zh: { zh: "中文", en: "Chinese" },
  en: { zh: "English", en: "English" },
} as const;

export type StringKey = keyof typeof STRINGS;

export function t(locale: Locale, key: StringKey): string {
  return STRINGS[key][locale] ?? STRINGS[key].zh;
}

export function ipcMessage(error: unknown): string {
  if (typeof error === "string") return error;
  if (error && typeof error === "object" && "message" in error) {
    const message = (error as { message: unknown }).message;
    if (typeof message === "string" && message.length > 0) return message;
  }
  return String(error);
}
