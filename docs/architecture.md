# 架构设计（自底向上）

本工具只存在于本机。业务仓库不改源码。上层可以不装，下层仍然能独立工作。

不使用 PowerShell 宿主，不常驻 Windows 服务。锁由内核在进程退出时释放。

发布物只有一个 `gradle-queue.exe`：无参数打开窗口；`run` / `status` / `config` / hook 子命令给 Agent 和终端。AI 走的是同一二进制里的 `run`，不是第二份 exe。

## 功能边界（默认行为）

| 能力 | 默认 | 说明 |
|------|------|------|
| 调度模式 | 串行 | 全机同一时刻只跑一套 Gradle |
| 语言 | 中文 | `config.json` 的 `locale` |
| 外观 | 跟随系统 / 舒适密度 | 仅窗口；不影响 CLI |
| Init 钩子 | **不安装** | 未执行 `install-hook` 时，直接跑 `gradlew.bat` 与从前完全相同。启动窗口、执行 `run`、保存配置都不会安装钩子 |
| JDK | 按仓库 Wrapper **自动**匹配 | 设置页可记录 JAVA_HOME 与扫描根；JAVA_HOME 不作为编译默认。仅 `run --java-home` 可钉死 |


钩子是可选拦截，不是主路径。主路径永远是 `gradle-queue.exe run`。

## 层模型

桌面栈用 Windows 桌面类型包的层名（View → store → IPC → commands → domain），不要叫 MVVM。
锁与队列仍是本机协议，按职责编号 L0–L2，与桌面 IPC 层正交。

```text
View（Solid 页面）
  → store（@yohu/app：快照投影、轮询）
  → 类型化 IPC（@yohu/api：类型 + invoke 转发，无 store）
  → commands（app/gradle-queue-app：薄转发）
  → domain（gradle-queue crate：占槽、队列、run、stop、hook 文件）

domain 内部：
  T0  JDK 清单     设置里的扫描根 + 可选常见位置（不启动 java、不爬整盘）
  T1  工程需求     只读 gradle-wrapper.properties（可选 AGP/JavaVersion 抬下限）
  T2  匹配/诊断    清单 ∩ Java 区间；失败则不占槽
  L0  槽位 + 队列   slot-N.lock / queue.json（仅 T2 成功之后才登记）
  L1  配置/文案     config.json + locale
  L2  Init 钩子     可选；默认不存在该文件
```

依赖只能向下。锁协议只在 L0。`invoke()` 是主路径；Groovy 钩子只覆盖「有人绕过本工具直接跑 wrapper」。文件格式必须与 Rust 一致。

`@yohu/ui` 是从 Yovo-Windows-ADBTools-tauri 接入的组件库（token + Yo* 控件）。页面只使用 Yo 组件；色值/间距走 token。

## 设计前数据链路（审查时的现状问题）

```text
双击 exe
  → 无参数入口本应只开窗口
  → 当时存在双轨：src/ui.rs（egui）与 Tauri 壳并存
  → 快照状态放在 @yohu/api/store.ts（IPC 门面夹带 Solid store）
  → 模块直接 import queueStore，并自行 invoke
  → config.get 与 queue.snapshot 两套读快照
  → commands.rs 同时做 DTO、拼快照、拉起进程、中文硬编码
  → 钩子在设置页与状态栏用「安装拦截」当状态文案，主路径看起来像必须安装
  → src/i18n.rs 残留整页 egui 文案；曾有 hook_skip（装钩子就改占槽方式）
```

问题出在：门面夹带实现、命令层堆职责、双轨 UI、钩子被写成一等入口。

## 实现后数据通路

### Agent / 终端编译

```text
gradle-queue.exe run -p <仓库> assembleDebug
  → app/src/main.rs（有参数）→ attach_parent → gradle_queue::main_cli
  → src/cli.rs → src/run.rs invoke()
  → T0 浅扫 JDK 清单、T1 读 Wrapper、T2 匹配（失败则退出码 3/4，不占槽）
  → L0 登记 queue.json、Enter 槽位
  → 启动该仓库 gradlew.bat（WINDOWS_GRADLE_QUEUE_HELD=1，JAVA_HOME=匹配到的 JDK）
  → Drop 释放锁
```

证据：`app/gradle-queue-app/src/main.rs`、`src/run.rs`。

### 打开窗口

