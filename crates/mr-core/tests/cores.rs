//! The machine's cores as tokens (`mr_core::cores`): several calls of `each_at_once` at once,
//! from threads of their own, never do more pieces of work at the same moment than the pool has
//! tokens, and give the results in their items' order; a call made inside a piece of work gives
//! its token back while it waits, so it ends even where the pool holds one token or every token
//! is held; calls nested three deep, from many threads, start no more threads than the pool has
//! cores. Each test
//! takes its tokens from a directory of its own, so other processes do not disturb it.
use mr_core::check::each_at_once_in;
use mr_core::cores::Pool;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

/// A pool of `size` tokens in a new directory of this test's own.
fn own_pool(name: &str, size: usize) -> Arc<Pool> {
    let dir = std::env::temp_dir().join(format!("mr-cores-test-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    Arc::new(Pool::at(&dir, size))
}

#[test]
fn calls_at_once_from_many_threads_run_no_more_items_at_once_than_tokens() {
    const TOKENS: usize = 3;
    const CALLS: usize = 6;
    let pool = own_pool("bound", TOKENS);
    let running = AtomicUsize::new(0);
    let most = AtomicUsize::new(0);
    let items: Vec<usize> = (0..16).collect();
    let results: Vec<Vec<usize>> = std::thread::scope(|s| {
        let calls: Vec<_> = (0..CALLS)
            .map(|c| {
                let (pool, running, most, items) = (&pool, &running, &most, &items);
                s.spawn(move || {
                    each_at_once_in(pool, items, |&i| {
                        let now = running.fetch_add(1, Ordering::SeqCst) + 1;
                        most.fetch_max(now, Ordering::SeqCst);
                        std::thread::sleep(Duration::from_millis(3));
                        running.fetch_sub(1, Ordering::SeqCst);
                        i * CALLS + c
                    })
                })
            })
            .collect();
        calls.into_iter().map(|t| t.join().unwrap()).collect()
    });
    for (c, r) in results.iter().enumerate() {
        let wanted: Vec<usize> = items.iter().map(|i| i * CALLS + c).collect();
        assert_eq!(*r, wanted, "call {c}'s results in order");
    }
    let most = most.into_inner();
    assert!(most <= TOKENS, "{most} items ran at once with {TOKENS} tokens");
    assert!(most >= 2, "the calls ran one item at a time ({most}): the tokens were not shared out");
}

#[test]
fn a_call_inside_a_piece_of_work_gives_its_token_back_while_it_waits() {
    let pool = own_pool("nested", 1);
    let outer: Vec<usize> = (0..3).collect();
    let sums = each_at_once_in(&pool, &outer, |&o| {
        let inner: Vec<usize> = (0..4).map(|i| o * 10 + i).collect();
        each_at_once_in(&pool, &inner, |&i| i).iter().sum::<usize>()
    });
    assert_eq!(sums, vec![6, 46, 86]);
}

#[test]
fn a_test_body_holding_a_token_runs_a_call_inside_it() {
    let pool = own_pool("body", 1);
    let items: Vec<usize> = (0..5).collect();
    let got = pool.run(|| each_at_once_in(&pool, &items, |&i| i * i));
    assert_eq!(got, vec![0, 1, 4, 9, 16]);
}

/// The threads of this process whose name begins with `name` (Linux: `/proc/self/task/*/comm`,
/// which keeps 15 characters).
#[cfg(target_os = "linux")]
fn threads_named(name: &str) -> usize {
    let tasks = std::fs::read_dir("/proc/self/task").expect("the process's threads");
    let comm = |t: std::fs::DirEntry| std::fs::read_to_string(t.path().join("comm")).ok();
    tasks.flatten().filter_map(comm).filter(|c| c.starts_with(name)).count()
}

#[cfg(target_os = "linux")]
#[test]
fn calls_nested_three_deep_from_many_threads_start_no_more_threads_than_cores() {
    const TOKENS: usize = 4;
    // The pool's threads are called as its directory is.
    let pool = own_pool("peak", TOKENS);
    let most = AtomicUsize::new(0);
    let items: Vec<usize> = (0..8).collect();
    let sum = |v: Vec<usize>| v.into_iter().sum::<usize>();
    let call = || {
        each_at_once_in(&pool, &items, |&a| {
            sum(each_at_once_in(&pool, &items, |&b| {
                sum(each_at_once_in(&pool, &items, |&c| {
                    most.fetch_max(threads_named("mr-cores-test-p"), Ordering::SeqCst);
                    std::thread::sleep(Duration::from_micros(100));
                    a * 64 + b * 8 + c
                }))
            }))
        })
    };
    let wanted: Vec<usize> = items.iter().map(|a| 64 * 64 * a + 8 * 8 * 28 + 8 * 28).collect();
    std::thread::scope(|s| {
        let calls: Vec<_> = (0..3).map(|_| s.spawn(call)).collect();
        for c in calls {
            assert_eq!(c.join().unwrap(), wanted, "the results in order");
        }
    });
    let most = most.into_inner();
    // The callers step tasks too, so a loaded machine may finish before any thread starts.
    assert!(most <= TOKENS, "{most} threads alive at once on {TOKENS} cores");
}

#[test]
fn a_call_nested_while_every_token_is_held_finishes() {
    const TOKENS: usize = 2;
    let pool = own_pool("held", TOKENS);
    let all_held = Arc::new(std::sync::Barrier::new(TOKENS));
    let (tx, rx) = std::sync::mpsc::channel();
    for t in 0..TOKENS {
        let (pool, all_held, tx) = (pool.clone(), all_held.clone(), tx.clone());
        std::thread::spawn(move || {
            let got = pool.run(|| {
                all_held.wait();
                let items: Vec<usize> = (0..8).collect();
                each_at_once_in(&pool, &items, |&i| {
                    each_at_once_in(&pool, &items, |&j| i * 8 + j).iter().sum::<usize>()
                })
            });
            tx.send((t, got)).unwrap();
        });
    }
    for _ in 0..TOKENS {
        let (t, got) = rx.recv_timeout(Duration::from_secs(60)).expect("the nested calls end");
        let wanted: Vec<usize> = (0..8).map(|i| 64 * i + 28).collect();
        assert_eq!(got, wanted, "call {t}'s results");
    }
}

/// A crash in an item is raised in the thread that called, once the others have ended; the pool
/// works on.
#[test]
fn a_crash_in_an_item_is_raised_in_the_caller_after_the_others_end() {
    let pool = own_pool("crash", 2);
    let items: Vec<usize> = (0..6).collect();
    let ended = AtomicUsize::new(0);
    let crashed = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        each_at_once_in(&pool, &items, |&i| {
            assert!(i != 1, "item one");
            ended.fetch_add(1, Ordering::SeqCst);
        })
    }));
    assert_eq!(crashed.unwrap_err().downcast_ref::<&str>(), Some(&"item one"));
    assert_eq!(ended.into_inner(), items.len() - 1);
    assert_eq!(each_at_once_in(&pool, &items, |&i| i), items);
}

