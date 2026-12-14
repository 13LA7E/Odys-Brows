//! Saved passwords and AI keys live in the OS secure store. On Linux that is another program (the
//! Secret Service keyring) which can be slow, locked and waiting for you to type its password, or
//! not there at all. Everything that touches saved passwords or stores a key runs on this one
//! thread, in the order it was asked, so the window never freezes.

use std::path::PathBuf;
use std::sync::mpsc;
use std::time::Duration;

type Job = Box<dyn FnOnce(&mut vault::VaultStore) + Send>;

#[derive(Clone, Debug)]
pub struct Worker {
    jobs: mpsc::Sender<Job>,
}

impl Worker {
    /// Starts the thread. It owns the saved logins, read from `path`.
    pub fn start(path: PathBuf) -> Self {
        let (jobs, queue) = mpsc::channel::<Job>();
        std::thread::spawn(move || {
            let mut store = vault::VaultStore::load(&path);
            for job in queue {
                job(&mut store);
            }
        });
        Self { jobs }
    }

    pub fn run(&self, job: impl FnOnce(&mut vault::VaultStore) + Send + 'static) {
        // The thread only ends with the process.
        let _ = self.jobs.send(Box::new(job));
    }

    /// Waits until the jobs asked for so far are done, so quitting right after saving a password
    /// keeps it. Gives up after `limit` (the keyring may be waiting for its own password).
    pub fn finish(&self, limit: Duration) -> bool {
        let (done, wait) = mpsc::channel();
        self.run(move |_| {
            let _ = done.send(());
        });
        wait.recv_timeout(limit).is_ok()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn jobs_run_in_order_and_finish_waits_for_them() {
        let worker = Worker::start(std::env::temp_dir().join("ody_no_such_vault.json"));
        let (tx, rx) = mpsc::channel();
        for n in 0..3 {
            let tx = tx.clone();
            worker.run(move |_| {
                std::thread::sleep(Duration::from_millis(20));
                let _ = tx.send(n);
            });
        }
        assert!(worker.finish(Duration::from_secs(5)));
        assert_eq!(rx.try_iter().collect::<Vec<_>>(), vec![0, 1, 2]);
    }

    #[test]
    fn finish_gives_up_on_a_job_that_hangs() {
        let worker = Worker::start(std::env::temp_dir().join("ody_no_such_vault.json"));
        let (_hold, blocked) = mpsc::channel::<()>();
        worker.run(move |_| {
            let _ = blocked.recv_timeout(Duration::from_secs(2));
        });
        assert!(!worker.finish(Duration::from_millis(50)));
    }
}
