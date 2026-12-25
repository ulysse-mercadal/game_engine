use std::path::PathBuf;

/// A file of the project that the user drags, as the payload of egui. Panels that can use
/// it take it when it is dropped on them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DraggedFile {
    /// From the folder of the assets.
    pub path: String,
}

/// Lets the user bring files from anywhere on the disk, chosen in a window of the system or
/// dropped on the one of the editor.
#[derive(Debug, Default)]
pub struct FilePicker {
    question: Option<FileQuestion>,
    is_open: bool,
    answer: Option<(&'static str, Vec<PathBuf>)>,
    dropped: Vec<PathBuf>,
}

/// What a panel wants to know.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FileQuestion {
    /// A stable name, prefixed by the plugin, to find the answer later.
    pub id: &'static str,
    /// Of the window.
    pub title: String,
    /// Names of files end with one of these, in lower case and without the dot. Every file
    /// can be chosen if there are none.
    pub extensions: Vec<String>,
}

impl FilePicker {
    /// Opens the window, unless there is one already.
    ///
    /// # Arguments
    ///
    /// * `question` - What to ask.
    pub fn ask(&mut self, question: FileQuestion) {
        if !self.is_open() {
            self.question = Some(question);
        }
    }

    /// The files that the user chose for a question, once. There are none if the user
    /// gave up.
    ///
    /// # Arguments
    ///
    /// * `id` - The one of the question.
    pub fn take_answer(&mut self, id: &str) -> Option<Vec<PathBuf>> {
        let answer = self.answer.take_if(|(question, _)| *question == id);
        answer.map(|(_, files)| files)
    }

    /// The files that the user dropped on the window, once. For the panels that
    /// [take them](crate::Panel::takes_files).
    pub fn take_dropped(&mut self) -> Vec<PathBuf> {
        std::mem::take(&mut self.dropped)
    }

    /// Whether the window that asks for files is open, or about to be.
    pub fn is_open(&self) -> bool {
        self.is_open || self.question.is_some()
    }
}

/// For the editor.
impl FilePicker {
    /// What to ask now. [`answer`](Self::answer) must follow.
    pub fn take_question(&mut self) -> Option<FileQuestion> {
        let question = self.question.take()?;
        self.is_open = true;
        Some(question)
    }

    /// Tells what the user chose. For the editor.
    ///
    /// # Arguments
    ///
    /// * `id` - The one of the question.
    /// * `files` - The files, or none if the user gave up.
    pub fn answer(&mut self, id: &'static str, files: Vec<PathBuf>) {
        self.is_open = false;
        self.answer = Some((id, files));
    }

    /// Tells that the user dropped files on the window. For the editor.
    ///
    /// # Arguments
    ///
    /// * `files` - Where they are on the disk.
    pub fn drop_files(&mut self, files: impl IntoIterator<Item = PathBuf>) {
        self.dropped.extend(files);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_answer_goes_to_who_asked() {
        let question = |id| FileQuestion {
            id,
            title: String::new(),
            extensions: Vec::new(),
        };
        let mut picker = FilePicker::default();
        picker.ask(question("one"));
        picker.ask(question("two"));
        assert_eq!(picker.take_question(), Some(question("one")));
        picker.ask(question("two"));
        assert_eq!(picker.take_question(), None);
        picker.answer("one", vec!["a.png".into()]);
        assert!(!picker.is_open());
        assert_eq!(picker.take_answer("two"), None);
        assert_eq!(picker.take_answer("one"), Some(vec!["a.png".into()]));
        assert_eq!(picker.take_answer("one"), None);
    }
}