```text
gradle-queue.exe（无参数）
  → detach_if_orphan_console
  → gradle_queue_app_lib::run（Tauri）
  → @yohu/app App onMount
  → queueStore.refresh → @yohu/api queueSnapshot → invoke("queue.snapshot")
  → commands::queue_snapshot → snapshot::load()
  → domain snapshot / snapshot_queue / QueueConfig::load
  → 壳注入 QueueSession；模块只调 session，不 import store、不 invoke
```

证据：`app/gradle-queue-app/src/main.rs`、`ui/packages/app/src/stores/queue-store.ts`、`ui/packages/api/src/commands.ts`。

### 窗口入队

```text
QueueView 点「加入队列」
  → session.enqueue → store → invoke("queue.enqueue")
  → commands 校验后 spawn 同一份 exe 的 run（CREATE_NEW_CONSOLE）
  → worker 进程持锁；关掉窗口不丢槽
  → 返回快照由 store 写入投影
```

证据：`ui/packages/modules/queue/src/QueueView.tsx`、`ui/packages/app/src/stores/queue-store.ts`、`app/gradle-queue-app/src/worker.rs`。

### 钩子（可选，默认关）

```text
未安装：hook_path() 不是文件 → is_installed()=false → 直接 gradlew 不进队
安装：仅 settings 点「安装拦截」或 CLI install-hook → 写 init.d 文件
卸载：删该文件
run / 保存配置 / 打开窗口：都不写该文件
```

证据：`src/hook.rs`、`src/run.rs`（无 install 调用）、`ui/packages/app/src/settings/SettingsView.tsx`。

## L0 槽位锁与作业队列

目录：`%LOCALAPPDATA%\WindowsGradleQueueTools`

| 文件 | 作用 |
|------|------|
| `slots\slot-N.lock` | 内核独占锁。Java `lock(0, Long.MAX_VALUE)` 与 Rust `LockFileEx` 使用同一范围（low=`0xFFFFFFFF`，high=`0x7FFFFFFF`） |
| `slots\slot-N.json` | 展示用元数据：`pid`、`startedUtc`、`projectDir`、`mode`、`currentTask`。不作为锁 |
| `queue.json` + `queue.lock` | 有序作业表。串行时只有队首 waiting 项可以占槽；窗口与 `run` 共用 |

持锁进程必须一直打开 `.lock` 的文件句柄。进程被杀后内核释放锁；其它等待者可在一秒内获得槽位。过期 JSON 在下次探测到锁空闲时删除。`queue.json` 里 pid 已死的项在下次加锁读写时剔除（Rust 与 Groovy 钩子都做）。

- 串行：按 0..N-1 顺序占满全部槽（避免交叉死锁）；同时必须是 `queue.json` 中第一个未取消的 waiting 项
- 并行：占第一个空闲槽
- 探测：对 `.lock` 做非阻塞 `tryLock`；成功即空闲并立刻释放

不用命名信号量。不用短命辅助进程占锁。

## L1 配置与文案

`config\config.json`（example 可提交，本机文件 gitignore）：

```json
{
  "maxParallel": 2,
  "javaHome": "",
  "jdkRoot": "D:\\Dev\\Env\\Java",
  "jdkRoots": ["D:\\Dev\\Env\\Java"],
  "scanWellKnownJdks": true,
  "waitMinutes": 25,
  "defaultMode": "Serial",
  "locale": "zh",
  "theme": "system",
  "density": "comfortable"
}
```

`locale` 为 `zh`（默认）或 `en`。CLI 日志读 Rust `i18n`；窗口文案读 `@yohu/api` 字符串表。UI 可即时切换并写回配置。

`theme` / `density` 只作用于窗口，CLI 忽略。

JDK：T0 浅扫 `jdkRoots`（及可选常见安装位置 / `JAVA_HOME*` / JavaSoft），版本读各 JDK 的 `release` 文件，必须含 `javac.exe`。设置里的 `javaHome` 会并入清单作为发现源，但 T2 仍自动匹配（优先更高 LTS），不会默认用它编译。匹配失败不启动。仅 `run --java-home` 单次钉死路径，仍须落在区间内。窗口入队不传 `--java-home`。

`AppSnapshot` 是窗口传输包，在 `snapshot.rs` 从 L0/L1 读模型拼出。`QueueConfig` 是本机磁盘 JSON；`config.set` 原样写入同一 schema，不为 7 个字段再复制一份同义结构。首屏 `emptySnapshot()` 字段默认值必须与 `QueueConfig::default()` 一致。

