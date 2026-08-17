# 架构设计（自底向上）

本工具只存在于本机。业务仓库不改源码。上层可以不装，下层仍然能独立工作。

不使用 PowerShell 宿主，不常驻 Windows 服务。锁由内核在进程退出时释放。

```text
L4  UI        gradle-queue-ui.exe（窗口子系统，无控制台）
L3  Init 钩子  Groovy + Java FileChannel.lock（进程内加锁，不拉子进程）
L2  CLI       gradle-queue.exe run（控制台子系统，复用当前终端）
L1  配置/文案  config.json + 中/英 locale（默认 zh）
L0  槽位锁     LockFileEx / FileLock，与元数据 JSON 分离
```

依赖只能向下：L4 调 L1/L0，L3/L2 调 L0/L1。锁协议只在 L0，Rust 与 Groovy 必须使用同一套文件与锁范围。

## L0 槽位锁

目录：`%LOCALAPPDATA%\WindowsGradleQueueTools\slots`

每个槽两位文件：

| 文件 | 作用 |
|------|------|
| `slot-N.lock` | 内核独占锁。Java `lock(0, Long.MAX_VALUE)` 与 Rust `LockFileEx` 使用同一范围（low=`0xFFFFFFFF`，high=`0x7FFFFFFF`） |
| `slot-N.json` | 展示用元数据：`pid`、`startedUtc`、`projectDir`、`mode`。不作为锁 |

持锁进程必须一直打开 `.lock` 的文件句柄。进程被杀后内核释放锁；其它等待者可在一秒内获得槽位。过期 JSON 在下次探测到锁空闲时删除。

- 串行：按 0..N-1 顺序占满全部槽（避免交叉死锁）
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

`locale` 为 `zh`（默认）或 `en`。CLI 日志、UI、钩子提示都读这一项；UI 可即时切换并写回配置。

JDK：Process → User → Machine 环境变量，展开 `REG_EXPAND_SZ`，校验 `bin\java.exe`。

## L2 CLI

`gradle-queue.exe`：控制台程序，在调用方终端输出，不另开窗口。

- 未安装 L3：本进程 Enter 槽位，把 `gradlew.bat` 放进 Job Object（`KILL_ON_JOB_CLOSE`），结束时 Drop 释放锁
- 已安装 L3：只设 `JAVA_HOME` 并启动 wrapper，设 `WINDOWS_GRADLE_QUEUE_HELD=1`，避免双重占槽

## L3 Gradle init 钩子（可选）

安装后：`%GRADLE_USER_HOME%\init.d\windows-gradle-queue.gradle`

任意 `gradlew.bat` 都会进钩子：

1. 本机没有工具目录 / 配置 → 直接 return
2. 已有 `WINDOWS_GRADLE_QUEUE_HELD=1` → return
3. 否则在 **当前 Gradle JVM** 内对 `.lock` 做 `FileChannel.tryLock`，`buildFinished` 再释放

卸载 = 删除该 init 文件。钩子不启动 PowerShell / 额外 exe，因此不会弹出控制台窗口。

限制：Gradle 进程此时已经起来，钩子只排队，不能改已经选定的 JDK。

## L4 UI

`gradle-queue-ui.exe` 编译为 Windows 窗口子系统：双击只有界面，没有黑框。

只做：刷新 L0、读写 L1（含语言）、安装/卸载 L3。不启动编译。

## 目录

```text
src/lib.rs
src/lock.rs          L0
src/config.rs        L1
src/i18n.rs          L1 文案
src/paths.rs
src/envjava.rs
src/hook.rs          L3 安装
src/run.rs           L2
src/bin/gradle_queue.rs
src/bin/gradle_queue_ui.rs
init.d/windows-gradle-queue.gradle.template
config/config.example.json
GradleQueueUI.cmd
```
