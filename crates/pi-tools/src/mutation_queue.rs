use std::collections::HashMap;
use std::ffi::OsString;
use std::future::Future;
use std::path::{Component, Path, PathBuf};
use std::sync::Arc;

use tokio::sync::Mutex;

#[derive(Debug, Default)]
pub struct FileMutationQueue {
    locks: Mutex<HashMap<PathBuf, Arc<Mutex<()>>>>,
}

impl FileMutationQueue {
    /// Runs `mutation` after acquiring the per-path queue lock.
    ///
    /// # Errors
    ///
    /// Returns the error produced by `mutation`.
    pub async fn mutate<F, Fut, T, E>(&self, path: PathBuf, mutation: F) -> Result<T, E>
    where
        F: FnOnce(PathBuf) -> Fut,
        Fut: Future<Output = Result<T, E>>,
    {
        let key = normalize_queue_path(&path);
        let path_lock = {
            let mut locks = self.locks.lock().await;
            Arc::clone(locks.entry(key.clone()).or_default())
        };
        let result = {
            let _guard = path_lock.lock().await;
            mutation(path).await
        };

        let mut locks = self.locks.lock().await;
        if Arc::strong_count(&path_lock) == 2 {
            if let Some(current_lock) = locks.get(&key) {
                if Arc::ptr_eq(current_lock, &path_lock) {
                    locks.remove(&key);
                }
            }
        }

        result
    }

    #[cfg(debug_assertions)]
    pub async fn tracked_paths_len(&self) -> usize {
        self.locks.lock().await.len()
    }
}

fn normalize_queue_path(path: &Path) -> PathBuf {
    let absolute = if path.is_absolute() {
        path.to_path_buf()
    } else {
        std::env::current_dir().map_or_else(|_| path.to_path_buf(), |cwd| cwd.join(path))
    };

    if absolute.exists() {
        return absolute
            .canonicalize()
            .unwrap_or_else(|_| normalize_lexical(&absolute));
    }

    canonicalize_existing_prefix(&absolute).unwrap_or_else(|| normalize_lexical(&absolute))
}

fn canonicalize_existing_prefix(path: &Path) -> Option<PathBuf> {
    let mut ancestor = path;
    let mut missing_components: Vec<OsString> = Vec::new();
    while !ancestor.exists() {
        let file_name = ancestor.file_name()?;
        missing_components.push(file_name.to_owned());
        ancestor = ancestor.parent()?;
    }

    let mut canonical = ancestor.canonicalize().ok()?;
    for component in missing_components.iter().rev() {
        canonical.push(component);
    }
    Some(canonical)
}

fn normalize_lexical(path: &Path) -> PathBuf {
    let mut normalized = PathBuf::new();
    for component in path.components() {
        match component {
            Component::CurDir => {}
            Component::ParentDir => {
                normalized.pop();
            }
            Component::Normal(part) => normalized.push(part),
            Component::Prefix(prefix) => normalized.push(prefix.as_os_str()),
            Component::RootDir => normalized.push(component.as_os_str()),
        }
    }
    normalized
}
