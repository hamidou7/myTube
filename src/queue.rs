#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QueueItem {
    pub id: u64,
    pub url: String,
    pub title: String,
    pub is_playlist: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RemoveOutcome {
    NotFound,
    RemovedInactive,
    RemovedCurrent { next_index: Option<usize> },
}

#[derive(Debug, Default, Clone)]
pub struct PlayQueue {
    items: Vec<QueueItem>,
    current: Option<usize>,
    next_id: u64,
    repeat_one: bool,
}

impl PlayQueue {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn items(&self) -> &[QueueItem] {
        &self.items
    }

    pub fn current_index(&self) -> Option<usize> {
        self.current
    }

    pub fn current(&self) -> Option<&QueueItem> {
        self.current.and_then(|idx| self.items.get(idx))
    }

    pub fn repeat_one(&self) -> bool {
        self.repeat_one
    }

    pub fn set_repeat_one(&mut self, repeat: bool) {
        self.repeat_one = repeat;
    }

    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    pub fn len(&self) -> usize {
        self.items.len()
    }

    pub fn has_next(&self) -> bool {
        match self.current {
            Some(idx) => self.repeat_one || idx + 1 < self.items.len(),
            None => !self.items.is_empty(),
        }
    }

    pub fn has_previous(&self) -> bool {
        matches!(self.current, Some(idx) if idx > 0)
    }

    pub fn enqueue(
        &mut self,
        url: impl Into<String>,
        title: impl Into<String>,
        is_playlist: bool,
    ) -> usize {
        let item = self.build_item(url, title, is_playlist);
        self.items.push(item);
        self.items.len() - 1
    }

    pub fn play_now(
        &mut self,
        url: impl Into<String>,
        title: impl Into<String>,
        is_playlist: bool,
    ) -> &QueueItem {
        let item = self.build_item(url, title, is_playlist);
        let insert_idx = match self.current {
            Some(idx) => (idx + 1).min(self.items.len()),
            None => self.items.len(),
        };
        self.items.insert(insert_idx, item);
        self.current = Some(insert_idx);
        &self.items[insert_idx]
    }

    pub fn select(&mut self, index: usize) -> Option<&QueueItem> {
        if index < self.items.len() {
            self.current = Some(index);
            self.items.get(index)
        } else {
            None
        }
    }

    pub fn advance(&mut self) -> Option<&QueueItem> {
        if self.items.is_empty() {
            self.current = None;
            return None;
        }

        let next_idx = match self.current {
            Some(idx) if self.repeat_one => idx,
            Some(idx) if idx + 1 < self.items.len() => idx + 1,
            Some(_) => return None,
            None => 0,
        };
        self.current = Some(next_idx);
        self.items.get(next_idx)
    }

    pub fn previous(&mut self) -> Option<&QueueItem> {
        let idx = self.current?;
        if idx == 0 {
            return None;
        }
        let prev_idx = idx - 1;
        self.current = Some(prev_idx);
        self.items.get(prev_idx)
    }

    pub fn remove(&mut self, index: usize) -> RemoveOutcome {
        if index >= self.items.len() {
            return RemoveOutcome::NotFound;
        }
        self.items.remove(index);

        match self.current {
            None => RemoveOutcome::RemovedInactive,
            Some(curr) if index < curr => {
                self.current = Some(curr - 1);
                RemoveOutcome::RemovedInactive
            }
            Some(curr) if index > curr => RemoveOutcome::RemovedInactive,
            Some(curr) => {
                if self.items.is_empty() {
                    self.current = None;
                    RemoveOutcome::RemovedCurrent { next_index: None }
                } else {
                    let next = curr.min(self.items.len() - 1);
                    self.current = Some(next);
                    RemoveOutcome::RemovedCurrent {
                        next_index: Some(next),
                    }
                }
            }
        }
    }

    pub fn clear(&mut self) {
        self.items.clear();
        self.current = None;
    }

    pub fn update_current_title(&mut self, title: &str) {
        let cleaned = title.trim();
        if cleaned.is_empty() {
            return;
        }
        if let Some(idx) = self.current
            && let Some(item) = self.items.get_mut(idx)
        {
            item.title = cleaned.to_owned();
        }
    }

    fn build_item(
        &mut self,
        url: impl Into<String>,
        title: impl Into<String>,
        is_playlist: bool,
    ) -> QueueItem {
        let id = self.next_id;
        self.next_id += 1;
        QueueItem {
            id,
            url: url.into(),
            title: title.into(),
            is_playlist,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn enqueue_and_advance_through_tracks() {
        let mut q = PlayQueue::new();
        q.enqueue("https://youtu.be/aaa", "Track A", false);
        q.enqueue("https://youtu.be/bbb", "Track B", false);

        assert!(q.current().is_none());
        assert_eq!(q.advance().map(|t| t.title.as_str()), Some("Track A"));
        assert_eq!(q.advance().map(|t| t.title.as_str()), Some("Track B"));
        assert!(q.advance().is_none());
        assert_eq!(q.previous().map(|t| t.title.as_str()), Some("Track A"));
        assert!(q.previous().is_none());
    }

    #[test]
    fn play_now_inserts_after_current_and_selects_it() {
        let mut q = PlayQueue::new();
        q.enqueue("https://youtu.be/aaa", "Track A", false);
        q.enqueue("https://youtu.be/bbb", "Track B", false);
        q.select(0);

        let now = q.play_now("https://youtu.be/ccc", "Track C", false);
        assert_eq!(now.title, "Track C");
        assert_eq!(q.current_index(), Some(1));
        assert_eq!(q.items()[2].title, "Track B");
    }

    #[test]
    fn repeat_one_keeps_current_track_on_advance() {
        let mut q = PlayQueue::new();
        q.enqueue("https://youtu.be/aaa", "Track A", false);
        q.enqueue("https://youtu.be/bbb", "Track B", false);
        q.select(0);
        q.set_repeat_one(true);

        assert_eq!(q.advance().map(|t| t.title.as_str()), Some("Track A"));
        assert!(q.has_next());
    }

    #[test]
    fn remove_updates_current_index_correctly() {
        let mut q = PlayQueue::new();
        q.enqueue("https://youtu.be/1", "One", false);
        q.enqueue("https://youtu.be/2", "Two", false);
        q.enqueue("https://youtu.be/3", "Three", false);
        q.select(1);

        assert_eq!(q.remove(0), RemoveOutcome::RemovedInactive);
        assert_eq!(q.current_index(), Some(0));
        assert_eq!(q.current().map(|t| t.title.as_str()), Some("Two"));

        assert_eq!(
            q.remove(0),
            RemoveOutcome::RemovedCurrent {
                next_index: Some(0)
            }
        );
        assert_eq!(q.current().map(|t| t.title.as_str()), Some("Three"));

        assert_eq!(
            q.remove(0),
            RemoveOutcome::RemovedCurrent { next_index: None }
        );
        assert!(q.current().is_none());
    }

    #[test]
    fn update_current_title_ignores_blank_values() {
        let mut q = PlayQueue::new();
        q.play_now("https://youtu.be/1", "Fallback", false);
        q.update_current_title("   ");
        assert_eq!(q.current().map(|t| t.title.as_str()), Some("Fallback"));
        q.update_current_title("Lofi Hip Hop Radio");
        assert_eq!(
            q.current().map(|t| t.title.as_str()),
            Some("Lofi Hip Hop Radio")
        );
    }
}
