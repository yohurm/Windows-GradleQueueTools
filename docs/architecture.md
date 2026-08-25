# 架构设计（自底向上）

本工具只存在于本机。业务仓库不改源码。上层可以不装，下层仍然能独立工作。

不使用 PowerShell 宿主，不常驻 Windows 服务。锁由内核在进程退出时释放。

发布物只有一个 `gradle-queue.exe`：无参数打开窗口；`run` / `status` / `config` / hook 子命令给 Agent 和终端。AI 走的是同一二进制里的 `run` 模块，不是第二份 exe。

```text
L3  入口      gradle-queue.exe
              无参数 → 窗口
              run    → invoke() 登记队列、占槽、启动 Gradle
L2  Init 钩子  仅拦截直接运行的 gradlew（WINDOWS_GRADLE_QUEUE_HELD=1 则跳过）
L1  配置/文案  config.json + 中/英 locale（默认 zh）
L0  槽位 + 队列  slot-N.lock / slot-N.json + queue.json（同一协议）
```

依赖只能向下。锁协议只在 L0。Rust `invoke()` 是主路径；Groovy 钩子只覆盖「有人绕过本工具直接跑 wrapper」的情况，文件格式必须与 Rust 一致。

## L0 槽位锁与作业队列

目录：`%LOCALAPPDATA%\WindowsGradleQueueTools`

| 文件 | 作用 |
|------|------|
| `slots\slot-N.lock` | 内核独占锁。Java `lock(0, Long.MAX_VALUE)` 与 Rust `LockFileEx` 使用同一范围（low=`0xFFFFFFFF`，high=`0x7FFFFFFF`） |
| `slots\slot-N.json` | 展示用元数据：`pid`、`startedUtc`、`projectDir`、`mode`、`currentTask`。不作为锁 |
| `queue.json` + `queue.lock` | 有序作业表。串行时只有队首 waiting 项可以占槽；UI 与 `run` 共用 |

持锁进程必须一直打开 `.lock` 的文件句柄。进程被杀后内核释放锁；其它等待者可在一秒内获得槽位。过期 JSON 在下次探测到锁空闲时删除。`queue.json` 里 pid 已死的项在下次加锁读写时剔除（Rust 与 Groovy 钩子都做）。

- 串行：按 0..N-1 顺序占满全部槽（避免交叉死锁）；同时必须是 `queue.json` 中第一个未取消的 waiting 项
- 并行：占第一个空闲槽
- 探测：对 `.lock` 做非阻塞 `tryLock`；成功即空闲并立刻释放

不用命名信号量（进程被杀会计数泄漏）。不用短命辅助进程占锁（辅助进程退出锁就没了）。

## L1 配置与文案

`config\config.json`（example 可提交，本机文件 gitignore）：

```json
{
  "maxParallel": 2,
  "javaHomeVar": "JAVA_HOME_21",
  "waitMinutes": 25,
  "defaultMode": "Serial",
  "locale": "zh"
}
```

`locale` 为 `zh`（默认）或 `en`。日志、UI、钩子提示都读这一项；UI 可即时切换并写回配置。

JDK：Process → User → Machine 环境变量，展开 `REG_EXPAND_SZ`，校验 `bin\java.exe`。

## L2 Gradle init 钩子（可选）

安装后：`%GRADLE_USER_HOME%\init.d\windows-gradle-queue.gradle`

任意 **直接** 运行的 `gradlew.bat` 都会进钩子：

1. 本机没有工具目录 / 配置 → 直接 return
2. 已有 `WINDOWS_GRADLE_QUEUE_HELD=1` → return（`run` 已经占槽）
3. 已有 `WINDOWS_GRADLE_QUEUE_SKIP=1` → return（任务扫描）
4. 否则在当前 Gradle JVM 内登记 `queue.json`，对 `.lock` 做 `FileChannel.tryLock`，`buildFinished` 再释放

卸载 = 删除该 init 文件。钩子不启动额外 exe。

限制：Gradle 进程此时已经起来，钩子只排队，不能改已经选定的 JDK。因此 Agent 应走 `gradle-queue.exe run`，在 JVM 起来之前等待。

## L3 单一入口

`gradle-queue.exe` 编译为 **控制台子系统**，这样 `cmd /c`、PowerShell、Cursor Agent 都会等到 `run` 真正结束。无参数且控制台上只有本进程时（资源管理器双击）再 `FreeConsole`，避免一直挂着黑框。从已有终端启动窗口时不拆父控制台。

- `run`：本进程登记队列、Enter 槽位，直接启动该仓库的 `gradlew.bat`（继承 stdio，`CREATE_NO_WINDOW` 避免再弹黑框），放进 Job Object（`KILL_ON_JOB_CLOSE | BREAKAWAY_OK`），并设 `WINDOWS_GRADLE_QUEUE_HELD=1`。结束时 Drop 释放锁并从队列移除。
- 窗口：刷新 L0、读写 L1、安装/卸载钩子；入队则再拉起 **同一个 exe** 的 `run`（锁由 worker 进程持有，关掉窗口不会丢掉槽位）。占用中的槽位可做进程级清理：按 ToolHelp 进程树结束占用 pid 及其子进程（`gradlew` / Java），内核随后释放锁。
- `stop`：按槽位序号、pid 或 `--all` 做同样的进程树清理；队列里对应项会标取消。

## 目录

```text
src/lib.rs
src/main.rs          无参数 → UI；有参数 → CLI
src/cli.rs
src/ui.rs
src/console.rs
src/lock.rs          L0 槽位
src/queue.rs         L0 作业表
src/job.rs           Job Object
src/config.rs        L1
src/i18n.rs          L1 文案
src/paths.rs
src/envjava.rs
src/hook.rs          L2 安装
src/run.rs           invoke()
src/stop.rs          进程树清理（槽位 / pid）
src/process.rs       is_alive / 进程树
init.d/windows-gradle-queue.gradle.template
config/config.example.json
GradleQueueUI.cmd
```
