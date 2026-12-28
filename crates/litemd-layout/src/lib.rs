//! 跨平台块高度缓存与虚拟窗口计算。
//!
//! 平台壳只负责测量可见块并回报高度；这里用 Fenwick 树保存高度前缀和，
//! 让单块高度更新、可见区间查询与锚点偏移都保持 O(log n)。

use std::fmt;

/// 块高度不允许为负、NaN 或无穷。
#[derive(Debug, Clone, PartialEq)]
pub enum LayoutError {
    IndexOutOfBounds { index: usize, block_count: usize },
    InvalidHeight { index: usize, height: f32 },
    InvalidBlockCount { block_count: usize },
}

impl fmt::Display for LayoutError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::IndexOutOfBounds { index, block_count } => {
                write!(
                    f,
                    "block index {index} is out of bounds for {block_count} blocks"
                )
            }
            Self::InvalidHeight { index, height } => {
                write!(f, "block {index} has invalid height {height}")
            }
            Self::InvalidBlockCount { block_count } => {
                write!(f, "block count {block_count} exceeds supported range")
            }
        }
    }
}

impl std::error::Error for LayoutError {}

/// 可见块区间 `[start, end)`。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VisibleRange {
    pub start: usize,
    pub end: usize,
}

impl VisibleRange {
    pub fn is_empty(&self) -> bool {
        self.start >= self.end
    }

    pub fn len(&self) -> usize {
        self.end.saturating_sub(self.start)
    }
}

/// 块高度表与虚拟窗口计算器。
///
/// 高度以逻辑点为单位；`block_top(i)` / `total_height()` 为逻辑点偏移。
#[derive(Debug, Clone)]
pub struct Layout {
    heights: Vec<f32>,
    /// 1-based Fenwick 树，保存高度和。
    bit: Vec<f64>,
    default_height: f32,
    total: f64,
}

impl Layout {
    pub fn new(block_count: usize, default_height: f32) -> Result<Self, LayoutError> {
        validate_height(0, default_height)?;
        // 限制在 Fenwick 索引可安全表达的范围内；实际文档远小于该上限。
        if block_count > (1usize << 30) {
            return Err(LayoutError::InvalidBlockCount { block_count });
        }
        let mut layout = Self {
            heights: vec![default_height; block_count],
            bit: vec![0.0; block_count + 1],
            default_height,
            total: 0.0,
        };
        layout.rebuild();
        Ok(layout)
    }

    pub fn with_default(block_count: usize) -> Result<Self, LayoutError> {
        Self::new(block_count, 24.0)
    }

    pub fn block_count(&self) -> usize {
        self.heights.len()
    }

    pub fn default_height(&self) -> f32 {
        self.default_height
    }

    pub fn height(&self, index: usize) -> Option<f32> {
        self.heights.get(index).copied()
    }

    pub fn set_height(&mut self, index: usize, height: f32) -> Result<(), LayoutError> {
        let block_count = self.block_count();
        let old = *self
            .heights
            .get(index)
            .ok_or(LayoutError::IndexOutOfBounds { index, block_count })?;
        validate_height(index, height)?;
        self.heights[index] = height;
        self.add(index, f64::from(height) - f64::from(old));
        Ok(())
    }

    pub fn set_heights(&mut self, start: usize, heights: &[f32]) -> Result<(), LayoutError> {
        let block_count = self.block_count();
        if start > block_count || heights.len() > block_count - start {
            return Err(LayoutError::IndexOutOfBounds {
                index: start.saturating_add(heights.len()),
                block_count,
            });
        }
        for (offset, &height) in heights.iter().enumerate() {
            validate_height(start + offset, height)?;
        }
        for (offset, &height) in heights.iter().enumerate() {
            let index = start + offset;
            let old = self.heights[index];
            self.heights[index] = height;
            self.add(index, f64::from(height) - f64::from(old));
        }
        Ok(())
    }

    /// 流式索引发现更多块时扩展高度表；已有块高度保持不变。
    pub fn resize(&mut self, block_count: usize) -> Result<(), LayoutError> {
        if block_count > (1usize << 30) {
            return Err(LayoutError::InvalidBlockCount { block_count });
        }
        let old = self.block_count();
        match block_count.cmp(&old) {
            std::cmp::Ordering::Greater => {
                self.heights.resize(block_count, self.default_height);
                self.bit.resize(block_count + 1, 0.0);
                for index in old..block_count {
                    self.add(index, f64::from(self.default_height));
                }
            }
            std::cmp::Ordering::Less => {
                self.heights.truncate(block_count);
                self.rebuild();
            }
            std::cmp::Ordering::Equal => {}
        }
        Ok(())
    }

    /// 重新设置全部块数与默认高度，丢弃已测高度。
    pub fn reset(&mut self, block_count: usize, default_height: f32) -> Result<(), LayoutError> {
        validate_height(0, default_height)?;
        if block_count > (1usize << 30) {
            return Err(LayoutError::InvalidBlockCount { block_count });
        }
        self.heights = vec![default_height; block_count];
        self.bit = vec![0.0; block_count + 1];
        self.default_height = default_height;
        self.total = 0.0;
        self.rebuild();
        Ok(())
    }

