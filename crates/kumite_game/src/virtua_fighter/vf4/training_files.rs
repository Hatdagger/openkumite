//! Portable Action Files: original input recordings and a 15-character comment.
//! The PS2 file browser exposes ten file-status entries (frtrMallocFileStatus).
use super::{training::Input, training_record::Clip};
use serde::{Deserialize, Serialize};

pub const CAPACITY: usize = 10;
pub const COMMENT_LIMIT: usize = 15;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ActionFile {
    pub comment: String,
    pub clip: Clip,
}

impl ActionFile {
    pub fn sanitize(&mut self) {
        self.comment = self.comment.chars().filter(|c| !c.is_control() && !matches!(c, '<' | '>')).take(COMMENT_LIMIT).collect();
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Page {
    #[default]
    Save,
    Load,
    Comment,
    Overwrite,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Event {
    Cancel,
    Saved,
    Loaded(Clip, String),
}

#[derive(Clone, Debug, Default)]
pub struct Files {
    pub saved: Vec<ActionFile>,
    pub page: Page,
    pub selected: usize,
    pub comment: String,
    pub key: [usize; 2],
    pub keyboard: Vec<Vec<char>>,
    pub default_name: String,
    source: Option<Clip>,
    character: usize,
    destination: usize,
}

impl Files {
    pub fn load(&mut self, files: Vec<ActionFile>) {
        self.saved = files
            .into_iter()
            .filter(|f| f.clip.valid())
            .take(CAPACITY)
            .map(|mut f| {
                f.sanitize();
                f
            })
            .collect();
    }

    pub fn set_keyboard(&mut self, data: &serde_json::Value) {
        self.keyboard = data["keyboard"].as_array().into_iter().flatten().filter_map(|r| r.as_str()).map(|r| r.chars().collect()).collect();
        if self.keyboard.len() != 6 || self.keyboard.iter().any(|r| r.len() != 19) {
            self.keyboard.clear();
        }
    }

    pub fn available(&self) -> bool {
        !self.keyboard.is_empty()
    }

    pub fn begin_save(&mut self, clip: Clip) {
        self.source = Some(clip);
        self.page = Page::Save;
        self.selected = usize::from(self.saved.len() >= CAPACITY);
    }

    pub fn begin_load(&mut self, character: usize) {
        self.character = character;
        self.page = Page::Load;
        self.selected = self.saved.iter().position(|f| f.clip.character == character).unwrap_or(0);
    }

    pub fn enabled(&self, row: usize) -> bool {
        match self.page {
            Page::Save => {
                if row == 0 {
                    self.saved.len() < CAPACITY
                } else {
                    row <= self.saved.len()
                }
            }
            Page::Load => self.saved.get(row).is_some_and(|f| f.clip.character == self.character),
            Page::Overwrite => row < 2,
            Page::Comment => false,
        }
    }

    fn edit(&mut self) {
        self.page = Page::Comment;
        self.key = [0, 0];
        self.comment = self.saved.get(self.destination).map(|f| f.comment.clone()).unwrap_or_default();
    }

    pub fn input(&mut self, input: Input) -> Option<Event> {
        if self.page == Page::Comment {
            return self.type_comment(input);
        }
        match input {
            Input::Back | Input::Start => {
                if self.page == Page::Overwrite {
                    self.page = Page::Save;
                    self.selected = self.destination + 1;
                } else {
                    return Some(Event::Cancel);
                }
            }
            Input::Vertical(delta) => {
                let count = match self.page {
                    Page::Save => self.saved.len() + 1,
                    Page::Load => self.saved.len(),
                    _ => 2,
                };
                let mut next = self.selected as i32 + delta.signum();
                while (0..count as i32).contains(&next) {
                    if self.enabled(next as usize) {
                        self.selected = next as usize;
                        break;
                    }
                    next += delta.signum();
                }
            }
            Input::Confirm if self.enabled(self.selected) => match self.page {
                Page::Save => {
                    if self.selected == 0 {
                        self.destination = self.saved.len();
                        self.edit();
                    } else {
                        self.destination = self.selected - 1;
                        self.page = Page::Overwrite;
                        self.selected = 1;
                    }
                }
                Page::Load => {
                    let file = self.saved.get(self.selected)?;
                    return Some(Event::Loaded(file.clip.clone(), file.comment.clone()));
                }
                Page::Overwrite => {
                    if self.selected == 0 {
                        self.edit();
                    } else {
                        self.page = Page::Save;
                        self.selected = self.destination + 1;
                    }
                }
                Page::Comment => {}
            },
            _ => {}
        }
        None
    }

    fn type_comment(&mut self, input: Input) -> Option<Event> {
        if self.keyboard.is_empty() {
            return Some(Event::Cancel);
        }
        match input {
            Input::Back => {
                self.page = Page::Save;
                self.selected = if self.destination == self.saved.len() { 0 } else { self.destination + 1 };
            }
            Input::Start => self.key = [18, 5],
            Input::Horizontal(delta) | Input::Vertical(delta) => {
                let axis = usize::from(matches!(input, Input::Vertical(_)));
                let limit = if axis == 0 { 19 } else { 6 };
                let mut next = self.key;
                for _ in 0..limit {
                    next[axis] = (next[axis] as i32 + delta.signum()).rem_euclid(limit) as usize;
                    if self.keyboard[next[1]][next[0]] != '　' {
                        self.key = next;
                        break;
                    }
                }
            }
            Input::Confirm => {
                let c = self.keyboard[self.key[1]][self.key[0]];
                match c {
                    '￥' => {
                        self.comment.pop();
                    }
                    '£' => self.comment.clear(),
                    '〒' => {
                        let clip = self.source.as_ref().filter(|c| c.valid())?.clone();
                        if self.comment.is_empty() {
                            self.comment.clone_from(&self.default_name);
                        }
                        let mut file = ActionFile { clip, comment: self.comment.clone() };
                        file.sanitize();
                        if self.destination < self.saved.len() {
                            self.saved[self.destination] = file;
                        } else if self.saved.len() < CAPACITY {
                            self.saved.push(file);
                        } else {
                            return None;
                        }
                        return Some(Event::Saved);
                    }
                    '　' => {}
                    c if self.comment.chars().count() < COMMENT_LIMIT => self.comment.push(if c == '→' { ' ' } else { c }),
                    _ => {}
                }
            }
        }
        None
    }
}
