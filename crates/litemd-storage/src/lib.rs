//! LiteMD 存储层：全新 JSON 格式、原子写与 `.bak` 备份。
//!
//! 本层只读写 `root` 目录下的新格式文件，不识别也不迁移旧版 Tauri 数据。

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use litemd_core::{
    Bookmark, Bookmarks, Preferences, ReadingProgress, ReadingProgressList, RecentFile, RecentFiles,
};
use serde::Serialize;
use serde::de::DeserializeOwned;

pub const PREFERENCES_FILE: &str = "preferences.json";
pub const READING_PROGRESS_FILE: &str = "reading_progress.json";
pub const RECENT_FILES_FILE: &str = "recent_files.json";
pub const BOOKMARKS_FILE: &str = "bookmarks.json";

/// 同一进程内的写入串行化，避免读-改-写丢失更新。
static STORAGE_LOCK: Mutex<()> = Mutex::new(());

fn lock_writes() -> std::sync::MutexGuard<'static, ()> {
    STORAGE_LOCK
        .lock()
        .unwrap_or_else(|error| error.into_inner())
}

/// 刷新父目录项，让 rename 在崩溃后仍可见；非 Unix 平台跳过。
fn sync_dir(path: &Path) -> std::io::Result<()> {
    #[cfg(unix)]
    {
        fs::File::open(path)?.sync_all()
    }
    #[cfg(not(unix))]
    {
        let _ = path;
        Ok(())
    }
}

#[derive(Debug)]
pub enum StorageError {
    Io(std::io::Error),
    Json(serde_json::Error),
    InvalidInput(String),
}

impl std::fmt::Display for StorageError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            StorageError::Io(error) => write!(f, "storage io error: {error}"),
            StorageError::Json(error) => write!(f, "storage json error: {error}"),
            StorageError::InvalidInput(message) => write!(f, "storage invalid input: {message}"),
        }
    }
}

impl std::error::Error for StorageError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            StorageError::Io(error) => Some(error),
            StorageError::Json(error) => Some(error),
            StorageError::InvalidInput(_) => None,
        }
    }
}

impl From<std::io::Error> for StorageError {
    fn from(error: std::io::Error) -> Self {
        StorageError::Io(error)
    }
}

impl From<serde_json::Error> for StorageError {
    fn from(error: serde_json::Error) -> Self {
        StorageError::Json(error)
    }
}

/// 以某个用户数据根目录为边界的 JSON 存储。
#[derive(Debug, Clone)]
pub struct Storage {
    root: PathBuf,
}

impl Storage {
    pub fn new(root: impl Into<PathBuf>) -> Result<Self, StorageError> {
        let storage = Self { root: root.into() };
        fs::create_dir_all(&storage.root)?;
        Ok(storage)
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    fn path(&self, name: &str) -> PathBuf {
        self.root.join(name)
    }

    fn backup_path(&self, name: &str) -> PathBuf {
        self.root.join(format!("{name}.bak"))
    }

    /// 读取 JSON；主文件损坏时回退到 `.bak`。文件不存在返回 `None`。
    fn load_json<T: DeserializeOwned>(&self, name: &str) -> Result<Option<T>, StorageError> {
        let path = self.path(name);
        match fs::read(&path) {
            Ok(bytes) => {
                if let Ok(value) = serde_json::from_slice::<T>(&bytes) {
                    return Ok(Some(value));
                }
                if let Ok(backup_bytes) = fs::read(self.backup_path(name)) {
                    if let Ok(value) = serde_json::from_slice::<T>(&backup_bytes) {
                        return Ok(Some(value));
                    }
                }
                let error = serde_json::from_slice::<T>(&bytes)
                    .err()
                    .expect("main json already failed to parse");
                Err(StorageError::Json(error))
            }
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                // 崩溃可能发生在「主文件 -> .bak」与「临时文件 -> 主文件」两次 rename 之间，
                // 此时主文件缺失但备份完整，必须从备份恢复可读性。
                let backup = self.backup_path(name);
                match fs::read(&backup) {
                    Ok(bytes) => serde_json::from_slice::<T>(&bytes)
                        .map(Some)
                        .map_err(StorageError::Json),
                    Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
                    Err(error) => Err(StorageError::Io(error)),
                }
            }
            Err(error) => Err(StorageError::Io(error)),
        }
    }

