---
name: windows-gradle-queue
description: >-
  Run Android/Gradle builds on this Windows machine through
  Windows-GradleQueueTools so multiple Agents do not start overlapping
  gradlew processes. Use when compiling, assembling APKs, running
  gradlew/gradlew.bat, assembleDebug, assembleRelease, or any Gradle
  task in a local Android repo.
---

# Windows Gradle 队列

不要直接执行仓库里的 `gradlew` / `gradlew.bat`。统一调用：

`D:\A_yoprogram\Github_Gallery\Windows-GradleQueueTools\target\release\gradle-queue.exe`

无参数打开窗口。Agent 使用同一个 exe 的 `run` 子命令，并等到该进程退出（exe 是控制台子系统，不要用 `start` 把它甩到后台）。默认串行。只有用户明确要求并行时才加 `--mode parallel`。

## 命令

```powershell
D:\A_yoprogram\Github_Gallery\Windows-GradleQueueTools\target\release\gradle-queue.exe run -p "<仓库绝对路径>" assembleDebug
```

把 Gradle 任务写在 `run` 后面。需要 Release 时把 `assembleDebug` 换成 `assembleRelease`。

JDK 由 `config.json` 的 `javaHome` 指定（当前 `D:\Dev\Env\Java\jdk-21`），可用 `--java-home <路径>` 单次覆盖。

等锁可能超过 10 分钟：把该 Shell 调用的等待时间设到至少 25 分钟（与 `config.json` 的 `waitMinutes` 一致）。

## 不要做的事

- 不要用 `.\gradlew.bat` 或 `./gradlew` 绕过队列。
- 不要把 JDK 盘符路径写进业务仓库的 `gradle.properties`。
- 不要在未说明的情况下开 `--mode parallel`。
- 不要再调用旧的 `Invoke-GradleQueue.ps1`。
- 不要调用已删除的 `gradle-queue-ui.exe`；窗口就是无参数的 `gradle-queue.exe`。
