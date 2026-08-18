mod cli;
mod console;
mod ui;

fn main() {
    if std::env::args_os().len() <= 1 {
        console::detach_if_orphan_console();
        if ui::run().is_err() {
            std::process::exit(1);
        }
        return;
    }
    console::attach_parent();
    std::process::exit(cli::main_cli());
}
