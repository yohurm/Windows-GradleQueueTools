//! 入口：无参数打开窗口；有参数走同一份 CLI（Agent / 终端）。
//! 控制台子系统：`run` 时父进程会等到编译结束。双击时关掉孤儿黑框。

fn main() {
    if std::env::args_os().len() <= 1 {
        gradle_queue::console::detach_if_orphan_console();
        if let Err(err) = gradle_queue_app_lib::run() {
            eprintln!("[GradleQueue] {err}");
            std::process::exit(1);
        }
        return;
    }
    gradle_queue::console::attach_parent();
    std::process::exit(gradle_queue::main_cli());
}
