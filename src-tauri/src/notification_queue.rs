use std::collections::VecDeque;

// Small Windows notification sets (at most 256 entries). Keeping keys and
// values together means callbacks can remove entries without stale queue keys.
pub(crate) struct NotificationQueue<T, const CAP: usize>(VecDeque<(String, T)>);

impl<T, const CAP: usize> Default for NotificationQueue<T, CAP> {
    fn default() -> Self {
        Self(VecDeque::new())
    }
}

impl<T, const CAP: usize> NotificationQueue<T, CAP> {
    // Every insertion is newest, including a return from a WebView2 callback.
    // Return the retired object so callers can release it outside their guard.
    pub(crate) fn insert(&mut self, key: String, value: T) -> Option<T> {
        let replaced = self.remove(&key);
        self.0.push_back((key, value));
        if self.0.len() > CAP {
            self.0.pop_front().map(|(_, value)| value)
        } else {
            replaced
        }
    }

    pub(crate) fn remove(&mut self, key: &str) -> Option<T> {
        let index = self.0.iter().position(|(id, _)| id == key)?;
        self.0.remove(index).map(|(_, value)| value)
    }

    pub(crate) fn into_values(self) -> impl Iterator<Item = T> {
        self.0.into_iter().map(|(_, value)| value)
    }

    #[cfg_attr(not(windows), allow(dead_code))]
    pub(crate) fn take_where(&mut self, mut predicate: impl FnMut(&T) -> bool) -> Vec<T> {
        let mut taken = Vec::new();
        let mut remaining = VecDeque::with_capacity(self.0.len());
        while let Some((key, value)) = self.0.pop_front() {
            if predicate(&value) {
                taken.push(value);
            } else {
                remaining.push_back((key, value));
            }
        }
        self.0 = remaining;
        taken
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn check_overflow<const CAP: usize>() {
        let mut items = NotificationQueue::<usize, CAP>::default();
        for i in 0..CAP {
            assert_eq!(items.insert(i.to_string(), i), None);
        }
        for i in CAP..CAP * 2 {
            assert_eq!(items.insert(i.to_string(), i), Some(i - CAP));
            assert_eq!(items.remove(&(i - CAP).to_string()), None);
        }
        for i in CAP..CAP * 2 {
            assert_eq!(items.remove(&i.to_string()), Some(i));
        }
    }

    #[test]
    fn toast_overflow() {
        check_overflow::<100>();
    }

    #[test]
    fn native_overflow() {
        check_overflow::<256>();
    }

    #[test]
    fn replacement_and_callback_reinsertion_are_newest() {
        let mut items = NotificationQueue::<u8, 3>::default();
        items.insert("a".into(), 1);
        items.insert("b".into(), 2);
        items.insert("c".into(), 3);
        assert_eq!(items.insert("a".into(), 4), Some(1));
        let b = items.remove("b").unwrap();
        assert_eq!(items.insert("b".into(), b), None);
        assert_eq!(items.insert("d".into(), 5), Some(3));
        assert_eq!(items.into_values().collect::<Vec<_>>(), [4, 2, 5]);
    }

    #[test]
    fn take_where_extracts_matching_entries_and_preserves_order() {
        let mut items = NotificationQueue::<(u8, bool), 4>::default();
        items.insert("a".into(), (1, false));
        items.insert("b".into(), (2, true));
        items.insert("c".into(), (3, false));
        items.insert("d".into(), (4, true));
        assert_eq!(
            items.take_where(|(_, locked)| *locked),
            [(2, true), (4, true)]
        );
        assert_eq!(
            items.into_values().collect::<Vec<_>>(),
            [(1, false), (3, false)]
        );
    }
}