    fn load_or_default<T: DeserializeOwned + Default>(
        &self,
        name: &str,
    ) -> Result<T, StorageError> {
        Ok(self.load_json(name)?.unwrap_or_default())
    }

    /// 原子写：先写临时文件并 fsync，再与主文件替换；旧主文件保留为 `.bak`。
    fn save_json<T: Serialize>(&self, name: &str, value: &T) -> Result<(), StorageError> {
        let _guard = lock_writes();
        self.save_json_unlocked(name, value)
    }

    fn save_json_unlocked<T: Serialize>(&self, name: &str, value: &T) -> Result<(), StorageError> {
        fs::create_dir_all(&self.root)?;
        let json = serde_json::to_vec_pretty(value)?;
        let target = self.path(name);
        let backup = self.backup_path(name);
        let temp = self
            .root
            .join(format!(".{name}.{}.tmp", uuid::Uuid::new_v4()));
        {
            let mut file = fs::File::create(&temp)?;
            file.write_all(&json)?;
            file.sync_all()?;
        }
        if target.exists() {
            if backup.exists() {
                let _ = fs::remove_file(&backup);
            }
            if let Err(error) = fs::rename(&target, &backup) {
                let _ = fs::remove_file(&temp);
                return Err(StorageError::Io(error));
            }
            sync_dir(&self.root)?;
        }
        if let Err(error) = fs::rename(&temp, &target) {
            let _ = fs::remove_file(&temp);
            if backup.exists() && !target.exists() {
                let _ = fs::rename(&backup, &target);
            }
            return Err(StorageError::Io(error));
        }
        sync_dir(&self.root)?;
        Ok(())
    }

    // ---- 用户偏好 ----

    pub fn preferences(&self) -> Result<Preferences, StorageError> {
        self.load_or_default(PREFERENCES_FILE)
    }

    pub fn save_preferences(&self, preferences: &Preferences) -> Result<(), StorageError> {
        self.save_json(PREFERENCES_FILE, preferences)
    }

    // ---- 阅读进度 ----

    pub fn reading_progress(&self) -> Result<ReadingProgressList, StorageError> {
        self.load_or_default(READING_PROGRESS_FILE)
    }

    pub fn save_reading_progress(&self, list: &ReadingProgressList) -> Result<(), StorageError> {
        self.save_json(READING_PROGRESS_FILE, list)
    }

    pub fn upsert_reading_progress(
        &self,
        progress: ReadingProgress,
    ) -> Result<ReadingProgress, StorageError> {
        let _guard = lock_writes();
        let mut list = self.reading_progress()?;
        list.upsert(progress.clone());
        self.save_json_unlocked(READING_PROGRESS_FILE, &list)?;
        Ok(progress)
    }

    pub fn remove_reading_progress(&self, document_id: &str) -> Result<bool, StorageError> {
        let _guard = lock_writes();
        let mut list = self.reading_progress()?;
        let removed = list.remove(document_id);
        if removed {
            self.save_json_unlocked(READING_PROGRESS_FILE, &list)?;
        }
        Ok(removed)
    }

    // ---- 最近文件 ----

    pub fn recent_files(&self) -> Result<RecentFiles, StorageError> {
        self.load_or_default(RECENT_FILES_FILE)
    }

    pub fn save_recent_files(&self, files: &RecentFiles) -> Result<(), StorageError> {
        self.save_json(RECENT_FILES_FILE, files)
    }

