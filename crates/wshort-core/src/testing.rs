//! Deterministic test doubles for the ports.
//!
//! Enabled in normal builds so adapter crates and integration tests can reuse
//! the same, behaviour-checked mocks instead of writing their own.

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Mutex;

use wshort_domain::{
    AffectedRange, Capability, CapabilitySet, DocumentContext, DocumentInfo, DocumentOp, OpOutcome,
    SelectionInfo, SelectionKind, WShortError,
};

use crate::ports::{Clock, PortFuture, WordPort};

/// Clock that only moves when the test says so.
#[derive(Debug, Default)]
pub struct FixedClock {
    now_ms: AtomicU64,
}

impl FixedClock {
    #[must_use]
    pub fn new(now_ms: u64) -> Self {
        Self {
            now_ms: AtomicU64::new(now_ms),
        }
    }

    pub fn advance(&self, delta_ms: u64) {
        self.now_ms.fetch_add(delta_ms, Ordering::SeqCst);
    }
}

impl Clock for FixedClock {
    fn now_ms(&self) -> u64 {
        self.now_ms.load(Ordering::SeqCst)
    }
}

/// An empty but structurally valid document context.
#[must_use]
pub fn empty_context() -> DocumentContext {
    DocumentContext {
        generation: 1,
        document: DocumentInfo {
            name: "Document1".to_owned(),
            path: None,
            read_only: false,
        },
        selection: SelectionInfo {
            kind: SelectionKind::InsertionPoint,
            text_preview: String::new(),
            paragraph_index: Some(0),
        },
        cursor: None,
    }
}

/// In-memory `WordPort` that records every operation and can fail once.
#[derive(Debug)]
pub struct MockWord {
    capabilities: CapabilitySet,
    context: DocumentContext,
    calls: Mutex<Vec<DocumentOp>>,
    fail_once: Mutex<Option<WShortError>>,
}

impl Default for MockWord {
    fn default() -> Self {
        Self::new()
    }
}

impl MockWord {
    #[must_use]
    pub fn new() -> Self {
        Self {
            capabilities: CapabilitySet::all(),
            context: empty_context(),
            calls: Mutex::new(Vec::new()),
            fail_once: Mutex::new(None),
        }
    }

    #[must_use]
    pub fn without_capability(mut self, capability: Capability) -> Self {
        let remaining = Capability::ALL
            .into_iter()
            .filter(|candidate| *candidate != capability && self.capabilities.supports(*candidate));
        self.capabilities = CapabilitySet::from_capabilities(remaining);
        self
    }

    #[must_use]
    pub fn with_context(mut self, context: DocumentContext) -> Self {
        self.context = context;
        self
    }

    /// Fail the next [`WordPort::apply`] with `error`.
    pub fn fail_next_apply(&self, error: WShortError) {
        if let Ok(mut slot) = self.fail_once.lock() {
            *slot = Some(error);
        }
    }

    #[must_use]
    pub fn calls(&self) -> Vec<DocumentOp> {
        match self.calls.lock() {
            Ok(calls) => calls.clone(),
            Err(_) => Vec::new(),
        }
    }

    #[must_use]
    pub fn call_count(&self) -> usize {
        match self.calls.lock() {
            Ok(calls) => calls.len(),
            Err(_) => 0,
        }
    }
}

impl WordPort for MockWord {
    fn capabilities(&self) -> CapabilitySet {
        self.capabilities.clone()
    }

    fn context(&self) -> PortFuture<'_, DocumentContext> {
        let context = self.context.clone();
        Box::pin(async move { Ok(context) })
    }

    fn apply(&self, op: DocumentOp) -> PortFuture<'_, OpOutcome> {
        if let Ok(mut calls) = self.calls.lock() {
            calls.push(op);
        }
        let failure = match self.fail_once.lock() {
            Ok(mut slot) => slot.take(),
            Err(_) => None,
        };
        Box::pin(async move {
            match failure {
                Some(error) => Err(error),
                None => Ok(OpOutcome {
                    affected: Some(AffectedRange { start: 0, end: 0 }),
                    warnings: Vec::new(),
                }),
            }
        })
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod tests {
    use super::*;

    #[test]
    fn fixed_clock_only_moves_on_advance() {
        let clock = FixedClock::new(10);
        assert_eq!(clock.now_ms(), 10);
        clock.advance(5);
        assert_eq!(clock.now_ms(), 15);
    }

    #[test]
    fn mock_word_records_calls() {
        let word = MockWord::new();
        let future = word.apply(DocumentOp::UpdateFields {
            scope: wshort_domain::FieldScope::All,
        });
        drop(future);
        assert_eq!(word.call_count(), 1);
    }

    #[test]
    fn mock_word_can_drop_one_capability() {
        let word = MockWord::new().without_capability(Capability::DocumentApplyStyle);
        assert!(!word.capabilities().supports(Capability::DocumentApplyStyle));
        assert!(word
            .capabilities()
            .supports(Capability::DocumentReadContext));
    }
}
