//! JSON-RPC method dispatch to `wshort-core`.

use std::sync::Arc;

use serde_json::{json, Map, Value};
use wshort_core::Core;
use wshort_domain::{CommandId, WShortError};

use crate::errors;
use crate::rpc::{RequestId, Response};
use crate::version;

pub struct ApiContext {
    pub core: Arc<Core>,
    pub session_id: String,
    pub server_version: String,
}

pub async fn dispatch(ctx: &ApiContext, id: &RequestId, method: &str, params: Value) -> Response {
    let result = dispatch_inner(ctx, method, params).await;
    match result {
        Ok(value) => Response::success(id.as_json(), value),
        Err(err) => Response::failure(id.as_json(), errors::from_wshort(&err)),
    }
}

async fn dispatch_inner(
    ctx: &ApiContext,
    method: &str,
    params: Value,
) -> Result<Value, WShortError> {
    match method {
        "initialize" => handle_initialize(ctx, params),
        "system.ping" => Ok(json!({ "pong": true })),
        "context.get" => handle_context_get(ctx).await,
        "command.list" => handle_command_list(ctx, params),
        "command.execute" => handle_command_execute(ctx, params).await,
        _ if wshort_core::descriptor(method).is_some() => {
            handle_document_op(ctx, method, params).await
        }
        _ => Err(WShortError::MethodNotFound {
            method: method.to_owned(),
        }),
    }
}

fn handle_initialize(ctx: &ApiContext, params: Value) -> Result<Value, WShortError> {
    let obj = params
        .as_object()
        .ok_or_else(|| WShortError::InvalidParams {
            method: "initialize".to_owned(),
            detail: "params must be an object".to_owned(),
        })?;
    let protocol_version = obj
        .get("protocolVersion")
        .and_then(Value::as_str)
        .ok_or_else(|| WShortError::InvalidParams {
            method: "initialize".to_owned(),
            detail: "protocolVersion is required".to_owned(),
        })?;
    version::check_protocol_version(protocol_version).map_err(|_| {
        WShortError::ApiVersionMismatch {
            plugin: "client".to_owned(),
            found: 0,
            required: version::PROTOCOL_VERSION.to_owned(),
        }
    })?;
    // Note: the above maps to ApiVersionMismatch; we also want -32010. errors.rs maps ApiVersionMismatch -> UNSUPPORTED_PROTOCOL. Good.

    let caps = ctx.core.capabilities();
    let mut capabilities = Map::new();
    // Expose capabilities as map name->bool. Use CapabilitySet methods? I'll inspect; for now include known ones.
    for cap in wshort_domain::Capability::ALL {
        capabilities.insert(cap.as_str().to_owned(), Value::Bool(caps.supports(cap)));
    }

    Ok(json!({
        "serverVersion": ctx.server_version,
        "protocolVersion": version::PROTOCOL_VERSION,
        "sessionId": ctx.session_id,
        "capabilities": Value::Object(capabilities),
        "limits": {
            "maxPayloadBytes": crate::limits::MAX_PAYLOAD_BYTES,
            "requestTimeoutMs": wshort_core::DEFAULT_REQUEST_TIMEOUT.as_millis() as u64,
        }
    }))
}

async fn handle_context_get(ctx: &ApiContext) -> Result<Value, WShortError> {
    let principal = wshort_core::Principal::desktop();
    let context = ctx.core.read_context(&principal).await?;
    serde_json::to_value(context).map_err(|e| WShortError::Internal {
        message: format!("serialize context: {e}"),
    })
}

fn handle_command_list(ctx: &ApiContext, _params: Value) -> Result<Value, WShortError> {
    let commands = ctx.core.commands();
    serde_json::to_value(commands).map_err(|e| WShortError::Internal {
        message: format!("serialize commands: {e}"),
    })
}

async fn handle_command_execute(ctx: &ApiContext, params: Value) -> Result<Value, WShortError> {
    let obj = params
        .as_object()
        .ok_or_else(|| WShortError::InvalidParams {
            method: "command.execute".to_owned(),
            detail: "params must be an object".to_owned(),
        })?;
    let id = obj
        .get("id")
        .and_then(Value::as_str)
        .ok_or_else(|| WShortError::InvalidParams {
            method: "command.execute".to_owned(),
            detail: "id is required".to_owned(),
        })?;
    let command_id = CommandId::parse(id).map_err(|e| WShortError::InvalidParams {
        method: "command.execute".to_owned(),
        detail: e.to_string(),
    })?;
    let command_params = obj.get("params").cloned().unwrap_or(Value::Null);
    let idempotency_key = obj.get("idempotencyKey").and_then(Value::as_str);
    let principal = wshort_core::Principal::desktop();
    let result = ctx
        .core
        .execute_command(&principal, &command_id, command_params, idempotency_key)
        .await?;
    serde_json::to_value(result).map_err(|e| WShortError::Internal {
        message: format!("serialize result: {e}"),
    })
}

async fn handle_document_op(
    ctx: &ApiContext,
    method: &str,
    params: Value,
) -> Result<Value, WShortError> {
    let mut obj = params
        .as_object()
        .cloned()
        .ok_or_else(|| WShortError::InvalidParams {
            method: method.to_owned(),
            detail: "params must be an object".to_owned(),
        })?;
    let idempotency_key = obj
        .remove("idempotencyKey")
        .and_then(|v| v.as_str().map(ToOwned::to_owned));
    let cleaned = Value::Object(obj);
    let principal = wshort_core::Principal::desktop();
    let result = ctx
        .core
        .execute_document_op(&principal, method, cleaned, idempotency_key.as_deref())
        .await?;
    serde_json::to_value(result).map_err(|e| WShortError::Internal {
        message: format!("serialize result: {e}"),
    })
}
