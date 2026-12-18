//! A scripted terminal for tests of the commands that talk to a person.

use std::collections::VecDeque;
use std::io;

use crate::trust_command::Terminal;

/// A terminal that answers from a script and keeps everything shown.
pub struct Script {
    pub interactive: bool,
    pub answers: VecDeque<Option<&'static str>>,
    pub shown: String,
    pub broken: bool,
    /// Whether a question asked after the answers run out fails, as a terminal that
    /// went away does, rather than ending the test.
    pub ask_breaks: bool,
}

impl Script {
    pub fn new(answers: &[Option<&'static str>]) -> Self {
        Self {
            interactive: true,
            answers: answers.iter().copied().collect(),
            shown: String::new(),
            broken: false,
            ask_breaks: false,
        }
    }

    pub fn not_interactive() -> Self {
        Self {
            interactive: false,
            ..Self::new(&[])
        }
    }
}

impl Terminal for Script {
    fn is_interactive(&self) -> bool {
        self.interactive
    }

    fn say(&mut self, text: &str) -> io::Result<()> {
        if self.broken {
            return Err(io::Error::other("the terminal went away"));
        }
        self.shown.push_str(text);
        self.shown.push('\n');
        Ok(())
    }

    fn ask(&mut self, question: &str) -> io::Result<Option<String>> {
        self.shown.push_str(question);
        if self.ask_breaks && self.answers.is_empty() {
            return Err(io::Error::other("the terminal went away"));
        }
        let answer = self
            .answers
            .pop_front()
            .expect("the script ran out of answers");
        if let Some(answer) = answer {
            self.shown.push_str(answer);
        }
        self.shown.push('\n');
        Ok(answer.map(str::to_string))
    }
}
