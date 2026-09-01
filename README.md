# Windows Gradle Queue Tools

本机多个进程（Cursor Agent、终端、IDE）同时跑 Android / Gradle 时，用**一个** `gradle-queue.exe` 排队，避免两套 `gradlew` 把 CPU、磁盘和 `~/.gradle` 缓存锁抢满。

无参数打开窗口；`run` 给 Agent 和脚本。不要把本工具拷进业务 Git 仓库。

需求与分层设计见 [`docs/requirements.md`](docs/requirements.md)、[`docs/architecture.md`](docs/architecture.md)。

## 为什么需要它

Gradle **没有**「整台机器只跑一套构建」的开关。`org.gradle.parallel` / `org.gradle.workers.max` 管的是**一次构建内部**的并行，不是两个 `gradlew` 进程之间的协调。

同一台机器上再开一套构建时，常见后果是：

- 两套全量编译同时打满磁盘和 CPU
- `Timeout waiting to lock … It is currently in use by another Gradle instance`（artifact cache、fileHashes、journal 等需要独占锁，见 [gradle#8202](https://github.com/gradle/gradle/issues/8202)、[gradle#30135](https://github.com/gradle/gradle/issues/30135)）
- Agent 侧大约 10 分钟的命令超时被排队 + 编译一起吃掉

官方也不认为「对同一工程并行跑两套 Gradle」是安全的（[gradle#34113](https://github.com/gradle/gradle/issues/34113)）。本工具把协调放在 Wrapper **之外**：先占本机槽位，再启动该仓库自己的 `gradlew.bat`。

## 特性

- **一个 exe**：控制台子系统，窗口和 CLI 同一份二进制；Agent 调用 `run` 时父进程会等到编译结束
- **默认串行**：全机同一时刻只跑一套 Gradle；可选有限并行（默认最多 2）
- **内核回收锁**：`LockFileEx` / Java `FileChannel.lock`，进程被杀后槽位由内核释放，不靠信号量计数
- **进程级清理**：窗口槽位行或 `stop --slot N` 结束占用进程及其子进程，内核随后释放锁
- **Job Object**：`gradlew` 放进 `KILL_ON_JOB_CLOSE`，父进程退出时 wrapper 一起停；`BREAKAWAY_OK` 让 Gradle daemon 可以脱离，避免每次编译都杀掉 daemon
- **JDK 自适应**：浅扫设置里的扫描根与常见安装位置，按仓库 `gradle-wrapper.properties` **自动**匹配 Daemon JDK（优先更高 LTS）；匹配不上不启动。设置里的 `javaHome` 只是本机 JAVA_HOME 记录，不作为编译默认。仅 `run --java-home` 可钉死兼容路径
- **可选 init 钩子（默认不装）**：未安装时直接跑 `gradlew.bat` 与从前相同。只有显式 `install-hook` 或设置页点安装后，才会按 [Gradle Initialization Scripts](https://docs.gradle.org/current/userguide/init_scripts.html) 写到 `%GRADLE_USER_HOME%\init.d\`
- **窗口**：Tauri + 系统 WebView2 + `@yohu/ui`；队列 / 槽位 / 设置。入队仍走同一份 exe 的 `run`
- **中 / 英**：默认中文，窗口和 `config.json` 可切换

## 快速开始

### 编译

需要 Windows、Rust、MSVC、Node / pnpm。本机 PATH 里的 Git `link.exe` 会挡住 MSVC 链接器，请用仓库脚本（先加载 `vcvars64`）：

```powershell
pnpm --dir ui install
.\build.cmd
```

产物：`target\release\gradle-queue.exe`。`build.cmd` 走 `tauri build --no-bundle`（**不要**裸 `cargo build --release`，否则会打上 `cfg(dev)`，窗口去连 `localhost:1420` 并出现「拒绝连接」）。窗口开发：`pnpm --dir ui install` 后在 `app/gradle-queue-app` 下 `pnpm --dir ../../ui exec tauri dev`。

### 打开窗口

双击该 exe，或：

```powershell
.\GradleQueueUI.cmd
```

窗口里可以看队列 / 槽位、改串行或并行、入队编译。Init 钩子在设置里，默认不安装。

### Agent / 终端编译

不要直接跑仓库里的 `gradlew.bat`：

```powershell
<path>\gradle-queue.exe run -p "<仓库绝对路径>" assembleDebug
```

Release 包把 `assembleDebug` 换成 `assembleRelease`。等锁可能超过 10 分钟，把该次命令的等待时间设到至少 25 分钟（与配置里的 `waitMinutes` 一致）。

## 命令

| 命令 | 作用 |
|------|------|
| （无参数） | 打开窗口 |
| `run [任务…]` | 入队并执行该仓库的 `gradlew.bat` |
| `stop` | 按槽位 / PID 终止占用进程及其子进程 |
| `status` | 打印槽位占用 |
| `config` | 查看或改配置 |
| `install-hook` / `uninstall-hook` | 安装 / 卸载用户级 init 钩子 |

`run` 常用参数：

```powershell
gradle-queue.exe run --mode serial -p "<仓库>" --java-home "D:\Dev\Env\Java\jdk-21" assembleDebug
gradle-queue.exe run --mode parallel assembleDebug
```

以 `-` 开头的 Gradle 参数写在 `--` 后面，原样传给 Wrapper：

```powershell
gradle-queue.exe run -p "<仓库>" -- assembleDebug --console=plain
```

退出码与 `gradlew` 一致。日志带 `[GradleQueue]` 前缀。

```text
gradle-queue.exe run assembleDebug          # 当前目录向上查找 gradlew.bat
gradle-queue.exe run --mode parallel assembleDebug
gradle-queue.exe stop --slot 0
gradle-queue.exe stop --all
gradle-queue.exe status
gradle-queue.exe config --mode serial --wait-minutes 25
gradle-queue.exe --locale en status
```

## 配置

首次运行会把 `config/config.example.json` 复制为 `config/config.json`（本机文件，不提交）：

```json
{
  "maxParallel": 2,
  "javaHome": "",
  "jdkRoot": "D:\\Dev\\Env\\Java",
  "jdkRoots": ["D:\\Dev\\Env\\Java"],
  "scanWellKnownJdks": true,
  "waitMinutes": 25,
  "defaultMode": "Serial",
  "locale": "zh"
}
```

| 项 | 含义 |
|----|------|
| `defaultMode` | `Serial`（占满全部槽，全机一套）或 `Parallel`（每个构建占 1 个槽） |
| `maxParallel` | 并行槽数量，默认 2 |
| `waitMinutes` | 等槽超时，超时非 0 退出 |
| `javaHome` | 本机 JAVA_HOME（设置页可改）。只保存，不作为编译默认 |
| `jdkRoot` | 兼容旧字段，与 `jdkRoots[0]` 同步 |
| `jdkRoots` | JDK 扫描根（自身 + 一层子目录），设置页可增删 |
| `scanWellKnownJdks` | 是否并入 Program Files 常见位置、JAVA_HOME*、JavaSoft（默认 true） |
| `locale` | `zh` 或 `en` |
| `theme` | 窗口外观：`system`（默认）/ `light` / `dark`，CLI 忽略 |
| `density` | 窗口密度：`comfortable`（默认）/ `compact`，CLI 忽略 |

并行模式下，`run` 会自动补 `--no-daemon`。直接跑 `gradlew` 时请自己加上，否则同一 daemon 仍可能把任务串在一起。

## 可选：拦截直接运行的 gradlew

**默认不安装。** 未执行下面的命令前，只有走 `gradle-queue.exe run` 的进程会排队；直接跑 `gradlew.bat` 与从前完全相同。打开窗口或保存配置都不会安装钩子。

安装后，本用户任意 `gradlew.bat` 也会在 Gradle 初始化阶段进队。钩子落在 Gradle 文档中的用户 init 目录，不改业务工程：

```text
%GRADLE_USER_HOME%\init.d\windows-gradle-queue.gradle
```

```powershell
gradle-queue.exe install-hook
gradle-queue.exe uninstall-hook
```

已经通过 `run` 启动的编译会设置 `WINDOWS_GRADLE_QUEUE_HELD=1`，钩子不再占第二次槽。扫描任务时使用 `WINDOWS_GRADLE_QUEUE_SKIP=1`，同样跳过。

钩子触发时 JVM 已经起来，不能再改这次构建选定的 JDK。Agent 应始终走 `run`，在启动 Gradle 之前等待。

## 工作原理

```text
窗口 / Agent
    └─ gradle-queue.exe          无参数 = UI；run = 入队
           ├─ queue.json         有序作业（串行只允许队首占槽）
           └─ slot-N.lock        内核独占锁（与 Java FileChannel.lock 同一范围）
                  └─ gradlew.bat  Job Object：父进程退出则停 wrapper；daemon 可脱离
                         └─ 可选 init 钩子   只拦截「绕过 exe 直接跑 wrapper」
```

锁和队列在 `%LOCALAPPDATA%\WindowsGradleQueueTools\`。持锁进程必须一直握着 `.lock` 句柄；被杀后由内核释放，其它等待者大约一秒内能拿到槽。不用命名信号量（计数会泄漏），也不用短命辅助进程占锁（辅助进程一退锁就没了）。

更细的协议见 [`docs/architecture.md`](docs/architecture.md)。

## Cursor Agent

把 [`cursor-skill/SKILL.md`](cursor-skill/SKILL.md) 拷到：

```text
%USERPROFILE%\.cursor\skills\windows-gradle-queue\SKILL.md
```

之后本机 Agent 编译 Android 时应调用 `gradle-queue.exe run`，而不是仓库里的 Wrapper。

## 非目标

- 不管其它电脑或云端 Agent，锁只在本机有效
- 不替代业务仓库 `gradle.properties` 里的 `org.gradle.java.installations.fromEnv`
- 不做 CI、不做 Gradle 发行版管理、不改业务工程源码
- 不做 Electron / 浏览器 / 常驻 Windows 服务
- 不保证「排队 + 编译」总时间短于 Agent 超时
