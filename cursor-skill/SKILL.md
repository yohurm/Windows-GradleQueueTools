---
name: windows-gradle-queue
description: >-
  Run Android/Gradle builds on this Windows machine through
  Windows-GradleQueueTools Local Broker so multiple Agents never deadlock on the
  same project or time out waiting in long multi-project queues. Use when
  compiling, assembling APKs, running gradlew/gradlew.bat, assembleDebug,
  assembleRelease, or any Gradle task in a local Android repo.
---

# Windows Gradle 队列（v2 Local Broker）

不要直接执行仓库里的 `gradlew` / `gradlew.bat`。统一调用：

`D:\A_yoprogram\Github_Gallery\Windows-GradleQueueTools\target\release\gradle-queue.exe`

本工具由按需拉起、空闲自动退出的本地 Broker 统一调度：
- **同项目强互斥 + 自动合并**：多个 Agent 同时编同一仓库不会互锁，等待队列中相同的任务会自动合并。
- **跨项目受控并行**：不同项目按权重（Light/Normal/Heavy）与本机可用内存水位并行，保留 Gradle Daemon。
- **自动匹配 JDK**：入队前按仓库 Wrapper 自动选择兼容 JDK，失败则立即退出不占车道。

## 推荐调用方式（异步 submit + wait，彻底避免 10 分钟 Shell 超时）

```powershell
# 1. 提交任务（毫秒返回 JSON，记录 jobId）
D:\A_yoprogram\Github_Gallery\Windows-GradleQueueTools\target\release\gradle-queue.exe submit -p "<仓库绝对路径>" --json assembleDebug

# 2. 分段等待（每次 300 秒；返回 0=成功，124=仍在执行/排队，继续调 wait；其它非 0=Gradle 编译失败）
D:\A_yoprogram\Github_Gallery\Windows-GradleQueueTools\target\release\gradle-queue.exe wait <jobId> --timeout 300
```

若 `wait` 返回退出码 `124`，**不要取消或重提**，继续调用 `wait <jobId> --offset <nextOffset> --timeout 300` 即可。

## 简单同步调用（适用于轻量快速任务）

```powershell
D:\A_yoprogram\Github_Gallery\Windows-GradleQueueTools\target\release\gradle-queue.exe run -p "<仓库绝对路径>" assembleDebug
```

以 `-` 开头的 Gradle 参数写在 `--` 后面。查看状态用 `status --json`，查看日志用 `logs <jobId> --tail 100`，取消作业用 `cancel <jobId>`。

## 不要做的事

- 不要用 `.\gradlew.bat` 或 `./gradlew` 绕过本地调度器。
- 不要把 JDK 盘符路径写进业务仓库的 `gradle.properties`。
- 不要因为 `wait` 返回 `124` 就重复提交新构建或强杀进程。
