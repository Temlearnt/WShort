//! End-to-end use-case tests against the in-memory adapter.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::sync::Arc;
use std::time::Duration;

use serde_json::json;
use wshort_core::testing::{empty_context, FixedClock, MockWord};
use wshort_core::{CommandRoute, Core, IdempotencyConfig, Principal, WordPort};
use wshort_domain::{
    Capability, CapabilitySet, CommandCategory, CommandId, CommandSpec, DocumentOp, FieldScope,
    Permission, PermissionSet, RiskLevel, SelectionKind, Target, WShortError,
};

const KEY: &str = "01J8ZABCDEFG";

fn setup() -> (Core, Arc<MockWord>, Arc<FixedClock>) {
    let word = Arc::new(MockWord::new());
    let clock = Arc::new(FixedClock::new(1_000));
    let core = Core::new(word.clone(), clock.clone());
    (core, word, clock)
}

fn apply_style_params(style: &str) -> serde_json::Value {
    json!({ "target": { "kind": "selection" }, "style": style })
}

fn spec(id: &str) -> CommandSpec {
    CommandSpec {
        id: CommandId::parse(id).unwrap(),
        title: "Heading 1".to_owned(),
        category: CommandCategory::Format,
        description: String::new(),
        permission: Permission::DocumentWrite,
        capability: Some(Capability::DocumentApplyStyle),
        args_schema: None,
        undo_label: "WShort: Heading 1".to_owned(),
        risk: RiskLevel::Low,
        idempotent: true,
    }
}

#[tokio::test]
async fn executes_and_records_one_operation() {
    let (core, word, _) = setup();
    let result = core
        .execute_document_op(
            &Principal::desktop(),
            "document.applyStyle",
            apply_style_params("Heading 1"),
            Some(KEY),
        )
        .await
        .unwrap();

    assert!(result.ok);
    assert_eq!(result.method, "document.applyStyle");
    assert!(!result.replayed);
    assert_eq!(result.trace_id.len(), 16);
    assert_eq!(word.call_count(), 1);
    assert!(matches!(
        &word.calls()[0],
        DocumentOp::ApplyStyle { style, .. } if style == "Heading 1"
    ));
}

#[tokio::test]
async fn replay_returns_stored_result_without_running_again() {
    let (core, word, _) = setup();
    let params = apply_style_params("Heading 1");
    let first = core
        .execute_document_op(
            &Principal::desktop(),
            "document.applyStyle",
            params.clone(),
            Some(KEY),
        )
        .await
        .unwrap();
    let second = core
        .execute_document_op(
            &Principal::desktop(),
            "document.applyStyle",
            params,
            Some(KEY),
        )
        .await
        .unwrap();

    assert!(!first.replayed);
    assert!(second.replayed);
    assert_eq!(second.trace_id, first.trace_id);
    assert_eq!(word.call_count(), 1);
}

#[tokio::test]
async fn mutation_without_key_fails_closed() {
    let (core, word, _) = setup();
    let error = core
        .execute_document_op(
            &Principal::desktop(),
            "document.applyStyle",
            apply_style_params("Heading 1"),
            None,
        )
        .await
        .unwrap_err();

    assert_eq!(error.code(), "WSH-RT-0521");
    assert_eq!(word.call_count(), 0);
}

#[tokio::test]
async fn malformed_key_is_rejected_before_the_adapter_runs() {
    let (core, word, _) = setup();
    let error = core
        .execute_document_op(
            &Principal::desktop(),
            "document.applyStyle",
            apply_style_params("Heading 1"),
            Some("short"),
        )
        .await
        .unwrap_err();

    assert_eq!(error.code(), "WSH-RT-0523");
    assert_eq!(error.class(), wshort_domain::ErrorClass::Configuration);
    assert_eq!(word.call_count(), 0);
}

