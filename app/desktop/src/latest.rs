use crate::files::{Failure, FileSearch, Found};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::thread;

struct Question {
    text: String,
    limit: usize,
}

#[derive(Default)]
struct Waiting {
    question: Option<Question>,
    ended: bool,
}

struct Shared {
    waiting: Mutex<Waiting>,
    changed: Condvar,
}

impl Shared {
    fn waiting(&self) -> MutexGuard<'_, Waiting> {
        self.waiting.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// Answers the newest question and forgets the ones before it, for searching while someone types.
/// Everything happens on a thread of its own, so asking never takes time.
pub struct Latest {
    shared: Arc<Shared>,
}

impl Latest {
    /// `answer` is called on that thread, with the text of the question.
    pub fn new(
        search: Arc<dyn FileSearch>,
        mut answer: impl FnMut(String, Result<Found, Failure>) + Send + 'static,
    ) -> std::io::Result<Self> {
        let shared = Arc::new(Shared {
            waiting: Mutex::default(),
            changed: Condvar::new(),
        });
        let there = shared.clone();
        thread::Builder::new()
            .name("file search".into())
            .spawn(move || {
                loop {
                    let mut waiting = there.waiting();
                    let question = loop {
                        if waiting.ended {
                            return;
                        }
                        if let Some(question) = waiting.question.take() {
                            break question;
                        }
                        waiting = there
                            .changed
                            .wait(waiting)
                            .unwrap_or_else(PoisonError::into_inner);
                    };
                    drop(waiting);
                    let newer = || {
                        let waiting = there.waiting();
                        waiting.ended || waiting.question.is_some()
                    };
                    let found = search.search(&question.text, question.limit, &newer);
                    // Something newer has been typed: that answer would only flicker.
                    if !newer() {
                        answer(question.text, found);
                    }
                }
            })?;
        Ok(Self { shared })
    }

    pub fn ask(&self, text: String, limit: usize) {
        self.shared.waiting().question = Some(Question { text, limit });
        self.shared.changed.notify_one();
    }
}

impl std::fmt::Debug for Latest {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        // Not what was typed.
        f.debug_struct("Latest").finish_non_exhaustive()
    }
}

impl Drop for Latest {
    fn drop(&mut self) {
        self.shared.waiting().ended = true;
        self.shared.changed.notify_one();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::files::StandIn;
    use std::sync::mpsc;
    use std::time::{Duration, Instant};

    #[test]
    fn only_the_newest_question_is_answered() {
        let slow = StandIn {
            takes: Duration::from_millis(200),
            ..StandIn::default()
        };
        let (send, answers) = mpsc::channel();
        let latest = Latest::new(Arc::new(slow), move |text, found| {
            send.send((text, found)).unwrap();
        })
        .unwrap();
        let start = Instant::now();
        for text in ["i", "in", "inv", "invoice"] {
            latest.ask(text.into(), 8);
            thread::sleep(Duration::from_millis(20));
        }
        assert!(start.elapsed() < Duration::from_millis(150), "asking waits");
        let (text, found) = answers.recv_timeout(Duration::from_secs(5)).unwrap();
        assert_eq!((text.as_str(), found), ("invoice", Ok(Found::default())));
        // The ones before were given up, not worked through.
        assert!(start.elapsed() < Duration::from_millis(500));
        drop(latest);
        assert!(answers.recv_timeout(Duration::from_secs(5)).is_err());
    }
}
