# Windows Gradle Queue Tools

本机多个进程（Cursor / Antigravity Agent、终端、IDE）同时编译 Android / Gradle 时，由**按需拉起、空闲自动退出的本地调度器（Local Broker）**统一编排，彻底解决：

- **多 Agent 同时编译单项目卡死**：项目级强互斥 + 同项目请求合并（Trailing Coalesce）+ 无输出看门狗 + 异常 `Draining` 精准清理孤儿 Daemon
- **多项目长时间阻塞**：同项目串行 + 跨项目按权重与可用内存水位并行（保留 Gradle Daemon + 自动 `--max-workers`）+ 短作业优先与老化防饥饿
- **Agent 10 分钟 Shell 超时中断编译**：异步 `submit` + 分段 `wait`（超时返回退出码 `124` 不杀构建）

详细设计见 [`docs/architecture.md`](docs/architecture.md)。

## 快速开始

### 编译

需要 Windows、Rust、MSVC、Node / pnpm：

```powershell
pnpm --dir ui install
.\build.cmd
```

产物：`target\release\gradle-queue.exe`。无参数打开窗口；带参数走同一份二进制的 CLI。

### AI Agent 推荐用法（异步分段等待，免疫 10 分钟超时）

```powershell
# 1. 提交构建（毫秒返回 JSON，含 jobId / coalesced / logPath）
gradle-queue.exe submit -p "<仓库绝对路径>" --json assembleDebug

# 2. 分段等待（默认 300 秒；退出码 0=成功，124=仍在运行请继续 wait，其它=编译失败）
gradle-queue.exe wait <jobId> --timeout 300
```

### 终端同步用法

```powershell
gradle-queue.exe run -p "<仓库绝对路径>" assembleDebug
```

`run` 内部等价于 `submit + wait`。即使客户端断开或超时，构建仍会在 Broker 中继续完成；重复提交同项目同任务会自动合并。

## 命令一览

| 命令 | 作用 |
|------|------|
| （无参数） | 打开 Tauri 桌面窗口 |
| `submit [任务…]` | 异步提交构建，立即返回 `jobId` |
| `wait <jobId>` | 流式等待作业结束；超时返回 `124` 且不取消构建 |
| `run [任务…]` | 同步提交并等待（支持 `--weight light|normal|heavy`、`--attach`） |
| `status` | 查看 Broker 状态、车道占用、可用内存与排队作业（支持 `--json`） |
| `logs <jobId>` | 查看作业日志尾部（`--tail N`） |
| `cancel <jobId> \| --all` | 取消排队或运行中作业（运行中作业进入 `Draining` 精准停该车道 Daemon） |
| `stop-daemons [--lane N]` | 精准清理指定车道或全部车道的 Gradle Daemon |
| `setup [--guard-mode ...]` | 一键本机集成：自动同步内置 Skill 到全部已安装 Agent（Cursor / Antigravity / Claude）、写入零锁 Fail-Fast 防绕过守卫、清理旧版遗留 |
| `teardown` | 一键卸载本机集成与守卫 |
| `config` | 查看或热更新配置（默认 `maxLanes=0` 自动策略、`daemonIsolation=auto`、`guardMode=agentOnly`） |
| `broker` | 运行本地 Named Pipe 调度器（通常自动按需拉起） |

## 配置（`config/config.json`）

```json
{
  "maxLanes": 2,
  "weightBudget": 4,
  "minFreeRamMb": 4096,
  "idleTimeoutSec": 360,
  "maxBuildMinutes": 30,
  "brokerIdleExitSec": 300,
  "isolateGradleUserHome": false,
  "javaHome": "",
  "jdkRoots": ["D:\\Dev\\Env\\Java"],
  "scanWellKnownJdks": true,
  "locale": "zh",
  "theme": "system",
  "density": "comfortable"
}
```

- `maxLanes=1` 即严格全机串行；`maxLanes=2+` 支持跨项目并行，同一项目始终绝对串行。
- `jdkRoots` 自动扫描并按仓库 `gradle-wrapper.properties` 匹配兼容 JDK（优先更高 LTS）；仅 `--java-home` 可单次钉死。
