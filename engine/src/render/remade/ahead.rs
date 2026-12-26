//! The new art takes much computing **[eng]**: it is shared out to threads while a mission loads, and what is not on the
//! first picture is done while it is already played.

use std::cell::Cell;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

thread_local! {
    /// True on a background worker thread, so nested calls stay serial instead of spawning waves of threads.
    static IN_WORKER: Cell<bool> = const { Cell::new(false) };
}

/// Half of the computer.
pub(super) fn threads() -> usize {
    (std::thread::available_parallelism().map_or(1, usize::from) / 2).clamp(2, 8)
}

/// `work` on 0 to `n`, on a few threads. In no order.
pub(super) fn spread_out<T: Send>(n: usize, work: impl Fn(usize) -> Option<T> + Sync) -> Vec<T> {
    if n <= 1 || IN_WORKER.get() {
        return (0..n).filter_map(work).collect();
    }
    let next = AtomicUsize::new(0);
    let some = || std::iter::from_fn(|| Some(next.fetch_add(1, Ordering::Relaxed)).filter(|i| *i < n)).filter_map(&work).collect::<Vec<_>>();
    std::thread::scope(|s| {
        let all: Vec<_> = (1..threads().min(n)).map(|_| s.spawn(some)).collect();
        let mut done = some();
        all.into_iter().for_each(|t| done.extend(t.join().expect("new art")));
        done
    })
}

/// `work` on every item, on a few threads.
pub(super) fn for_all<T: Send>(items: Vec<T>, work: impl Fn(T) + Sync) {
    if items.len() <= 1 || IN_WORKER.get() {
        items.into_iter().for_each(work);
        return;
    }
    let items: Vec<_> = items.into_iter().map(|t| Mutex::new(Some(t))).collect();
    spread_out(items.len(), |i| lock(&items[i]).take().map(&work));
}

/// Run `f` with the wider arithmetic of newer processors, if this is one. It must be inlined, all through. The results
/// are the same to the last bit.
#[inline]
pub(super) fn wide<R>(f: impl FnOnce() -> R) -> R {
    #[cfg(target_arch = "x86_64")]
    {
        #[target_feature(enable = "avx2")]
        fn avx2<R>(f: impl FnOnce() -> R) -> R {
            f()
        }
        if std::arch::is_x86_feature_detected!("avx2") {
            // SAFETY: just checked.
            return unsafe { avx2(f) };
        }
    }
    f()
}

pub(super) fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

pub(super) struct WorkerGuard;

impl WorkerGuard {
    pub(super) fn enter() -> Self {
        IN_WORKER.set(true);
        Self
    }
}

impl Drop for WorkerGuard {
    fn drop(&mut self) {
        IN_WORKER.set(false);
    }
}

enum Piece<T> {
    Waiting,
    Done(T),
    Taken,
}

/// Pieces of work that other threads do one after another. Whoever needs one earlier does it himself, or waits if it
/// has been begun. Dropped, the rest is left undone.
pub(super) struct Ahead<T> {
    all: Arc<All<T>>,
}

struct All<T> {
    pieces: Vec<Mutex<Piece<T>>>,
    work: Box<dyn Fn(usize) -> T + Send + Sync>,
    next: AtomicUsize,
    stop: AtomicBool,
}

impl<T: Send + 'static> Ahead<T> {
    pub(super) fn new(n: usize, work: impl Fn(usize) -> T + Send + Sync + 'static) -> Self {
        let pieces = (0..n).map(|_| Mutex::new(Piece::Waiting)).collect();
        let all = Arc::new(All { pieces, work: Box::new(work), next: AtomicUsize::new(0), stop: AtomicBool::new(false) });
        for _ in 0..(threads() / 2).clamp(1, 3).min(n) {
            let all = Arc::clone(&all);
            std::thread::spawn(move || {
                let _guard = WorkerGuard::enter();
                while !all.stop.load(Ordering::Relaxed) {
                    let i = all.next.fetch_add(1, Ordering::Relaxed);
                    let Some(piece) = all.pieces.get(i) else { break };
                    let mut piece = lock(piece);
                    if matches!(*piece, Piece::Waiting) {
                        *piece = Piece::Done((all.work)(i));
                    }
                }
            });
        }
        Self { all }
    }

    /// Piece `i`; `None` if it was taken before.
    pub(super) fn take(&self, i: usize) -> Option<T> {
        let mut piece = lock(self.all.pieces.get(i)?);
        match std::mem::replace(&mut *piece, Piece::Taken) {
            Piece::Waiting => Some((self.all.work)(i)),
            Piece::Done(t) => Some(t),
            Piece::Taken => None,
        }
    }

    /// Piece `i` if a worker has already finished it; never blocks.
    pub(super) fn try_take_ready(&self, i: usize) -> Option<T> {
        let mut piece = self.all.pieces.get(i)?.try_lock().ok()?;
        if matches!(*piece, Piece::Done(_)) {
            match std::mem::replace(&mut *piece, Piece::Taken) {
                Piece::Done(t) => Some(t),
                _ => None,
            }
        } else {
            None
        }
    }
}

impl<T> Drop for Ahead<T> {
    fn drop(&mut self) {
        self.all.stop.store(true, Ordering::Relaxed);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_piece_is_done_once_whoever_does_it() {
        let begun = Arc::new(AtomicUsize::new(0));
        let count = Arc::clone(&begun);
        let ahead = Ahead::new(50, move |i| {
            count.fetch_add(1, Ordering::Relaxed);
            i * i
        });
        for i in (0..50).rev() {
            assert_eq!(ahead.take(i), Some(i * i));
            assert_eq!(ahead.take(i), None);
        }
        assert_eq!((ahead.take(50), begun.load(Ordering::Relaxed)), (None, 50));

        let mut all = spread_out(100, |i| (i % 2 == 0).then_some(i));
        all.sort_unstable();
        assert!(all.into_iter().eq((0..100).step_by(2)));
        let mut squares = vec![0; 30];
        for_all(squares.iter_mut().enumerate().collect(), |(i, v)| *v = i * i);
        assert!(squares.iter().enumerate().all(|(i, v)| *v == i * i));
    }
}
