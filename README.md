# Windows Gradle 队列工具

本机多个 Agent 同时编译 Android 工程时，走这一入口，避免两套 `gradlew` 抢满机器。

不要把本工具复制进业务仓库。统一调用发布后的 `gradle-queue.exe`。

需求与设计见 `docs/requirements.md`、`docs/architecture.md`。

语言默认中文，可在窗口或配置里改成 English（`config/config.json` 的 `locale`）。

## 编译

本机 PATH 里的 Git `link.exe` 会挡住 MSVC 链接器，请用仓库里的脚本（会先加载 `vcvars64`）：

```powershell
.\build.cmd
```

生成：

- `target\release\gradle-queue.exe` — 给 Agent / 终端用，复用当前控制台
- `target\release\gradle-queue-ui.exe` — 窗口程序，无黑框

双击 `GradleQueueUI.cmd` 打开界面。

## 调用

在业务仓库根目录：

```powershell
D:\A_yoprogram\Github_Gallery\Windows-GradleQueueTools\target\release\gradle-queue.exe run assembleDebug
```

有限并行：

```powershell
...\gradle-queue.exe run --mode parallel assembleDebug
```

指定仓库与 JDK 环境变量：

```powershell
...\gradle-queue.exe run -p "D:\A_yoprogram\Github_Gallery\GGEC-Android-AutoTools" --java-home-var JAVA_HOME_21 assembleDebug
```

Gradle 以 `-` 开头的参数写在 `--` 后面：

```powershell
...\gradle-queue.exe run -p "<仓库>" -- assembleDebug --console=plain
```

## 配置

首次运行会把 `config/config.example.json` 复制为 `config/config.json`：

```json
{
  "maxParallel": 2,
  "javaHomeVar": "JAVA_HOME_21",
  "waitMinutes": 25,
  "defaultMode": "Serial",
  "locale": "zh"
}
```

## 自动拦截（可选）

安装后，本用户直接跑仓库里的 `gradlew.bat` 也会进队列。钩子在 Gradle JVM 内加锁，不会弹出 PowerShell 窗口。

```powershell
...\gradle-queue.exe install-hook
...\gradle-queue.exe uninstall-hook
```

## Agent

把 `cursor-skill/SKILL.md` 拷到 `%USERPROFILE%\.cursor\skills\windows-gradle-queue\SKILL.md`。未安装拦截时须走 `gradle-queue.exe run`。
