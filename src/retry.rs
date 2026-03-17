use anyhow::Result;
use std::future::Future;
use std::time::Duration;

const DEFAULT_ATTEMPTS: usize = 3;
const DEFAULT_DELAY_MS: u64 = 1200;

pub async fn retry_async<T, F, Fut>(label: &str, mut op: F) -> Result<T>
where
    F: FnMut(usize) -> Fut,
    Fut: Future<Output = Result<T>>,
{
    let mut last_error = None;

    for attempt in 1..=DEFAULT_ATTEMPTS {
        match op(attempt).await {
            Ok(value) => return Ok(value),
            Err(error) => {
                eprintln!(
                    "{} failed on attempt {}/{}: {:?}",
                    label, attempt, DEFAULT_ATTEMPTS, error
                );

                if attempt == DEFAULT_ATTEMPTS {
                    return Err(error);
                }

                last_error = Some(error);
                tokio::time::sleep(Duration::from_millis(DEFAULT_DELAY_MS)).await;
            }
        }
    }

    Err(last_error.expect("retry_async exhausted without result"))
}
