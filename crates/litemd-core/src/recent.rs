//! 最近文件：最多 20 条，支持标星置顶与移除。

use serde::{Deserialize, Serialize};

pub const RECENT_LIMIT: usize = 20;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RecentFile {
    pub document_id: String,
    pub path: String,
    pub title: String,
    pub last_opened_at: u64,
    pub pinned: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct RecentFiles {
    pub entries: Vec<RecentFile>,
}

impl RecentFiles {
    /// 记录一次打开：已有条目保留置顶状态并更新时间，超出上限时优先淘汰最旧的未置顶条目。
    pub fn touch(&mut self, file: RecentFile) {
        if let Some(existing) = self
            .entries
            .iter_mut()
            .find(|entry| entry.document_id == file.document_id)
        {
            existing.path = file.path;
            existing.title = file.title;
            existing.last_opened_at = file.last_opened_at;
        } else {
            self.entries.push(file);
        }
        self.enforce_limit();
    }

    pub fn record(
        &mut self,
        document_id: impl Into<String>,
        path: impl Into<String>,
        title: impl Into<String>,
        now: u64,
    ) {
        self.touch(RecentFile {
            document_id: document_id.into(),
            path: path.into(),
            title: title.into(),
            last_opened_at: now,
            pinned: false,
        });
    }

    /// 切换置顶状态，返回切换后的新状态；条目不存在时返回 `None`。
    pub fn toggle_pin(&mut self, document_id: &str) -> Option<bool> {
        let entry = self
            .entries
            .iter_mut()
            .find(|entry| entry.document_id == document_id)?;
        entry.pinned = !entry.pinned;
        Some(entry.pinned)
    }

    pub fn remove(&mut self, document_id: &str) -> bool {
        let before = self.entries.len();
        self.entries
            .retain(|entry| entry.document_id != document_id);
        self.entries.len() != before
    }

    /// 置顶优先，其次按最近打开时间倒序。
    pub fn sorted(&self) -> Vec<RecentFile> {
        let mut entries = self.entries.clone();
        entries.sort_by(|left, right| {
            right
                .pinned
                .cmp(&left.pinned)
                .then_with(|| right.last_opened_at.cmp(&left.last_opened_at))
        });
        entries
    }

    fn enforce_limit(&mut self) {
        while self.entries.len() > RECENT_LIMIT {
            let victim = self
                .entries
                .iter()
                .enumerate()
                .filter(|(_, entry)| !entry.pinned)
                .min_by_key(|(_, entry)| entry.last_opened_at)
                .map(|(index, _)| index)
                .or_else(|| {
                    self.entries
                        .iter()
                        .enumerate()
                        .min_by_key(|(_, entry)| entry.last_opened_at)
                        .map(|(index, _)| index)
                });
            if let Some(index) = victim {
                self.entries.remove(index);
            } else {
                break;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn file(id: &str, at: u64, pinned: bool) -> RecentFile {
        RecentFile {
            document_id: id.to_string(),
            path: format!("/{id}.md"),
            title: id.to_string(),
            last_opened_at: at,
            pinned,
        }
    }

    #[test]
    fn touch_dedupes_and_keeps_pin() {
        let mut files = RecentFiles::default();
        files.touch(file("a", 1, true));
        files.touch(file("a", 2, false));
        assert_eq!(files.entries.len(), 1);
        assert_eq!(files.entries[0].last_opened_at, 2);
        assert!(files.entries[0].pinned);
    }

    #[test]
    fn evicts_oldest_unpinned_beyond_limit() {
        let mut files = RecentFiles::default();
        files.touch(file("pinned", 0, true));
        for index in 1..=RECENT_LIMIT as u64 {
            files.touch(file(&format!("f{index}"), index, false));
        }
        assert_eq!(files.entries.len(), RECENT_LIMIT);
        assert!(
            files
                .entries
                .iter()
                .any(|entry| entry.document_id == "pinned")
        );
        assert!(files.entries.iter().all(|entry| entry.document_id != "f1"));
        assert!(files.entries.iter().any(|entry| entry.document_id == "f20"));
    }

    #[test]
    fn sorting_and_pin_toggle_work() {
        let mut files = RecentFiles::default();
        files.touch(file("older", 1, false));
        files.touch(file("newer", 2, false));
        files.touch(file("pin", 3, false));
        assert_eq!(files.toggle_pin("pin"), Some(true));
        let sorted = files.sorted();
        let ids: Vec<&str> = sorted
            .iter()
            .map(|entry| entry.document_id.as_str())
            .collect();
        assert_eq!(ids, vec!["pin", "newer", "older"]);
        assert_eq!(files.toggle_pin("missing"), None);
    }
}
