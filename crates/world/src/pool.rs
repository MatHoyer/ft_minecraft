use std::{
    sync::{Arc, Mutex, mpsc},
    thread,
};

type Job<T> = Box<dyn FnOnce() -> T + Send>;

/// Threads that run jobs in the background.
pub struct Pool<T> {
    jobs: mpsc::Sender<Job<T>>,
    results: mpsc::Receiver<T>,
    running: usize,
    max_running: usize,
}

impl<T: Send + 'static> Pool<T> {
    pub fn new(threads: usize) -> Self {
        let (jobs, job_queue) = mpsc::channel::<Job<T>>();
        let (sender, results) = mpsc::channel();
        let job_queue = Arc::new(Mutex::new(job_queue));
        for _ in 0..threads {
            let job_queue = job_queue.clone();
            let sender = sender.clone();
            thread::spawn(move || {
                loop {
                    let job = match job_queue.lock() {
                        Ok(queue) => queue.recv(),
                        Err(_) => return,
                    };
                    // An error means the pool was dropped.
                    let Ok(job) = job else { return };
                    if sender.send(job()).is_err() {
                        return;
                    }
                }
            });
        }
        Self {
            jobs,
            results,
            running: 0,
            max_running: threads * 2,
        }
    }

    /// True when jobs should wait. Keeping the queue short lets the caller
    /// always choose the most urgent job at the last moment.
    pub fn is_full(&self) -> bool {
        self.running >= self.max_running
    }

    pub fn is_idle(&self) -> bool {
        self.running == 0
    }

    pub fn run(&mut self, job: impl FnOnce() -> T + Send + 'static) {
        if self.jobs.send(Box::new(job)).is_ok() {
            self.running += 1;
        }
    }

    /// The next finished result, if there is one.
    pub fn finished(&mut self) -> Option<T> {
        let result = self.results.try_recv().ok()?;
        self.running -= 1;
        Some(result)
    }
}

/// Leaves cores for the main thread, the server and the graphics driver.
pub fn background_threads() -> usize {
    thread::available_parallelism().map_or(2, |cores| (cores.get() / 2).clamp(1, 6))
}
