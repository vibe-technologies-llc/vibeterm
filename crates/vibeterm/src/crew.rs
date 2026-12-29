use std::{
    sync::mpsc::{SendError, Sender, channel},
    thread,
};

use parking_lot::Mutex;

pub type Job = Box<dyn FnOnce() + Send>;

static WAITING: Mutex<Vec<Sender<Job>>> = Mutex::new(Vec::new());

pub fn gather(count: usize) {
    let gathered = (0..count).map(|_| {
        let (give, given) = channel::<Job>();

        thread::spawn(move || {
            if let Ok(job) = given.recv() {
                job();
            }
        });

        give
    });

    WAITING.lock().extend(gathered);
}

pub fn set_to(job: impl FnOnce() + Send + 'static) {
    set_to_boxed(Box::new(job));
}

pub fn set_to_boxed(job: Job) {
    let waiting = WAITING.lock().pop();

    let left = match waiting {
        Some(waiting) => waiting.send(job).err().map(|SendError(job)| job),
        None => Some(job),
    };

    if let Some(job) = left {
        thread::spawn(job);
    }
}

#[cfg(test)]
mod tests {
    use std::{sync::mpsc::channel, thread};

    use super::{gather, set_to};

    #[test]
    fn every_job_is_done_whether_a_thread_waits_for_it_or_not() {
        let (done, doing) = channel();

        gather(2);

        for job in 0..5 {
            let done = done.clone();

            set_to(move || done.send((job, thread::current().id())).unwrap());
        }

        drop(done);

        let mut done: Vec<_> = doing.iter().collect();

        done.sort_by_key(|(job, _)| *job);

        assert_eq!(
            done.iter().map(|(job, _)| *job).collect::<Vec<_>>(),
            [0, 1, 2, 3, 4]
        );
        assert!(done.iter().all(|(_, on)| *on != thread::current().id()));
    }
}
