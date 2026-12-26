use std::{collections::VecDeque, ops::Range};
use unicode_segmentation::UnicodeSegmentation;

const MAX_BODY: usize = 1024 * 1024;
const MAX_LINE: usize = 8192;
const MAX_HISTORY: usize = 4 * MAX_BODY;

#[derive(Clone, Copy, Default, PartialEq, Debug)]
pub(super) struct Selection {
    pub anchor: usize,
    pub cursor: usize,
}

impl Selection {
    pub fn range(self) -> Range<usize> {
        self.anchor.min(self.cursor)..self.anchor.max(self.cursor)
    }
}

struct Change {
    start: usize,
    removed: String,
    inserted: String,
    before: Selection,
}
impl Change {
    fn bytes(&self) -> usize {
        self.removed.len() + self.inserted.len()
    }
}

pub struct Buffer {
    pub text: String,
    pub(super) selection: Selection,
    pub(super) marked: Option<Range<usize>>,
    pub generation: u64,
    pub rejected: bool,
    pub(super) title: bool,
    undo: VecDeque<Change>,
    redo: Vec<Change>,
    history_bytes: usize,
    typing: bool,
    original: Option<(String, Selection)>,
}

pub fn supported(text: &str, title: bool) -> bool {
    text.len() <= MAX_BODY
        && (!title || !text.contains(['\n', '\r']))
        && text.split('\n').all(|line| line.len() <= MAX_LINE)
}

pub fn byte(text: &str, utf16: usize) -> usize {
    let mut n = 0;
    for (i, c) in text.char_indices() {
        if n >= utf16 {
            return i;
        }
        n += c.len_utf16();
    }
    text.len()
}

impl Buffer {
    pub(super) fn new(text: String, title: bool) -> Self {
        Self {
            text,
            title,
            selection: Selection::default(),
            marked: None,
            generation: 0,
            rejected: false,
            undo: VecDeque::new(),
            redo: Vec::new(),
            history_bytes: 0,
            typing: false,
            original: None,
        }
    }

    pub fn composing(&self) -> bool {
        self.original.is_some()
    }

    pub(super) fn utf16(&self, n: usize) -> usize {
        self.text[..n].encode_utf16().count()
    }
    pub(super) fn bytes(&self, range: Range<usize>) -> Selection {
        Selection {
            anchor: byte(&self.text, range.start),
            cursor: byte(&self.text, range.end),
        }
    }
    pub(super) fn select(&mut self, to: usize, extend: bool) {
        if !extend {
            self.selection.anchor = to;
        }
        self.selection.cursor = to;
        self.typing = false;
    }
    pub(super) fn horizontal(&self, right: bool, word: bool) -> usize {
        let i = self.selection.cursor;
        if right {
            let tail = &self.text[i..];
            i + if word {
                tail.unicode_word_indices()
                    .next()
                    .map_or(tail.len(), |(p, s)| p + s.len())
            } else {
                tail.graphemes(true).next().map_or(0, str::len)
            }
        } else {
            let head = &self.text[..i];
            if word {
                head.unicode_word_indices()
                    .next_back()
                    .map_or(0, |(p, _)| p)
            } else {
                head.grapheme_indices(true)
                    .next_back()
                    .map_or(0, |(p, _)| p)
            }
        }
    }

    pub(super) fn cancel(&mut self) {
        if let Some((text, selection)) = self.original.take() {
            self.text = text;
            self.selection = selection;
            self.marked = None;
        }
    }

    fn accepts(&self, range: &Range<usize>, new: &str) -> bool {
        if self.text.len() - range.len() + new.len() > MAX_BODY || !supported(new, self.title) {
            return false;
        }
        let left = self.text[..range.start]
            .rsplit('\n')
            .next()
            .unwrap_or("")
            .len();
        let right = self.text[range.end..]
            .split('\n')
            .next()
            .unwrap_or("")
            .len();
        match new.split_once('\n') {
            None => left + new.len() + right <= MAX_LINE,
            Some((first, _)) => {
                left + first.len() <= MAX_LINE
                    && right + new.rsplit('\n').next().unwrap_or("").len() <= MAX_LINE
            }
        }
    }