    pub fn total_height(&self) -> f64 {
        self.total
    }

    /// 第 `index` 块顶部相对文档顶部的偏移；越界返回 `None`。
    pub fn block_top(&self, index: usize) -> Option<f64> {
        (index < self.block_count()).then(|| self.prefix_sum(index))
    }

    pub fn block_bottom(&self, index: usize) -> Option<f64> {
        (index < self.block_count()).then(|| self.prefix_sum(index + 1))
    }

    /// 包含 `offset` 的块；空文档返回 `None`。
    ///
    /// 偏移超出总高度时返回最后一块；零高度块会被跳过（若有）。
    pub fn block_at_offset(&self, offset: f64) -> Option<usize> {
        let n = self.block_count();
        if n == 0 {
            return None;
        }
        let offset = offset.max(0.0);
        let mut index = self.prefix_count_at_most(offset).min(n - 1);
        while index + 1 < n && self.heights[index] == 0.0 {
            index += 1;
        }
        Some(index)
    }

    /// 计算当前滚动位置与视口内需要渲染的块区间。
    ///
    /// `scroll_top` 为负按 0 处理；`viewport` 非正或文档为空返回空区间。
    pub fn visible_range(&self, scroll_top: f64, viewport: f64) -> VisibleRange {
        let n = self.block_count();
        if n == 0 || viewport <= 0.0 {
            return VisibleRange { start: 0, end: 0 };
        }
        let scroll_top = scroll_top.max(0.0);
        let bottom = scroll_top + viewport;
        if bottom <= 0.0 {
            return VisibleRange { start: 0, end: 0 };
        }
        let mut start = self.prefix_count_at_most(scroll_top).min(n);
        while start < n {
            let block_bottom = self.prefix_sum(start + 1);
            if self.heights[start] > 0.0 && block_bottom > scroll_top {
                break;
            }
            start += 1;
        }
        // `prefix_count_less_than` 返回的是顶部仍小于 bottom 的最后一块索引 + 1；
        // 可见区间右端需要再包含这一块，故加一并夹紧。
        let mut end = (self.prefix_count_less_than(bottom) + 1).min(n);
        end = end.max(start);
        while end > start && self.heights[end - 1] == 0.0 {
            end -= 1;
        }
        VisibleRange { start, end }
    }

    /// 将第 `index` 块放到视口 `ratio` 位置所需的滚动偏移，并夹紧到非负。
    pub fn anchor_offset(&self, index: usize, viewport: f64, ratio: f32) -> Option<f64> {
        let top = self.block_top(index)?;
        let ratio = f64::from(ratio.clamp(0.0, 1.0));
        Some((top - viewport.max(0.0) * ratio).max(0.0))
    }

    fn rebuild(&mut self) {
        self.bit.fill(0.0);
        for index in 0..self.block_count() {
            self.bit[index + 1] = f64::from(self.heights[index]);
        }
        // 线性建立 Fenwick 树：bit[i] 先存原值，再累加到父节点。
        for index in 1..=self.block_count() {
            let parent = index + (index & index.wrapping_neg());
            if parent <= self.block_count() {
                self.bit[parent] += self.bit[index];
            }
        }
        self.total = self.prefix_sum(self.block_count());
    }

    fn add(&mut self, index: usize, delta: f64) {
        if delta != 0.0 {
            self.total += delta;
        }
        let mut position = index + 1;
        while position < self.bit.len() {
            self.bit[position] += delta;
            position += position & (!position + 1);
        }
    }

    fn prefix_sum(&self, count: usize) -> f64 {
        let mut sum = 0.0;
        let mut position = count.min(self.block_count());
        while position > 0 {
            sum += self.bit[position];
            position &= position - 1;
        }
        sum
    }

    /// 返回前缀和 <= `offset` 的最大块数量（0..=n）。
    fn prefix_count_at_most(&self, offset: f64) -> usize {
        let n = self.block_count();
        let mut position = 0usize;
        let mut sum = 0.0f64;
        let mut step = if n == 0 {
            0
        } else {
            1usize << (usize::BITS - 1 - n.leading_zeros())
        };
        while step > 0 {
            let next = position + step;
            if next <= n && sum + self.bit[next] <= offset {
                position = next;
                sum += self.bit[next];
            }
            step >>= 1;
        }
        position
    }

    /// 返回前缀和 < `offset` 的最大块数量（0..=n）。
    fn prefix_count_less_than(&self, offset: f64) -> usize {
        if offset <= 0.0 {
            return 0;
        }
        let n = self.block_count();
        let mut position = 0usize;
        let mut sum = 0.0f64;
        let mut step = if n == 0 {
            0
        } else {
            1usize << (usize::BITS - 1 - n.leading_zeros())
        };
        while step > 0 {
            let next = position + step;
            if next <= n && sum + self.bit[next] < offset {
                position = next;
                sum += self.bit[next];
            }
            step >>= 1;
        }
        position
    }
}