#[tokio::test]
async fn permission_is_checked_before_the_adapter_runs() {
    let (core, word, _) = setup();
    let reader = Principal::plugin(
        "@scope/reader",
        PermissionSet::from_grants([Permission::DocumentRead]),
    );
    let error = core
        .execute_document_op(
            &reader,
            "document.applyStyle",
            apply_style_params("Heading 1"),
            Some(KEY),
        )
        .await
        .unwrap_err();

    assert_eq!(error.code(), "WSH-SEC-0703");
    assert_eq!(word.call_count(), 0);
}

#[tokio::test]
async fn missing_capability_is_reported_as_unsupported() {
    let word = Arc::new(MockWord::new().without_capability(Capability::DocumentApplyStyle));
    let clock = Arc::new(FixedClock::new(1_000));
    let core = Core::new(word.clone(), clock);
    let error = core
        .execute_document_op(
            &Principal::desktop(),
            "document.applyStyle",
            apply_style_params("Heading 1"),
            Some(KEY),
        )
        .await
        .unwrap_err();

    assert_eq!(error.code(), "WSH-SYS-0805");
    assert_eq!(word.call_count(), 0);
}

#[tokio::test]
async fn unknown_method_is_not_dispatchable() {
    let (core, word, _) = setup();
    let error = core
        .execute_document_op(&Principal::desktop(), "document.nope", json!({}), Some(KEY))
        .await
        .unwrap_err();

    assert_eq!(error.code(), "WSH-SYS-0804");
    assert_eq!(word.call_count(), 0);
}

#[tokio::test]
async fn invalid_params_do_not_reserve_the_key() {
    let (core, word, _) = setup();
    let error = core
        .execute_document_op(
            &Principal::desktop(),
            "document.applyStyle",
            json!({ "target": { "kind": "selection" }, "style": 1 }),
            Some(KEY),
        )
        .await
        .unwrap_err();
    assert_eq!(error.code(), "WSH-SYS-0803");

    // The same key can be retried with a valid payload.
    let result = core
        .execute_document_op(
            &Principal::desktop(),
            "document.applyStyle",
            apply_style_params("Heading 1"),
            Some(KEY),
        )
        .await
        .unwrap();
    assert!(result.ok);
    assert_eq!(word.call_count(), 1);
}

#[tokio::test]
async fn same_key_with_different_params_conflicts() {
    let (core, word, _) = setup();
    core.execute_document_op(
        &Principal::desktop(),
        "document.applyStyle",
        apply_style_params("Heading 1"),
        Some(KEY),
    )
    .await
    .unwrap();

    let error = core
        .execute_document_op(
            &Principal::desktop(),
            "document.applyStyle",
            apply_style_params("Heading 2"),
            Some(KEY),
        )
        .await
        .unwrap_err();
    assert_eq!(error.code(), "WSH-RT-0522");
    assert_eq!(word.call_count(), 1);
}

#[tokio::test]
async fn adapter_failure_leaves_an_unknown_result() {
    let (core, word, _) = setup();
    word.fail_next_apply(WShortError::DocumentReadOnly {
        reason: "protected".to_owned(),
    });

    let error = core
        .execute_document_op(
            &Principal::desktop(),
            "document.applyStyle",
            apply_style_params("Heading 1"),
            Some(KEY),
        )
        .await
        .unwrap_err();
    assert_eq!(error.code(), "WSH-DOC-0202");

    let retry = core
        .execute_document_op(
            &Principal::desktop(),
            "document.applyStyle",
            apply_style_params("Heading 1"),
            Some(KEY),
        )
        .await
        .unwrap_err();
    assert_eq!(retry.code(), "WSH-RT-0525");
    assert!(retry.retryable());
    assert_eq!(word.call_count(), 1);
}

