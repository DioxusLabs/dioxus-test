//! A timeout which works on every target.
//!
//! `tokio::time::timeout` reads `std::time::Instant`, which panics on `wasm32-unknown-unknown`,
//! so the tester cannot use it when running in a browser.

use futures_util::{
    future::{Either, select},
    pin_mut,
};
use std::{future::Future, time::Duration};

/// Returned when a deadline passes before the awaited operation completes.
///
/// This is returned by [DocumentTester::pump][crate::DocumentTester::pump] when no new work
/// arrives within its time limit.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Elapsed;

impl std::fmt::Display for Elapsed {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "deadline has elapsed")
    }
}

impl std::error::Error for Elapsed {}

/// Awaits `future`, giving up with [Elapsed] if it has not completed after `duration`.
///
/// The future is polled before the deadline is checked, so a future which is ready immediately
/// always wins.
pub(crate) async fn timeout<F: Future>(
    duration: Duration,
    future: F,
) -> Result<F::Output, Elapsed> {
    pin_mut!(future);
    let deadline = sleep(duration);
    pin_mut!(deadline);
    match select(future, deadline).await {
        Either::Left((output, _)) => Ok(output),
        Either::Right(_) => Err(Elapsed),
    }
}

#[cfg(not(target_arch = "wasm32"))]
async fn sleep(duration: Duration) {
    tokio::time::sleep(duration).await
}

#[cfg(target_arch = "wasm32")]
async fn sleep(duration: Duration) {
    gloo_timers::future::sleep(duration).await
}

#[cfg(test)]
mod tests {
    use super::{Elapsed, timeout};
    use std::{future::pending, time::Duration};
    use test_that::prelude::*;

    #[dioxus_test::test]
    async fn returns_the_output_of_a_future_which_is_ready() -> TestResult<()> {
        verify_that!(
            timeout(Duration::from_secs(60), async { 42 }).await,
            ok(eq(42))
        )
    }

    #[dioxus_test::test]
    async fn returns_elapsed_when_the_future_does_not_complete_in_time() -> TestResult<()> {
        let result = timeout(Duration::from_millis(10), pending::<()>()).await;

        verify_that!(result, err(eq(Elapsed)))
    }

    #[dioxus_test::test]
    async fn prefers_a_ready_future_over_a_zero_length_deadline() -> TestResult<()> {
        verify_that!(timeout(Duration::ZERO, async { 42 }).await, ok(eq(42)))
    }
}