fn validate_height(index: usize, height: f32) -> Result<(), LayoutError> {
    if height.is_finite() && height >= 0.0 {
        Ok(())
    } else {
        Err(LayoutError::InvalidHeight { index, height })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn layout_with(heights: &[f32]) -> Layout {
        let mut layout = Layout::new(heights.len(), 0.0).unwrap();
        layout.set_heights(0, heights).unwrap();
        layout
    }

    #[test]
    fn offsets_and_total_height_track_updates() {
        let mut layout = layout_with(&[10.0, 20.0, 30.0]);
        assert_eq!(layout.total_height(), 60.0);
        assert_eq!(layout.block_top(0), Some(0.0));
        assert_eq!(layout.block_top(1), Some(10.0));
        assert_eq!(layout.block_top(2), Some(30.0));
        assert_eq!(layout.block_bottom(2), Some(60.0));
        assert_eq!(layout.block_top(3), None);

        layout.set_height(1, 5.0).unwrap();
        assert_eq!(layout.total_height(), 45.0);
        assert_eq!(layout.block_top(2), Some(15.0));
        assert_eq!(layout.block_at_offset(15.0), Some(2));
        assert_eq!(layout.block_at_offset(999.0), Some(2));
    }

    #[test]
    fn rejects_invalid_heights_and_out_of_bounds_updates() {
        let mut layout = Layout::new(2, 10.0).unwrap();
        assert!(matches!(
            layout.set_height(2, 1.0),
            Err(LayoutError::IndexOutOfBounds { index: 2, .. })
        ));
        assert!(matches!(
            layout.set_height(0, -1.0),
            Err(LayoutError::InvalidHeight { index: 0, .. })
        ));
        assert!(matches!(
            layout.set_height(0, f32::NAN),
            Err(LayoutError::InvalidHeight { .. })
        ));
        assert!(matches!(
            layout.set_heights(1, &[1.0, 2.0]),
            Err(LayoutError::IndexOutOfBounds { .. })
        ));
    }

    #[test]
    fn visible_range_matches_blocks_intersecting_viewport() {
        let layout = layout_with(&[10.0, 20.0, 30.0]);
        assert_eq!(
            layout.visible_range(0.0, 25.0),
            VisibleRange { start: 0, end: 2 }
        );
        assert_eq!(
            layout.visible_range(9.0, 2.0),
            VisibleRange { start: 0, end: 2 }
        );
        assert_eq!(
            layout.visible_range(10.0, 1.0),
            VisibleRange { start: 1, end: 2 }
        );
        assert_eq!(
            layout.visible_range(30.0, 10.0),
            VisibleRange { start: 2, end: 3 }
        );
        assert_eq!(
            layout.visible_range(200.0, 10.0),
            VisibleRange { start: 3, end: 3 }
        );
        assert_eq!(
            layout.visible_range(0.0, 0.0),
            VisibleRange { start: 0, end: 0 }
        );
        assert!(layout.visible_range(0.0, 25.0).len() == 2);
    }

    #[test]
    fn zero_height_blocks_are_skipped() {
        let layout = layout_with(&[0.0, 10.0, 0.0, 20.0]);
        assert_eq!(
            layout.visible_range(0.0, 10.0),
            VisibleRange { start: 1, end: 2 }
        );
        assert_eq!(
            layout.visible_range(0.0, 30.0),
            VisibleRange { start: 1, end: 4 }
        );
        assert_eq!(layout.block_at_offset(0.0), Some(1));
    }

    #[test]
    fn empty_layout_and_anchor_offset() {
        let empty = Layout::new(0, 24.0).unwrap();
        assert_eq!(empty.block_at_offset(0.0), None);
        assert_eq!(
            empty.visible_range(0.0, 100.0),
            VisibleRange { start: 0, end: 0 }
        );

        let layout = layout_with(&[100.0, 200.0, 300.0]);
        assert_eq!(layout.anchor_offset(2, 100.0, 0.0), Some(300.0));
        assert_eq!(layout.anchor_offset(2, 100.0, 0.5), Some(250.0));
        assert_eq!(layout.anchor_offset(0, 100.0, 0.5), Some(0.0));
        assert_eq!(layout.anchor_offset(9, 100.0, 0.5), None);
    }

    #[test]
    fn resize_preserves_measured_heights_and_rebuilds_for_shrink() {
        let mut layout = Layout::new(2, 24.0).unwrap();
        layout.set_heights(0, &[10.0, 20.0]).unwrap();
        layout.resize(4).unwrap();
        assert_eq!(layout.block_count(), 4);
        assert_eq!(layout.height(1), Some(20.0));
        assert_eq!(layout.height(3), Some(24.0));
        assert_eq!(layout.total_height(), 10.0 + 20.0 + 24.0 + 24.0);

        layout.resize(1).unwrap();
        assert_eq!(layout.total_height(), 10.0);
        assert_eq!(layout.block_top(1), None);
    }

    #[test]
    fn large_layout_queries_stay_logarithmic() {
        let layout = Layout::new(200_000, 24.0).unwrap();
        let range = layout.visible_range(4_000_000.0, 800.0);
        assert!(range.start > 0);
        assert!(range.len() > 20);
        assert!(range.len() < 50);
    }
}
