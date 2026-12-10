//! Flushing the offline queue: replay the stored bytes, in counter order.

use cratestack_core::{QueueStatus, QueuedRequest};
use reqwest::StatusCode;
use reqwest::header::{HeaderMap, HeaderName, HeaderValue};

use super::OfflineQueue;
use crate::error::ClientError;

/// An item the server refused for good. The server's answer to a replay, a
/// counter below the window, or a message that does not verify is the same
/// coarse `401` (ADR 0006 §10), so the status is all there is to surface.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Rejection {
    /// The counter the item was sealed under.
    pub counter: u32,
    /// The HTTP status of the refusal.
    pub status: u16,
}

/// Why a flush stopped before the end of the queue.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FlushStop {
    /// The item that could not be delivered; it stays pending, unchanged.
    pub counter: u32,
    /// What went wrong (a transport error, or the transient status).
    pub reason: String,
}

/// What a [`flush`](OfflineQueue::flush) did.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FlushReport {
    /// Counters the server accepted, in the order they were sent.
    pub delivered: Vec<u32>,
    /// Items refused for good: marked rejected, never retried.
    pub rejected: Vec<Rejection>,
    /// Set when a transient failure ended the flush early.
    pub stopped: Option<FlushStop>,
}

impl OfflineQueue {
    /// Send every pending item with `http`, in ascending counter order,
    /// each as the exact bytes that were sealed.
    ///
    /// - `2xx`: delivered.
    /// - `401` and any other `4xx` except `408` and `429`: rejected for good
    ///   and reported in [`FlushReport::rejected`]; the flush goes on with the
    ///   next item. It is never retried, because the same bytes would be
    ///   refused again.
    /// - A transport error, `408`, `429` or `5xx`: the flush stops and the
    ///   item stays pending, for a later flush to resend unchanged.
    ///
    /// The answer's signature is not verified here yet (follow-up).
    pub async fn flush(&self, http: &reqwest::Client) -> Result<FlushReport, ClientError> {
        let kid = self.envelope.kid();
        let mut report = FlushReport::default();
        for item in self.store.items(kid, QueueStatus::Pending)? {
            let status = match send(http, &item.request).await {
                Ok(status) => status,
                Err(reason) => {
                    report.stopped = Some(FlushStop {
                        counter: item.counter,
                        reason,
                    });
                    return Ok(report);
                }
            };
            let code = status.as_u16();
            if status.is_success() {
                self.store
                    .resolve(kid, item.counter, QueueStatus::Delivered, Some(code))?;
                report.delivered.push(item.counter);
            } else if status.is_client_error() && !matches!(code, 408 | 429) {
                self.store
                    .resolve(kid, item.counter, QueueStatus::Rejected, Some(code))?;
                report.rejected.push(Rejection {
                    counter: item.counter,
                    status: code,
                });
            } else {
                let reason = format!("the server answered {code}");
                report.stopped = Some(FlushStop {
                    counter: item.counter,
                    reason,
                });
                return Ok(report);
            }
        }
        Ok(report)
    }
}

async fn send(http: &reqwest::Client, request: &QueuedRequest) -> Result<StatusCode, String> {
    let method = reqwest::Method::from_bytes(request.method.as_bytes())
        .map_err(|error| format!("stored method: {error}"))?;
    let mut headers = HeaderMap::new();
    for (name, value) in &request.headers {
        let name = HeaderName::from_bytes(name.as_bytes())
            .map_err(|error| format!("stored header name: {error}"))?;
        let value = HeaderValue::from_str(value)
            .map_err(|error| format!("stored header value: {error}"))?;
        headers.append(name, value);
    }
    http.request(method, &request.url)
        .headers(headers)
        .body(request.body.clone())
        .send()
        .await
        .map(|response| response.status())
        .map_err(|error| error.to_string())
}
