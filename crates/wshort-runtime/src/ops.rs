//! `deno_core` ops exposed to plugin JavaScript.
//!
//! The ops are registered by the extension in `ext.rs`. They read the plugin
//! identity from `OpState`; JavaScript never supplies it.

use std::cell::RefCell;
use std::rc::Rc;

use deno_core::{op2, OpState};

use crate::context::PluginContext;
use crate::protocol::{RpcRequest, RpcResponse};

#[op2(fast)]
pub fn op_wshort_log(level: u32, #[string] message: &str) {
    match level {
        1 => tracing::warn!(target: "wshort.plugin", "{}", message),
        2 => tracing::error!(target: "wshort.plugin", "{}", message),
        _ => tracing::info!(target: "wshort.plugin", "{}", message),
    }
}

#[op2]
#[serde]
pub async fn op_wshort_rpc(
    state: Rc<RefCell<OpState>>,
    #[serde] request: RpcRequest,
) -> RpcResponse {
    let context = {
        let Ok(state) = state.try_borrow() else {
            return RpcResponse::error("WSH-RT-0501", "op state is already borrowed");
        };
        state.try_borrow::<PluginContext>().cloned()
    };

    let Some(context) = context else {
        return RpcResponse::error("WSH-RT-0504", "plugin context is missing");
    };

    let mut cancel = context.cancel.clone();
    if *cancel.borrow() {
        return RpcResponse::error("WSH-RT-0502", "plugin runtime terminated");
    }

    let call = context.host.call(
        context.id.clone(),
        context.permissions.clone(),
        request.method,
        request.params,
        cancel.clone(),
    );

    tokio::select! {
        result = call => {
            match result {
                Ok(value) => RpcResponse::ok(value),
                Err(error) => RpcResponse::error(error.code(), error.to_string()),
            }
        }
        _ = cancel.changed() => {
            RpcResponse::error("WSH-RT-0502", "plugin runtime terminated")
        }
    }
}