/// A process gets its turn however many threads of another wait: two pools in one directory, as
/// two processes have; 160 threads of the first always wanting a token for a piece of a few ms,
/// a chain of pieces on the second. Counted in turns, not time: the first's pieces ended while a
/// piece of the chain waits. One queue over both would make that about 160 each; at most half of
/// that is allowed, since a waiting process finds a token by a look each millisecond, which a loaded
/// machine makes late (up to 19 turns each seen, whatever the crowd).
#[test]
fn a_chain_of_pieces_waits_a_few_turns_however_many_threads_of_another_pool_wait() {
    const TOKENS: usize = 2;
    const CROWD: usize = 160;
    const CHAIN: usize = 50;
    const MOST: usize = CROWD / 2 * CHAIN;
    let dir = std::env::temp_dir().join(format!("mr-cores-test-turns-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let (crowd, chain) = (Arc::new(Pool::at(&dir, TOKENS)), Arc::new(Pool::at(&dir, TOKENS)));
    let piece = || std::thread::sleep(Duration::from_millis(3));
    let ended = AtomicUsize::new(0);
    let done = std::sync::atomic::AtomicBool::new(false);
    let (waited, longest) = std::thread::scope(|s| {
        for _ in 0..CROWD {
            s.spawn(|| {
                while !done.load(Ordering::SeqCst) {
                    crowd.run(|| {
                        piece();
                        ended.fetch_add(1, Ordering::SeqCst);
                    });
                }
            });
        }
        while ended.load(Ordering::SeqCst) < CROWD {
            piece();
        }
        let (mut waited, mut longest) = (0, 0);
        // A crowd that never lets the chain in is stopped, the count saying so.
        for _ in 0..CHAIN {
            let asked = ended.load(Ordering::SeqCst);
            let (tx, rx) = std::sync::mpsc::channel();
            let (chain, ended) = (&chain, &ended);
            s.spawn(move || {
                chain.run(|| {
                    let _ = tx.send(ended.load(Ordering::SeqCst));
                    piece();
                })
            });
            let got = loop {
                if let Ok(got) = rx.recv_timeout(Duration::from_millis(10)) {
                    break got;
                }
                if ended.load(Ordering::SeqCst) - asked > 2000 {
                    done.store(true, Ordering::SeqCst);
                }
            };
            waited += got - asked;
            longest = longest.max(got - asked);
            if done.load(Ordering::SeqCst) || waited > MOST {
                break;
            }
        }
        done.store(true, Ordering::SeqCst);
        (waited, longest)
    });
    // One long wait and many short ones are told apart by the longest.
    println!("the chain's {CHAIN} pieces waited {waited} turns of the crowd, one {longest}");
    assert!(
        waited <= MOST,
        "the chain's {CHAIN} pieces waited {waited} turns of the crowd, one of them {longest}"
    );
}
