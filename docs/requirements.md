# 需求说明

## 1. 背景

本机多个 Cursor Agent 会同时对多个 Android 仓库执行 `gradlew`。两套全量编译抢 CPU/磁盘，容易拖到 Agent 约 10 分钟超时。

JDK 路径因机器而异，不能写进各业务仓库。本工具 `config.json` 的 `javaHome` 直接存 JDK 目录绝对路径，设置页可从 `jdkRoot` 扫描出的列表实时选择或浏览任意目录。

本工具是本机统一入口，不进各业务 Git 仓库。

## 2. 目标

1. Agent / 脚本编译 Android 工程时，调用 `gradle-queue.exe run`，而不是直接跑仓库里的 `gradlew.bat`。窗口与 Agent 共用这一个 exe。
2. 默认串行：同一时刻全机只跑一套 Gradle。
3. 可选有限并行：最多 N 套同时跑（默认 N=2）。
4. JDK 由 `config.json` 的 `javaHome` 直接指定（默认 `D:\Dev\Env\Java\jdk-21`），校验 `bin\java.exe`；`jdkRoot` 扫描生成设置页实时下拉列表。不依赖环境变量名间接解析。
5. Agent 被杀后，锁由内核回收，不能一直占到重启。
6. **可选**用户级 Gradle init 钩子：**默认不安装**。未安装时直接跑 `gradlew.bat` 与从前完全相同；只有显式 `install-hook` 或设置页点安装后才拦截。打开窗口、执行 `run`、保存配置都不得安装钩子。
7. 本机窗口（Tauri + 系统 WebView2 + `@yohu/ui`）：查看队列与槽位、改串行/并行与等待时间、切换中/英文与外观、可选安装或卸载钩子。
8. UI 与钩子加锁路径不得弹出或挂起 PowerShell/cmd 控制台窗口。CLI 只复用当前终端。
9. 界面与日志支持中/英文切换，默认中文。

## 3. 非目标

- 不管其它电脑、云端 Agent。锁只在本机有效。
- 不替代 `gradle.properties` 里的 `org.gradle.java.installations.fromEnv`。
- 不做 CI、不做 Gradle 发行版管理、不改业务工程源码。
- 不做 Electron、不捆绑浏览器运行时、不常驻 Windows 服务。窗口使用系统 WebView2。
- 不保证「排队 + 编译」总时间短于 10 分钟。
- 不在首次运行时自动安装 init 钩子。

## 4. 使用方式

```text
串行（默认）:
  gradle-queue.exe run assembleDebug

有限并行:
  gradle-queue.exe run --mode parallel assembleDebug
```

后面的参数原样传给该仓库的 `gradlew.bat`。以 `-` 开头的 Gradle 参数写在 `--` 后面。

## 5. 功能需求

| 编号 | 需求 | 优先级 |
|------|------|--------|
| F1 | 从 `-p/--project-dir` 或当前目录向上查找 `gradlew.bat` | 必须 |
| F2 | 默认 Mode=Serial，同时只允许 1 个 Gradle | 必须 |
| F3 | Mode=Parallel 时最多占用 1 个并行槽 | 必须 |
| F4 | 启动子进程前把 `JAVA_HOME` 设为指定环境变量的值，并从 User/Machine 注册表读取 | 必须 |
| F5 | 等待锁超时可配置（默认 25 分钟），超时非 0 退出 | 必须 |
| F6 | 持有锁的进程退出或被杀后，其它等待者能收回槽位 | 必须 |
| F7 | 标准输出带 `[GradleQueue]` 前缀；语言随 `locale` | 必须 |
| F8 | 退出码与 `gradlew` 一致 | 必须 |
| F9 | 可选用户 init 钩子：默认不安装；已安装则拦截；未安装则完全不拦截 | 必须 |
| F10 | 窗口：队列、槽位、配置、语言/外观、可选钩子；入队使用同一 exe 的 `run` | 必须 |
| F11 | 占用中的槽位可做进程级清理：结束占用 pid 及其子进程，内核释放锁 | 必须 |

## 6. 约束

- 仅 Windows。实现为一个 Rust + Tauri exe + 可选 Groovy 钩子。
- 配置在本工具目录 `config\config.json`。
- 业务仓库继续用各自的 `gradlew` / Gradle Wrapper。
