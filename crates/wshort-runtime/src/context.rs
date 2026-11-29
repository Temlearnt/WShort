//! Plugin identity, permissions, and the host dispatcher contract.

use std::fmt;
use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;

use serde::{Deserialize, Serialize};
use serde_json::Value;
use tokio::sync::watch;

use wshort_domain::WShortError;

/// Stable identity of a plugin runtime. The value is created by the host and is
/// never accepted from plugin JavaScript.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(transparent)]
pub struct PluginId(String);

impl PluginId {
    #[must_use]
    pub fn new(id: impl Into<String>) -> Self {
        Self(id.into())
    }

    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for PluginId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl From<String> for PluginId {
    fn from(value: String) -> Self {
        Self(value)
    }
}

impl From<&str> for PluginId {
    fn from(value: &str) -> Self {
        Self(value.to_owned())
    }
}

/// Permission set carried in `OpState`. M2 only records whether the plugin is
/// first-party; M3 adds the real capability table. Because each plugin has its
/// own isolate, this value cannot be spoofed by another plugin.
#[derive(Clone, Debug, Default)]
pub struct PermissionSet {
    pub first_party: bool,
}

impl PermissionSet {
    #[must_use]
    pub fn first_party() -> Self {
        Self { first_party: true }
    }

    #[must_use]
    pub fn untrusted() -> Self {
        Self { first_party: false }
    }
}

/// Future returned by a host dispatcher.
pub type HostFuture =
    Pin<Box<dyn Future<Output = Result<Value, WShortError>> + Send + 'static>>;

/// Host-side implementation of plugin calls.
///
/// Implementations receive the plugin identity from `OpState`, never from
/// JavaScript. The cancellation receiver is closed when the plugin runtime is
/// terminated; cancellable work should stop when it changes to `true`.
pub trait HostDispatcher: Send + Sync {
    fn call(
        &self,
        plugin: PluginId,
        permissions: PermissionSet,
        method: String,
        params: Value,
        cancel: watch::Receiver<bool>,
    ) -> HostFuture;
}

/// Per-isolate state inserted into `deno_core::OpState`.
#[derive(Clone)]
pub struct PluginContext {
    pub id: PluginId,
    pub permissions: PermissionSet,
    pub host: Arc<dyn HostDispatcher>,
    pub cancel: watch::Receiver<bool>,
}
