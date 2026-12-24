//! Bounded concurrency for scans, without a runtime dependency.
use std::{
    future::{Future, poll_fn},
    pin::Pin,
    task::Poll,
};

/// How many per-node reads a scan runs at once. Measured gains flatten at 8.
pub fn scan_concurrency() -> usize {
    std::thread::available_parallelism().map_or(1, |n| n.get().min(8))
}

/// Runs `count` futures, at most `limit` (at least one) at once, and returns their results in
/// index order.
///
/// `start` is only called when a slot is free, in index order, and each future is polled as soon
/// as it is created, before the next one is. Every wake polls every future in flight with the
/// caller's context.
///
/// After an error nothing new is started, everything in flight is driven to completion, and then
/// the error with the lowest index is returned. Draining matters: blocking filesystem work cannot
/// be aborted, so returning early would release the caller's locks while that work still pins
/// folders.
pub async fn try_join_bounded<T, E, F>(
    count: usize,
    limit: usize,
    mut start: impl FnMut(usize) -> F,
) -> Result<Vec<T>, E>
where
    F: Future<Output = Result<T, E>>,
{
    let limit = limit.max(1);
    let mut results: Vec<Option<T>> = std::iter::repeat_with(|| None).take(count).collect();
    let mut in_flight: Vec<(usize, Pin<Box<F>>)> = Vec::with_capacity(limit.min(count));
    let mut failure: Option<(usize, E)> = None;
    let mut next = 0;
    poll_fn(|context| {
        in_flight.retain_mut(|(index, future)| match future.as_mut().poll(context) {
            Poll::Ready(output) => {
                settle(*index, output, &mut results, &mut failure);
                false
            }
            Poll::Pending => true,
        });
        while failure.is_none() && next < count && in_flight.len() < limit {
            let mut future = Box::pin(start(next));
            match future.as_mut().poll(context) {
                Poll::Ready(output) => settle(next, output, &mut results, &mut failure),
                Poll::Pending => in_flight.push((next, future)),
            }
            next += 1;
        }
        if in_flight.is_empty() {
            Poll::Ready(())
        } else {
            Poll::Pending
        }
    })
    .await;
    match failure {
        Some((_, error)) => Err(error),
        None => Ok(results.into_iter().flatten().collect()),
    }
}

fn settle<T, E>(
    index: usize,
    output: Result<T, E>,
    results: &mut [Option<T>],
    failure: &mut Option<(usize, E)>,
) {
    match output {
        Ok(value) => results[index] = Some(value),
        Err(error) => {
            if failure.as_ref().is_none_or(|(first, _)| index < *first) {
                *failure = Some((index, error));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::block_on;
    use std::{
        cell::{Cell, RefCell},
        task::{Context, Waker},
    };

    /// Stays pending for `turns` polls, waking itself each time.
    async fn after(turns: usize) {
        let mut left = turns;
        poll_fn(|context| {
            if left == 0 {
                return Poll::Ready(());
            }
            left -= 1;
            context.waker().wake_by_ref();
            Poll::Pending
        })
        .await;
    }

    #[test]
    fn results_keep_index_order_when_completion_is_out_of_order() {
        let turns = [3, 0, 2, 1];
        let finished = RefCell::new(Vec::new());
        let results: Result<Vec<usize>, ()> =
            block_on(try_join_bounded(turns.len(), turns.len(), |index| {
                let finished = &finished;
                async move {
                    after(turns[index]).await;
                    finished.borrow_mut().push(index);
                    Ok(index * 10)
                }
            }));
        assert_eq!(results, Ok(vec![0, 10, 20, 30]));
        assert_eq!(*finished.borrow(), [1, 3, 2, 0]);
    }

    #[test]
    fn no_more_than_the_limit_is_in_flight_at_once() {
        for (limit, expected) in [(3, 3), (1, 1), (0, 1), (20, 10)] {
            let (running, peak) = (Cell::new(0), Cell::new(0));
            let results: Result<Vec<usize>, ()> = block_on(try_join_bounded(10, limit, |index| {
                let (running, peak) = (&running, &peak);
                async move {
                    running.set(running.get() + 1);
                    peak.set(peak.get().max(running.get()));
                    after(1 + index % 3).await;
                    running.set(running.get() - 1);
                    Ok(index)
                }
            }));
            assert_eq!(results, Ok((0..10).collect()), "limit {limit}");
            assert_eq!(peak.get(), expected, "limit {limit}");
        }
    }

    #[test]
    fn futures_are_started_lazily_in_index_order_and_polled_at_once() {
        let log = RefCell::new(Vec::new());
        let released = Cell::new(0);
        let mut joined = Box::pin(try_join_bounded(4, 2, |index| {
            log.borrow_mut().push(format!("start {index}"));
            let (log, released) = (&log, &released);
            let mut polled = false;
            poll_fn(move |_| {
                if !polled {
                    polled = true;
                    log.borrow_mut().push(format!("poll {index}"));
                }
                if index < released.get() {
                    Poll::Ready(Ok::<_, ()>(index))
                } else {
                    Poll::Pending
                }
            })
        }));
        let mut context = Context::from_waker(Waker::noop());
        assert!(joined.as_mut().poll(&mut context).is_pending());
        assert_eq!(*log.borrow(), ["start 0", "poll 0", "start 1", "poll 1"]);
        released.set(1);
        assert!(joined.as_mut().poll(&mut context).is_pending());
        assert_eq!(log.borrow()[4..], ["start 2", "poll 2"]);
        released.set(4);
        assert_eq!(
            joined.as_mut().poll(&mut context),
            Poll::Ready(Ok(vec![0, 1, 2, 3]))
        );
        assert_eq!(log.borrow()[6..], ["start 3", "poll 3"]);
    }

    #[test]
    fn an_error_drains_the_rest_and_the_lowest_index_wins() {
        // All three are in flight when index 1 fails; index 0 fails later and still wins.
        let turns = [2, 1, 4];
        let finished = Cell::new(0);
        let results: Result<Vec<()>, usize> = block_on(try_join_bounded(3, 3, |index| {
            let finished = &finished;
            async move {
                after(turns[index]).await;
                finished.set(finished.get() + 1);
                if index < 2 { Err(index) } else { Ok(()) }
            }
        }));
        assert_eq!(results, Err(0));
        assert_eq!(finished.get(), 3);
    }

    #[test]
    fn nothing_starts_after_an_error() {
        // The failing future is in flight next to another one, or fails as soon as it starts.
        for (failing, expected) in [(1, vec![0, 1]), (0, vec![0])] {
            let started = RefCell::new(Vec::new());
            let results: Result<Vec<()>, usize> = block_on(try_join_bounded(5, 2, |index| {
                started.borrow_mut().push(index);
                async move {
                    if index == failing {
                        return Err(index);
                    }
                    after(2).await;
                    Ok(())
                }
            }));
            assert_eq!(results, Err(failing));
            assert_eq!(*started.borrow(), expected);
        }
    }

    #[test]
    fn no_futures_gives_an_empty_result() {
        let results: Result<Vec<()>, ()> = block_on(try_join_bounded(0, 4, |_| async {
            unreachable!("nothing is started")
        }));
        assert_eq!(results, Ok(Vec::new()));
    }
}
