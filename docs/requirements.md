# 需求说明（v2）

## 1. 背景

本机多个 AI Agent（Cursor / Antigravity / 终端）会同时对单个或多个 Android 仓库执行 Gradle 构建：
- 多 Agent 同时编译同一工程容易触发 `.gradle` 缓存锁死、孤儿 Daemon 占锁或重复排队；
- 多工程串行排队叠加编译时间，容易超过 Agent 约 10 分钟的单次 Shell 超时；
- JDK 路径因机器而异，不能写进业务仓库。

本工具是本机统一入口，不进各业务 Git 仓库，不安装 Windows 服务。

## 2. 目标

1. **单一发布物**：一个 `gradle-queue.exe`，无参数打开桌面窗口，带参数作为 CLI 与按需自动拉起的本地 Broker。
2. **单项目防卡死**：同一项目绝对互斥；多 Agent 重复提交自动合并（Trailing Coalesce）；构建期无输出看门狗 + 异常中止 `Draining` 精准清理该车道 Daemon。
3. **多项目防长阻塞**：跨项目按权重（Light / Normal / Heavy）与可用物理内存水位并行，保留 Gradle Daemon 并自动注入 `--max-workers`，短作业优先且老化防饥饿。
4. **免疫 Agent 10 分钟超时**：提供异步 `submit` + 分段 `wait`（超时返回退出码 `124` 且不取消后台构建）。
5. **JDK 自动匹配**：入队前按仓库 Wrapper 自动匹配本机兼容 JDK（优先更高 LTS）；失败秒退不占车道；仅 `--java-home` 可单次钉死。
6. **桌面窗口（Tauri + WebView2 + `@yohu/ui`）**：查看队列与执行车道、实时取消作业或精准停车道 Daemon、热更新调度与内存保护参数、管理 JDK 清单、切换中英文与外观。

## 3. 非目标

- 不管其它电脑或云端 Agent，调度仅在本机有效。
- 不再维护 Gradle `init.d` Groovy 钩子（统一走 `gradle-queue` 入口）。
- 不做 CI、不做 Gradle 发行版管理、不改业务工程源码、不常驻 Windows 服务。