    pub fn record_recent(
        &self,
        document_id: impl Into<String>,
        path: impl Into<String>,
        title: impl Into<String>,
        now: u64,
    ) -> Result<RecentFile, StorageError> {
        let _guard = lock_writes();
        let document_id = document_id.into();
        let mut files = self.recent_files()?;
        files.record(document_id.clone(), path, title, now);
        let saved = files
            .entries
            .iter()
            .find(|entry| entry.document_id == document_id)
            .cloned()
            .ok_or_else(|| {
                StorageError::InvalidInput("recent file was not recorded".to_string())
            })?;
        self.save_json_unlocked(RECENT_FILES_FILE, &files)?;
        Ok(saved)
    }

    pub fn toggle_recent_pin(&self, document_id: &str) -> Result<Option<bool>, StorageError> {
        let _guard = lock_writes();
        let mut files = self.recent_files()?;
        let pinned = files.toggle_pin(document_id);
        if pinned.is_some() {
            self.save_json_unlocked(RECENT_FILES_FILE, &files)?;
        }
        Ok(pinned)
    }

    pub fn remove_recent(&self, document_id: &str) -> Result<bool, StorageError> {
        let _guard = lock_writes();
        let mut files = self.recent_files()?;
        let removed = files.remove(document_id);
        if removed {
            self.save_json_unlocked(RECENT_FILES_FILE, &files)?;
        }
        Ok(removed)
    }

    // ---- 书签 ----

    pub fn bookmarks(&self) -> Result<Bookmarks, StorageError> {
        self.load_or_default(BOOKMARKS_FILE)
    }

    pub fn save_bookmarks(&self, bookmarks: &Bookmarks) -> Result<(), StorageError> {
        self.save_json(BOOKMARKS_FILE, bookmarks)
    }

    pub fn add_bookmark(&self, bookmark: Bookmark) -> Result<Bookmark, StorageError> {
        let _guard = lock_writes();
        let mut bookmarks = self.bookmarks()?;
        let saved = bookmarks.add(bookmark);
        self.save_json_unlocked(BOOKMARKS_FILE, &bookmarks)?;
        Ok(saved)
    }

    pub fn remove_bookmark(&self, bookmark_id: &str) -> Result<bool, StorageError> {
        let _guard = lock_writes();
        let mut bookmarks = self.bookmarks()?;
        let removed = bookmarks.remove(bookmark_id);
        if removed {
            self.save_json_unlocked(BOOKMARKS_FILE, &bookmarks)?;
        }
        Ok(removed)
    }

