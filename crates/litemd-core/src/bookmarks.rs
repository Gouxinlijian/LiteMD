//! 书签：优先记录章节锚点，否则记录阅读百分比。

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Bookmark {
    pub id: String,
    pub document_id: String,
    pub anchor: Option<String>,
    pub progress_percent: f64,
    pub title: String,
    pub created_at: u64,
}

impl Bookmark {
    pub fn new(
        document_id: impl Into<String>,
        anchor: Option<String>,
        progress_percent: f64,
        title: impl Into<String>,
        created_at: u64,
    ) -> Self {
        Self {
            id: uuid::Uuid::new_v4().to_string(),
            document_id: document_id.into(),
            anchor,
            progress_percent: progress_percent.clamp(0.0, 100.0),
            title: title.into(),
            created_at,
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Bookmarks {
    pub items: Vec<Bookmark>,
}

impl Bookmarks {
    /// 新增书签；空 id 自动生成，相同 id 则替换。返回最终保存的书签。
    pub fn add(&mut self, mut bookmark: Bookmark) -> Bookmark {
        if bookmark.id.is_empty() {
            bookmark.id = uuid::Uuid::new_v4().to_string();
        }
        bookmark.progress_percent = bookmark.progress_percent.clamp(0.0, 100.0);
        if let Some(existing) = self.items.iter_mut().find(|item| item.id == bookmark.id) {
            *existing = bookmark.clone();
        } else {
            self.items.push(bookmark.clone());
        }
        bookmark
    }

    pub fn remove(&mut self, bookmark_id: &str) -> bool {
        let before = self.items.len();
        self.items.retain(|item| item.id != bookmark_id);
        self.items.len() != before
    }

    pub fn for_document(&self, document_id: &str) -> Vec<Bookmark> {
        let mut items: Vec<Bookmark> = self
            .items
            .iter()
            .filter(|item| item.document_id == document_id)
            .cloned()
            .collect();
        items.sort_by(|left, right| {
            left.progress_percent
                .total_cmp(&right.progress_percent)
                .then_with(|| left.created_at.cmp(&right.created_at))
        });
        items
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn add_generates_id_and_clamps_percent() {
        let mut bookmarks = Bookmarks::default();
        let saved = bookmarks.add(Bookmark {
            id: String::new(),
            document_id: "doc".to_string(),
            anchor: Some("intro".to_string()),
            progress_percent: 120.0,
            title: "Intro".to_string(),
            created_at: 1,
        });
        assert!(!saved.id.is_empty());
        assert_eq!(saved.progress_percent, 100.0);
        assert_eq!(bookmarks.items.len(), 1);
    }

    #[test]
    fn list_is_filtered_and_ordered_and_remove_works() {
        let mut bookmarks = Bookmarks::default();
        let late = bookmarks.add(Bookmark::new("doc", None, 80.0, "late", 2));
        let early = bookmarks.add(Bookmark::new("doc", None, 10.0, "early", 3));
        bookmarks.add(Bookmark::new("other", None, 50.0, "other", 4));
        let titles: Vec<String> = bookmarks
            .for_document("doc")
            .into_iter()
            .map(|item| item.title)
            .collect();
        assert_eq!(titles, vec!["early".to_string(), "late".to_string()]);
        assert!(bookmarks.remove(&early.id));
        assert!(!bookmarks.remove("missing"));
        assert_eq!(bookmarks.for_document("doc").len(), 1);
        assert_eq!(bookmarks.for_document("doc")[0].id, late.id);
    }
}