#[tokio::test]
async fn table_capacity_is_enforced_per_plugin() {
    let word = Arc::new(MockWord::new());
    let clock = Arc::new(FixedClock::new(1_000));
    let core = Core::with_config(
        word,
        clock,
        IdempotencyConfig {
            max_entries_per_principal: 1,
            ..IdempotencyConfig::default()
        },
    );
    let principal = Principal::desktop();
    core.execute_document_op(
        &principal,
        "document.applyStyle",
        apply_style_params("Heading 1"),
        Some("01J8ZAAAAAAA"),
    )
    .await
    .unwrap();

    let error = core
        .execute_document_op(
            &principal,
            "document.applyStyle",
            apply_style_params("Heading 2"),
            Some("01J8ZBBBBBBB"),
        )
        .await
        .unwrap_err();
    assert_eq!(error.code(), "WSH-RT-0524");
}

#[tokio::test]
async fn oversized_result_is_not_replayed() {
    let word = Arc::new(MockWord::new());
    let clock = Arc::new(FixedClock::new(1_000));
    let core = Core::with_config(
        word.clone(),
        clock,
        IdempotencyConfig {
            max_result_bytes: 1,
            ..IdempotencyConfig::default()
        },
    );
    let params = apply_style_params("Heading 1");
    core.execute_document_op(
        &Principal::desktop(),
        "document.applyStyle",
        params.clone(),
        Some(KEY),
    )
    .await
    .unwrap();
    let error = core
        .execute_document_op(
            &Principal::desktop(),
            "document.applyStyle",
            params,
            Some(KEY),
        )
        .await
        .unwrap_err();
    assert_eq!(error.code(), "WSH-RT-0526");
    assert_eq!(word.call_count(), 1);
}

#[tokio::test]
async fn context_read_checks_permission_and_capability() {
    let context = empty_context();
    let word = Arc::new(MockWord::new().with_context(context.clone()));
    let clock = Arc::new(FixedClock::new(1_000));
    let core = Core::new(word.clone(), clock);

    let read = core.read_context(&Principal::desktop()).await.unwrap();
    assert_eq!(read, context);

    let no_read = Principal::plugin("@scope/none", PermissionSet::none());
    let error = core.read_context(&no_read).await.unwrap_err();
    assert_eq!(error.code(), "WSH-SEC-0703");

    let word = Arc::new(MockWord::new().without_capability(Capability::DocumentReadContext));
    let core = Core::new(word, Arc::new(FixedClock::new(1_000)));
    let error = core.read_context(&Principal::desktop()).await.unwrap_err();
    assert_eq!(error.code(), "WSH-SYS-0805");
}

#[tokio::test]
async fn command_route_merges_request_params() {
    let (mut core, word, _) = setup();
    core.register_command(
        spec("format.heading1"),
        CommandRoute::new(
            "document.applyStyle",
            json!({ "target": { "kind": "selection" }, "style": "Heading 1" }),
        )
        .unwrap(),
    )
    .unwrap();

    let id = CommandId::parse("format.heading1").unwrap();
    core.execute_command(
        &Principal::desktop(),
        &id,
        json!({ "style": "Heading 2" }),
        Some(KEY),
    )
    .await
    .unwrap();

    assert!(matches!(
        &word.calls()[0],
        DocumentOp::ApplyStyle { style, .. } if style == "Heading 2"
    ));
    assert_eq!(core.commands().len(), 1);
}

#[tokio::test]
async fn command_route_must_match_the_method_descriptor() {
    let (mut core, _, _) = setup();
    let mut wrong = spec("format.heading1");
    wrong.capability = Some(Capability::DocumentCaptionInsert);
    let error = core
        .register_command(
            wrong,
            CommandRoute::new(
                "document.applyStyle",
                json!({ "target": { "kind": "selection" }, "style": "Heading 1" }),
            )
            .unwrap(),
        )
        .unwrap_err();
    assert_eq!(error.code(), "WSH-CFG-0601");
    assert!(core.commands().is_empty());
}

#[tokio::test]
async fn unregistered_command_is_not_found() {
    let (core, _, _) = setup();
    let error = core
        .execute_command(
            &Principal::desktop(),
            &CommandId::parse("format.missing").unwrap(),
            json!({}),
            Some(KEY),
        )
        .await
        .unwrap_err();
    assert_eq!(error.code(), "WSH-SYS-0804");
}

