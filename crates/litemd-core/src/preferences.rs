//! 用户偏好：主题、语言、阅读排版与更新检查开关。

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Theme {
    Light,
    Dark,
    System,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Language {
    #[serde(rename = "zh-CN")]
    ZhCn,
    #[serde(rename = "en")]
    En,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Preferences {
    pub theme: Theme,
    pub language: Language,
    pub font_size: f64,
    pub font_family: String,
    pub line_height: f64,
    /// 正文最大宽度（像素）；0 表示铺满窗口。
    pub content_width: f64,
    pub code_highlight: bool,
    pub auto_check_updates: bool,
}

impl Default for Preferences {
    fn default() -> Self {
        Self {
            theme: Theme::System,
            language: Language::ZhCn,
            font_size: 16.0,
            font_family: String::new(),
            line_height: 1.7,
            content_width: 800.0,
            code_highlight: true,
            auto_check_updates: true,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_and_partial_json_roundtrip() {
        let preferences = Preferences::default();
        assert_eq!(preferences.theme, Theme::System);
        assert_eq!(preferences.language, Language::ZhCn);
        assert_eq!(preferences.font_size, 16.0);
        assert!(preferences.code_highlight);

        let json = serde_json::to_string(&preferences).unwrap();
        let back: Preferences = serde_json::from_str(&json).unwrap();
        assert_eq!(back, preferences);

        let partial: Preferences =
            serde_json::from_str(r#"{"theme":"dark","language":"en"}"#).unwrap();
        assert_eq!(partial.theme, Theme::Dark);
        assert_eq!(partial.language, Language::En);
        assert_eq!(partial.line_height, 1.7);
    }
}