## L2 Gradle init 钩子（可选，默认不装）

未安装时本层不存在，Gradle 初始化不受影响。

安装后：`%GRADLE_USER_HOME%\init.d\windows-gradle-queue.gradle`

任意 **直接** 运行的 `gradlew.bat` 都会进钩子：

1. 本机没有工具目录 / 配置 → 直接 return
2. 已有 `WINDOWS_GRADLE_QUEUE_HELD=1` → return（`run` 已经占槽）
3. 已有 `WINDOWS_GRADLE_QUEUE_SKIP=1` → return（任务扫描）
4. 否则在当前 Gradle JVM 内登记 `queue.json`，对 `.lock` 做 `FileChannel.tryLock`，`buildFinished` 再释放

卸载 = 删除该 init 文件。钩子不启动额外 exe。

限制：Gradle 进程此时已经起来，钩子只排队，不能改已经选定的 JDK。因此 Agent 应走 `gradle-queue.exe run`，在 JVM 起来之前等待。

## 单一入口

`gradle-queue.exe` 编译为 **控制台子系统**，这样 `cmd /c`、PowerShell、Cursor Agent 都会等到 `run` 真正结束。无参数且控制台上只有本进程时（资源管理器双击）再 `FreeConsole`。从已有终端启动窗口时不拆父控制台。

- `run`：本进程登记队列、Enter 槽位，直接启动该仓库的 `gradlew.bat`（继承 stdio，`CREATE_NO_WINDOW`），放进 Job Object（`KILL_ON_JOB_CLOSE | BREAKAWAY_OK`），并设 `WINDOWS_GRADLE_QUEUE_HELD=1`。结束时 Drop 释放锁并从队列移除。
- 窗口：Tauri + `@yohu/ui`；刷新 L0、读写 L1、可选安装/卸载钩子；入队再拉起 **同一个 exe** 的 `run`。占用中的槽位可做进程级清理。
- `stop`：按槽位序号、pid 或 `--all` 做同样的进程树清理；队列里对应项会标取消。

## 目录

```text
src/                     gradle-queue domain + CLI（零 Tauri）
  lib.rs
  cli.rs / console.rs
  lock.rs / queue.rs     L0
  config.rs / i18n.rs    L1
  jdk_inventory.rs       T0
  toolchain.rs           T1 + T2
  hook.rs                L2 安装文件，默认不调用
  run.rs / stop.rs / tasks.rs
app/gradle-queue-app/    唯一引用 Tauri：main 双入口、薄 commands、拼快照、拉起 run worker
ui/
  packages/ui            @yohu/ui（接入的组件库）
  packages/api           类型 + invoke / dialog，无 store
  packages/app           壳、store、设置页
  packages/modules/*     队列 / 槽位（只依赖 api + ui）
  apps/shell             唯一组合点：registerModule
init.d/windows-gradle-queue.gradle.template
config/config.example.json
```

## 构建注意

发布 / 双击用的 exe 必须用 `.\build.cmd`（内部 `tauri build --no-bundle`）。裸 `cargo build --release -p gradle-queue-app` 会由 tauri-build 打上 `cfg(dev)`，运行时加载 `devUrl`（`http://localhost:1420`），没有 Vite 时就是 WebView 的「localhost 拒绝连接」。

## 审查收口（YoAgentDocs 清单）

- 模块职责单一：domain 无 Tauri；`@yohu/api` 只有类型与 invoke；store 在 `@yohu/app`；模块只收 `QueueSession`
- 文件按层拆开：`commands.rs` 薄转发，`snapshot.rs` 拼传输包，`worker.rs` 拉起 `run`
- 门面不含实现：`ui/packages/api/src/commands.ts` 只 `invoke`
- 钩子默认关：`src/hook.rs` 只在 CLI `install-hook` / 设置页显式安装时写文件；`src/run.rs` 不调用 install
- 无双轨 UI：窗口入口只有 `app/gradle-queue-app`；egui `src/ui.rs` / `src/main.rs` 已删除
- 无越级：View → store → IPC → commands → domain
- `AppSnapshot` 在 `snapshot.rs` 从 L0/L1 拼出；`QueueConfig` 是本机单一磁盘 schema
