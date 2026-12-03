//! Ports owned by the application layer.
//!
//! Adapters (COM, mock, Office.js proxy) depend on this crate and implement
//! these traits; the core never depends on a concrete adapter. See
//! `docs/ADR/0020-core-layer-ports.md`.

use std::future::Future;
use std::pin::Pin;

use wshort_domain::{CapabilitySet, DocumentContext, DocumentOp, OpOutcome, Result};

/// Boxed future returned by an async port. Same shape as the runtime's
/// `HostFuture`, without pulling Tokio types into the trait signature.
pub type PortFuture<'a, T> = Pin<Box<dyn Future<Output = Result<T>> + Send + 'a>>;

/// The active document host. One implementation per supported host (COM,
/// Office.js proxy, in-memory mock).
pub trait WordPort: Send + Sync {
    /// Features this host actually supports. Checked before any operation.
    fn capabilities(&self) -> CapabilitySet;

    /// Snapshot of the current document and selection.
    fn context(&self) -> PortFuture<'_, DocumentContext>;

    /// Apply one closed document operation.
    fn apply(&self, op: DocumentOp) -> PortFuture<'_, OpOutcome>;
}

/// Injected time source, so idempotency TTLs are testable without sleeping.
pub trait Clock: Send + Sync {
    /// Milliseconds since an arbitrary fixed origin. Only differences matter.
    fn now_ms(&self) -> u64;
}
