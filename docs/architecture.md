# 架构设计 v2（自底向上）

本工具只存在于本机，不修改业务仓库源码，不安装 Windows 服务。

发布物只有一个 `gradle-queue.exe`：无参数打开 Tauri 窗口；有参数作为统一 CLI / 本地调度器（Broker）。

## 核心范式

从旧版「多进程轮询 `queue.json` + 抢文件锁 + 强制 `--no-daemon` + Groovy `init.d` 钩子」彻底升级为：

**按需拉起、空闲自动退出的本地调度器（Local Broker over Windows Named Pipe）**。

- 首个 CLI/UI 请求发现 Named Pipe 不存在时，按三层脱离策略拉起单实例 `gradle-queue broker`：`CREATE_BREAKAWAY_FROM_JOB` → 受限宿主（`ERROR_ACCESS_DENIED`）时通过 `WMI Win32_Process.Create` 经 `WmiPrvSE.exe` 越出宿主 Job Object → 最终降级普通 `DETACHED_PROCESS`；
- Broker 启动时获取 `broker.lock` 内核独占锁（崩溃由内核秒级回收）；
- 执行层 `JobGuard` **不启用 `KILL_ON_JOB_CLOSE`**（避免正常结束时误杀无法主动 breakaway 的热 Gradle Daemon），仅在异常取消 / 看门狗超时进入 `Draining` 时显式调用 `TerminateJobObject`；
- 所有作业完成且无客户端连接超过 `brokerIdleExitSec`（默认 30 分钟）后自动退出。

## 分层模型

```text
View（Solid 页面：Queue / Lanes / Settings）
  → store（@yohu/app：状态投影）
  → 类型化 IPC（@yohu/api：类型 + invoke 转发）
  → commands（app/gradle-queue-app：薄异步转发至 Broker 客户端）
  → client（src/client.rs：Named Pipe 客户端 + 自动拉起 Broker + T0/T1/T2 JDK 预检）
  → broker（src/broker/：Named Pipe 服务 + 内存调度器 + Lane 执行器）
  → sys / toolchain（内核锁、GlobalMemoryStatusEx 内存水位、Job Object、JDK 自动匹配）
```

## 单项目防卡死不变量（Invariants）

1. **项目级绝对互斥**：对 `canonical(repo_root)` 归一化为 `project_key`，同一项目任意时刻至多 1 个作业处于 `Running` 或 `Draining`，并辅以 `projects/<sha256>.lock` 内核兜底锁。
2. **同项目请求合并（Trailing Coalesce）**：多 Agent 同时提交相同 `(project_key, gradle_args)` 时，等待队列中的重复请求自动合并到同一个 `jobId`，共享日志与退出码，杜绝雪崩排队。
3. **I/O 彻底解耦 + 双重看门狗**：Broker 用内部管道持续读取 `gradlew.bat` 的 stdout/stderr 并落盘 `jobs/<jobId>.log`，再异步广播给订阅者；客户端断开或控制台冻结永不阻塞构建。提供 `idleTimeoutSec`（无输出看门狗 → `Stalled`）和 `maxBuildMinutes`（总时长上限 → `TimedOut`）。
4. **`Draining` 冷却态 + Per-Lane Daemon 精准清理**：每条 Lane 通过 `-Dorg.gradle.daemon.registry.base=<lane-dir>` 隔离 Gradle Daemon 注册表。异常中止/超时时，作业进入 `Draining`（保持项目锁与车道锁不释放），先通过 Job Object 杀掉 wrapper，再携带同一 `registry.base` 执行 `gradlew --stop`（15s 超时后定向清理该 Lane 的 `java.exe`），绝不误伤其他车道与 Android Studio。
5. **构建期工作区变更检测**：构建失败时比对前后工作区指纹，若期间有其他 Agent 并发修改了源码，结果标注 `workspaceMutated=true` 提示重试。

## 多项目防长阻塞机制

1. **跨项目权重并行 + 内存水位准入**：
   - 任务自动分级：`Light(1)`（单测/编译/lint）、`Normal(2)`（`assembleDebug`）、`Heavy(4)`（`clean` / `Release` / `bundle`）。
   - 不同项目在 `maxLanes`（默认 2）与 `weightBudget`（默认 4）内并行执行；通过 `GlobalMemoryStatusEx` 实时检测可用物理内存，低于 `minFreeRamMb`（默认 4096MB）时动态降级为单车道，防 Kotlin/Gradle Daemon OOM。
   - **保留 Gradle Daemon**（彻底废除 `--no-daemon`），多车道并行时自动注入 `--max-workers=<clamp(cpu/lanes, 2, 8)>`。
   - 可选 `isolateGradleUserHome` 开关，为每条车道分配独立 `GRADLE_USER_HOME`。
2. **短作业优先 + 老化防饥饿**：轻量任务基础分高于重任务，等待时间线性加分确保重任务永不饥饿。
3. **异步优先的 Agent 协议**：`submit` 毫秒返回 `jobId`，`wait <jobId> --timeout 300` 分段等待并返回退出码 `124`（`STILL_RUNNING`）且绝不取消构建，彻底免疫 Agent 10 分钟 Shell 超时。

## 运行时目录

```text
%LOCALAPPDATA%\WindowsGradleQueueTools\
  broker.lock                 # Broker 单实例内核锁
  broker.json                 # Broker 元数据（pid / pipeName / startedUtc）
  lanes\lane-N\daemon\        # Per-Lane Gradle Daemon 注册表
  lanes\lane-N\gradle-home\   # 可选：Per-Lane GRADLE_USER_HOME
  projects\<hash>.lock        # 项目级内核兜底锁
  jobs\<jobId>.log            # 完整构建日志
```
