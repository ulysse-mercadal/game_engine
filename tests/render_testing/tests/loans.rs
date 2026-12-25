//! Graphics cards go from a test to the next one, never to two at the same time.

use std::sync::Barrier;
use std::thread;

/// Where the graphics cards of the current thread are.
fn address() -> usize {
    render_testing::all().as_ptr() as usize
}

#[test]
fn threads_share_graphics_cards_only_one_after_the_other() {
    let barrier = Barrier::new(2);
    let hold = || {
        let address = address();
        barrier.wait();
        address
    };
    let together = thread::scope(|scope| {
        let threads = [scope.spawn(hold), scope.spawn(hold)];
        threads.map(|thread| thread.join().expect("the graphics cards open"))
    });
    assert_ne!(together[0], together[1]);

    for _ in 0..3 {
        let next = thread::spawn(address).join();
        assert!(together.contains(&next.expect("the graphics cards open")));
    }
}