#[tokio::test]
async fn camel_case_params_reach_the_domain_op() {
    let (core, word, _) = setup();
    core.execute_document_op(
        &Principal::desktop(),
        "document.bibliography.format",
        json!({ "style": "apa", "selector": "all", "dryRun": true }),
        Some(KEY),
    )
    .await
    .unwrap();
    assert!(matches!(
        &word.calls()[0],
        DocumentOp::FormatBibliography { dry_run: true, .. }
    ));
}

#[tokio::test]
async fn update_fields_and_structure_permissions_are_enforced() {
    let (core, word, _) = setup();
    let writer = Principal::plugin(
        "@scope/writer",
        PermissionSet::from_grants([Permission::DocumentWrite]),
    );
    core.execute_document_op(
        &writer,
        "document.updateFields",
        json!({ "scope": "all" }),
        Some(KEY),
    )
    .await
    .unwrap();
    assert!(matches!(
        &word.calls()[0],
        DocumentOp::UpdateFields {
            scope: FieldScope::All
        }
    ));

    let error = core
        .execute_document_op(
            &writer,
            "document.insertList",
            json!({ "kind": "bullet", "at": { "kind": "selection" } }),
            Some("01J8ZCCCCCCC"),
        )
        .await
        .unwrap_err();
    assert_eq!(error.code(), "WSH-SEC-0703");
}

#[tokio::test]
async fn read_context_reports_selection_kind() {
    let mut context = empty_context();
    context.selection.kind = SelectionKind::Text;
    context.selection.text_preview = "hello".to_owned();
    let word = Arc::new(MockWord::new().with_context(context));
    let core = Core::new(word, Arc::new(FixedClock::new(1_000)));
    let read = core.read_context(&Principal::desktop()).await.unwrap();
    assert_eq!(read.selection.kind, SelectionKind::Text);
    assert_eq!(read.selection.text_preview, "hello");
    assert!(read.document.path.is_none());
}

/// Adapter that never finishes within the test timeout.
struct SlowWord;

impl WordPort for SlowWord {
    fn capabilities(&self) -> CapabilitySet {
        CapabilitySet::all()
    }

    fn context(&self) -> wshort_core::PortFuture<'_, wshort_domain::DocumentContext> {
        Box::pin(async move { Ok(empty_context()) })
    }

    fn apply(&self, _op: DocumentOp) -> wshort_core::PortFuture<'_, wshort_domain::OpOutcome> {
        Box::pin(async move {
            tokio::time::sleep(Duration::from_millis(50)).await;
            Ok(wshort_domain::OpOutcome::empty())
        })
    }
}

#[tokio::test]
async fn timeout_is_reported_and_result_stays_unknown() {
    let clock = Arc::new(FixedClock::new(1_000));
    let core = Core::new(Arc::new(SlowWord), clock).request_timeout(Duration::from_millis(1));

    let error = core
        .execute_document_op(
            &Principal::desktop(),
            "document.applyStyle",
            apply_style_params("Heading 1"),
            Some(KEY),
        )
        .await
        .unwrap_err();
    assert_eq!(error.code(), "WSH-WORD-0103");
    assert!(error.retryable());

    let retry = core
        .execute_document_op(
            &Principal::desktop(),
            "document.applyStyle",
            apply_style_params("Heading 1"),
            Some(KEY),
        )
        .await
        .unwrap_err();
    assert_eq!(retry.code(), "WSH-RT-0525");
}

#[tokio::test]
async fn target_paragraph_is_accepted() {
    let (core, word, _) = setup();
    core.execute_document_op(
        &Principal::desktop(),
        "document.setParagraph",
        json!({
            "target": { "kind": "paragraph", "index": 4 },
            "paragraph": { "alignment": "center", "spaceBeforePt": 6.0 }
        }),
        Some(KEY),
    )
    .await
    .unwrap();
    assert!(matches!(
        &word.calls()[0],
        DocumentOp::SetParagraph {
            target: Target::Paragraph { index: 4 },
            ..
        }
    ));
}