    pub fn bookmarks_for_document(&self, document_id: &str) -> Result<Vec<Bookmark>, StorageError> {
        Ok(self.bookmarks()?.for_document(document_id))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_storage() -> (tempfile::TempDir, Storage) {
        let dir = tempfile::tempdir().expect("tempdir");
        let storage = Storage::new(dir.path()).expect("storage");
        (dir, storage)
    }

    #[test]
    fn empty_directory_returns_defaults() {
        let (_dir, storage) = temp_storage();
        assert_eq!(storage.preferences().unwrap(), Preferences::default());
        assert!(storage.reading_progress().unwrap().entries.is_empty());
        assert!(storage.recent_files().unwrap().entries.is_empty());
        assert!(storage.bookmarks().unwrap().items.is_empty());
    }

    #[test]
    fn preferences_roundtrip_and_backup_fallback() {
        let (dir, storage) = temp_storage();
        let first = Preferences {
            theme: litemd_core::Theme::Dark,
            ..Preferences::default()
        };
        storage.save_preferences(&first).unwrap();

        let mut second = first.clone();
        second.font_size = 20.0;
        second.language = litemd_core::Language::En;
        storage.save_preferences(&second).unwrap();
        assert!(dir.path().join("preferences.json.bak").exists());
        assert_eq!(storage.preferences().unwrap(), second);

        fs::write(dir.path().join("preferences.json"), b"{not json").unwrap();
        assert_eq!(storage.preferences().unwrap(), first);
    }

    #[test]
    fn corrupt_without_backup_is_an_error_but_does_not_overwrite() {
        let (dir, storage) = temp_storage();
        fs::write(dir.path().join("preferences.json"), b"broken").unwrap();
        assert!(matches!(storage.preferences(), Err(StorageError::Json(_))));
        assert_eq!(
            fs::read(dir.path().join("preferences.json")).unwrap(),
            b"broken"
        );
    }

    #[test]
    fn missing_main_falls_back_to_backup() {
        let (dir, storage) = temp_storage();
        let first = Preferences {
            theme: litemd_core::Theme::Dark,
            ..Preferences::default()
        };
        storage.save_preferences(&first).unwrap();
        let mut second = first.clone();
        second.font_size = 20.0;
        storage.save_preferences(&second).unwrap();

        // 模拟崩溃发生在 main -> .bak 之后、temp -> main 之前。
        fs::remove_file(dir.path().join("preferences.json")).unwrap();
        assert_eq!(storage.preferences().unwrap(), first);
    }

    #[test]
    fn concurrent_bookmark_writes_are_not_lost() {
        let (_dir, storage) = temp_storage();
        let mut threads = Vec::new();
        for index in 0..8 {
            let storage = storage.clone();
            threads.push(std::thread::spawn(move || {
                storage
                    .add_bookmark(Bookmark::new(
                        "doc",
                        Some(format!("section-{index}")),
                        index as f64,
                        format!("Bookmark {index}"),
                        index,
                    ))
                    .unwrap();
            }));
        }
        for thread in threads {
            thread.join().unwrap();
        }
        let bookmarks = storage.bookmarks().unwrap();
        assert_eq!(bookmarks.items.len(), 8);
    }

    #[test]
    fn reading_progress_upsert_and_remove() {
        let (_dir, storage) = temp_storage();
        let progress = ReadingProgress {
            document_id: "doc".to_string(),
            anchor: Some("intro".to_string()),
            scroll_top: 100.0,
            progress_percent: 25.0,
            file_hash: "hash-a".to_string(),
            updated_at: 1,
        };
        storage.upsert_reading_progress(progress.clone()).unwrap();
        let mut updated = progress.clone();
        updated.scroll_top = 200.0;
        storage.upsert_reading_progress(updated.clone()).unwrap();
        let list = storage.reading_progress().unwrap();
        assert_eq!(list.entries.len(), 1);
        assert_eq!(list.get("doc"), Some(&updated));
        assert!(storage.remove_reading_progress("doc").unwrap());
        assert!(!storage.remove_reading_progress("doc").unwrap());
        assert!(storage.reading_progress().unwrap().entries.is_empty());
    }

    #[test]
    fn recent_files_record_pin_remove() {
        let (_dir, storage) = temp_storage();
        storage.record_recent("doc-a", "/a.md", "A", 10).unwrap();
        storage.record_recent("doc-b", "/b.md", "B", 20).unwrap();
        let pinned = storage.toggle_recent_pin("doc-a").unwrap();
        assert_eq!(pinned, Some(true));
        assert_eq!(storage.toggle_recent_pin("missing").unwrap(), None);
        let files = storage.recent_files().unwrap();
        let sorted = files.sorted();
        let ids: Vec<&str> = sorted
            .iter()
            .map(|file| file.document_id.as_str())
            .collect();
        assert_eq!(ids, vec!["doc-a", "doc-b"]);
        assert!(storage.remove_recent("doc-b").unwrap());
        assert!(!storage.remove_recent("doc-b").unwrap());
        assert!(!storage.recent_files().unwrap().entries.is_empty());
        assert_eq!(storage.recent_files().unwrap().entries.len(), 1);
    }

    #[test]
    fn bookmarks_add_list_remove() {
        let (_dir, storage) = temp_storage();
        let saved = storage
            .add_bookmark(Bookmark::new(
                "doc",
                Some("sec".to_string()),
                10.0,
                "Sec",
                5,
            ))
            .unwrap();
        assert_eq!(
            storage.bookmarks_for_document("doc").unwrap(),
            vec![saved.clone()]
        );
        assert!(storage.bookmarks_for_document("other").unwrap().is_empty());
        assert!(storage.remove_bookmark(&saved.id).unwrap());
        assert!(!storage.remove_bookmark(&saved.id).unwrap());
    }
}
