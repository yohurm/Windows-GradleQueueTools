use crate::i18n::{self, Locale};
use crate::paths;
use std::fs;
use std::path::Path;

pub fn is_installed() -> bool {
    paths::hook_path().is_file()
}

pub fn install(locale: Locale) -> anyhow::Result<std::path::PathBuf> {
    let template = paths::hook_template_path();
    if !template.is_file() {
        anyhow::bail!(
            "{}: {}",
            i18n::t(locale, "hook_missing"),
            template.display()
        );
    }
    let hook_path = paths::hook_path();
    if let Some(dir) = hook_path.parent() {
        fs::create_dir_all(dir)?;
    }
    let home = paths::queue_home();
    let home_literal = groovy_file_literal(&home);
    let text = fs::read_to_string(&template)?.replace("__QUEUE_HOME__", &home_literal);
    paths::atomic_write(&hook_path, text.as_bytes())?;
    i18n::log(locale, "hook_installed", &hook_path.display().to_string());
    Ok(hook_path)
}

pub fn uninstall(locale: Locale) -> anyhow::Result<()> {
    let hook_path = paths::hook_path();
    if hook_path.is_file() {
        fs::remove_file(&hook_path)?;
        i18n::log(locale, "hook_removed", &hook_path.display().to_string());
    }
    Ok(())
}

fn groovy_file_literal(path: &Path) -> String {
    path.to_string_lossy()
        .replace('\\', "/")
        .replace('\'', "\\'")
        .replace('$', "\\$")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn groovy_file_literal_escapes_quotes_and_slashes() {
        let p = Path::new(r"D:\Tools\O'Brien\$Home\Queue");
        assert_eq!(groovy_file_literal(p), "D:/Tools/O\\'Brien/\\$Home/Queue");
    }
}