    pub(super) fn replace(&mut self, range: Range<usize>, new: &str, mark: bool, typing: bool) {
        self.rejected = !self.accepts(&range, new);
        if self.rejected {
            self.cancel();
            return;
        }
        if mark && !self.composing() {
            self.original = Some((self.text.clone(), self.selection));
        }
        let start = range.start;
        let end = start + new.len();
        let before = self.selection;
        let removed = self.text[range.clone()].to_owned();
        self.text.replace_range(range, new);
        self.selection = Selection {
            anchor: end,
            cursor: end,
        };
        if mark {
            self.marked = Some(start..end);
        } else if self.composing() {
            self.commit_mark();
        } else if removed != new {
            self.record(
                Change {
                    start,
                    removed,
                    inserted: new.to_owned(),
                    before,
                },
                typing,
            );
        }
    }

    pub(super) fn commit_mark(&mut self) {
        let Some((original, before)) = self.original.take() else {
            return;
        };
        self.marked = None;
        if original == self.text {
            return;
        }
        // Platform replacement ranges can grow outside the initial selection.
        let start = original
            .chars()
            .zip(self.text.chars())
            .take_while(|(a, b)| a == b)
            .map(|(c, _)| c.len_utf8())
            .sum::<usize>();
        let tail = original[start..]
            .chars()
            .rev()
            .zip(self.text[start..].chars().rev())
            .take_while(|(a, b)| a == b)
            .map(|(c, _)| c.len_utf8())
            .sum::<usize>();
        self.record(
            Change {
                start,
                removed: original[start..original.len() - tail].into(),
                inserted: self.text[start..self.text.len() - tail].into(),
                before,
            },
            false,
        );
    }

    fn record(&mut self, change: Change, typing: bool) {
        self.generation += 1;
        for old in self.redo.drain(..) {
            self.history_bytes -= old.bytes();
        }
        self.history_bytes += change.bytes();
        let group = typing && change.removed.is_empty() && !change.inserted.contains('\n');
        if group
            && self.typing
            && let Some(last) = self.undo.back_mut()
            && last.start + last.inserted.len() == change.start
        {
            last.inserted.push_str(&change.inserted);
        } else {
            self.undo.push_back(change);
        }
        self.typing = group;
        while self.history_bytes > MAX_HISTORY || self.undo.len() > 2048 {
            if let Some(old) = self.undo.pop_front() {
                self.history_bytes -= old.bytes();
            }
        }
    }

    pub(super) fn history(&mut self, redo: bool) {
        if redo {
            let Some(c) = self.redo.pop() else { return };
            self.text
                .replace_range(c.start..c.start + c.removed.len(), &c.inserted);
            self.select(c.start + c.inserted.len(), false);
            self.undo.push_back(c);
        } else {
            let Some(c) = self.undo.pop_back() else {
                return;
            };
            self.text
                .replace_range(c.start..c.start + c.inserted.len(), &c.removed);
            self.selection = c.before;
            self.redo.push(c);
        }
        self.generation += 1;
        self.typing = false;
        self.rejected = false;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn preedit_is_provisional_and_one_undo_restores_reversed_selection() {
        let mut b = Buffer::new("x🧑‍💻e\u{301}".into(), false);
        b.select(b.text.len(), false);
        assert_eq!(b.horizontal(false, false), 12);
        b.select(1, true);
        let before = b.selection;
        assert_eq!(
            b.bytes(1..8),
            Selection {
                anchor: 1,
                cursor: b.text.len()
            }
        );
        b.replace(before.range(), "に", true, false);
        b.cancel();
        assert_eq!(b.selection, before);
        assert_eq!(b.generation, 0);
        b.replace(before.range(), "に", true, false);
        b.replace(1..4, "日本", false, false);
        assert_eq!(b.text, "x日本");
        b.history(false);
        assert_eq!(b.selection, before);
        assert_eq!(b.text, "x🧑‍💻e\u{301}");
        b.history(true);
        assert_eq!(b.text, "x日本");
    }
    #[test]
    fn oversized_paste_and_join_are_atomic() {
        let mut b = Buffer::new(format!("{}\nx", "a".repeat(MAX_LINE)), false);
        b.replace(MAX_LINE..MAX_LINE + 1, "", false, false);
        assert!(b.rejected && b.text.ends_with("\nx"));
        b.replace(0..1, &"a".repeat(MAX_BODY + 1), false, false);
        assert_eq!(b.generation, 0);
        b.replace(0..MAX_LINE, "\t文\n", false, false);
        assert_eq!(b.text, "\t文\n\nx");
        b.history(false);
        assert_eq!(b.text.len(), MAX_LINE + 2);
    }
}
