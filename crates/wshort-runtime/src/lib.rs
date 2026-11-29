//! Embedded `deno_core` runtime and the Rust/JS op bridge.
//!
//! M2 provides one isolate per plugin, each on its own OS thread. See
//! `docs/ADR/0015-per-plugin-isolate.md` for the design.

#![forbid(unsafe_code)]

mod bootstrap;
mod cache;
mod context;
mod error;
mod ext;
mod loader;
mod ops;
mod plugin;
mod protocol;
mod runtime;
mod watchdog;

pub use context::{
    HostDispatcher, HostFuture, PermissionSet, PluginContext, PluginId,
};
pub use protocol::{RpcError, RpcRequest, RpcResponse};
pub use plugin::PluginHandle;
pub use runtime::{
    PluginSpec, RuntimeConfig, RuntimeHandle, RuntimeLimits,
};
pub use plugin::TerminationReason;

pub const CRATE_NAME: &str = "wshort-runtime";
