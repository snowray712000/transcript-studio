//! 開過檔案的資料夾（新的在前），重啟後保留。只是加速用，讀寫失敗都忽略。

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

const MAX: usize = 20;

#[derive(Default)]
pub struct Recent {
    dirs: Mutex<Vec<PathBuf>>,
    /// None 只放記憶體。
    file: Option<PathBuf>,
}

impl Recent {
    pub fn load(file: Option<PathBuf>) -> Self {
        let mut dirs: Vec<PathBuf> = file
            .as_ref()
            .and_then(|f| fs::read(f).ok())
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default();
        dirs.truncate(MAX);
        Self { dirs: Mutex::new(dirs), file }
    }

    pub fn dirs(&self) -> Vec<PathBuf> {
        self.dirs.lock().unwrap().clone()
    }

    pub fn remember(&self, file: &Path) {
        let Some(dir) = file.parent() else { return };
        let mut dirs = self.dirs.lock().unwrap();
        dirs.retain(|d| d != dir);
        dirs.insert(0, dir.to_path_buf());
        dirs.truncate(MAX);
        let Some(target) = &self.file else { return };
        let Ok(json) = serde_json::to_vec(&*dirs) else { return };
        if target.parent().is_some_and(|p| fs::create_dir_all(p).is_ok()) {
            let _ = crate::transcript::write_atomic(target, &json, None);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn newest_first_capped_and_persisted() {
        let tmp = tempfile::tempdir().unwrap();
        let file = tmp.path().join("cfg/recent-dirs.json");
        let r = Recent::load(Some(file.clone()));
        for f in ["one/a.md", "two/b.md", "one/c.mp3"] {
            r.remember(Path::new(f));
        }
        assert_eq!(r.dirs(), [PathBuf::from("one"), "two".into()]);
        for i in 0..40 {
            r.remember(&PathBuf::from(format!("many/{i}/f")));
        }
        assert_eq!(r.dirs().len(), MAX);
        assert_eq!(Recent::load(Some(file)).dirs(), r.dirs());
    }
}
