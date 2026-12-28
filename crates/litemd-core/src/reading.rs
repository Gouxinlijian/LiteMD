//! 阅读进度：按文件哈希判断能否精确恢复滚动位置，否则按百分比对齐。

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ReadingProgress {
    pub document_id: String,
    pub anchor: Option<String>,
    pub scroll_top: f64,
    pub progress_percent: f64,
    pub file_hash: String,
    pub updated_at: u64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ResolvedPosition {
    pub anchor: Option<String>,
    pub scroll_top: f64,
    pub progress_percent: f64,
    pub matches_hash: bool,
}

impl ReadingProgress {
    pub fn resolve_for_hash(&self, current_hash: &str) -> ResolvedPosition {
        let progress_percent = self.progress_percent.clamp(0.0, 100.0);
        if self.file_hash == current_hash {
            ResolvedPosition {
                anchor: self.anchor.clone(),
                scroll_top: self.scroll_top.max(0.0),
                progress_percent,
                matches_hash: true,
            }
        } else {
            ResolvedPosition {
                anchor: None,
                scroll_top: 0.0,
                progress_percent,
                matches_hash: false,
            }
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct ReadingProgressList {
    pub entries: Vec<ReadingProgress>,
}

impl ReadingProgressList {
    pub fn get(&self, document_id: &str) -> Option<&ReadingProgress> {
        self.entries
            .iter()
            .find(|progress| progress.document_id == document_id)
    }

    pub fn upsert(&mut self, progress: ReadingProgress) {
        if let Some(existing) = self
            .entries
            .iter_mut()
            .find(|entry| entry.document_id == progress.document_id)
        {
            *existing = progress;
        } else {
            self.entries.push(progress);
        }
    }

    pub fn remove(&mut self, document_id: &str) -> bool {
        let before = self.entries.len();
        self.entries
            .retain(|progress| progress.document_id != document_id);
        self.entries.len() != before
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn progress() -> ReadingProgress {
        ReadingProgress {
            document_id: "doc".to_string(),
            anchor: Some("hello".to_string()),
            scroll_top: 420.5,
            progress_percent: 96.0,
            file_hash: "abc".to_string(),
            updated_at: 1,
        }
    }

    #[test]
    fn hash_match_restores_anchor_and_scroll() {
        let resolved = progress().resolve_for_hash("abc");
        assert!(resolved.matches_hash);
        assert_eq!(resolved.anchor.as_deref(), Some("hello"));
        assert_eq!(resolved.scroll_top, 420.5);
    }

    #[test]
    fn hash_mismatch_falls_back_to_percent() {
        let mut stale = progress();
        stale.progress_percent = 150.0;
        let resolved = stale.resolve_for_hash("changed");
        assert!(!resolved.matches_hash);
        assert_eq!(resolved.anchor, None);
        assert_eq!(resolved.scroll_top, 0.0);
        assert_eq!(resolved.progress_percent, 100.0);
    }

    #[test]
    fn list_upserts_and_removes_by_document() {
        let mut list = ReadingProgressList::default();
        list.upsert(progress());
        let mut updated = progress();
        updated.scroll_top = 10.0;
        list.upsert(updated.clone());
        assert_eq!(list.entries.len(), 1);
        assert_eq!(list.get("doc"), Some(&updated));
        assert!(list.remove("doc"));
        assert!(!list.remove("doc"));
        assert!(list.get("doc").is_none());
    }
}
