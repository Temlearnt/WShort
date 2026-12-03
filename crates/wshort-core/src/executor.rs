//! Use-case orchestration: validation, permission gates, idempotency, timeout.
//!
//! The core never touches COM, HTTP, V8, or the filesystem directly. Everything
//! external goes through a port (see `crate::ports`).

use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::Duration;

use serde_json::{Map, Value};

use wshort_domain::{
    new_trace_id, Capability, CapabilitySet, CommandId, CommandRegistry, CommandSpec,
    DocumentContext, DocumentOp, ExecutionResult, Permission, PermissionSet, Result, WShortError,
};

use crate::idempotency::{Begin, IdempotencyConfig, IdempotencyKey, IdempotencyTable};
use crate::methods;
use crate::ports::{Clock, WordPort};

/// Default request timeout from `docs/API_SPECIFICATION.md` section 8.
pub const DEFAULT_REQUEST_TIMEOUT: Duration = Duration::from_millis(10_000);

/// Identity making a request. Plugins get the grants the host approved; the
/// desktop UI uses [`Principal::desktop`].
#[derive(Clone, Debug)]
pub struct Principal {
    id: String,
    permissions: PermissionSet,
}

impl Principal {
    /// A plugin principal with explicit grants.
    #[must_use]
    pub fn plugin(id: impl Into<String>, permissions: PermissionSet) -> Self {
        Self {
            id: id.into(),
            permissions,
        }
    }

    /// The trusted desktop UI: every permission.
    #[must_use]
    pub fn desktop() -> Self {
        Self {
            id: "desktop".to_owned(),
            permissions: PermissionSet::all(),
        }
    }

    #[must_use]
    pub fn id(&self) -> &str {
        &self.id
    }

    /// Fail closed when the grant is missing.
    pub fn require(&self, permission: Permission) -> Result<()> {
        if self.permissions.allows(permission) {
            return Ok(());
        }
        Err(WShortError::PermissionDenied {
            perm: permission.as_str().to_owned(),
            plugin: self.id.clone(),
        })
    }
}

/// Where a builtin command goes. Plugin-provided handlers arrive in a later
/// milestone; builtins route to a typed document method with default params.
#[derive(Clone, Debug)]
pub struct CommandRoute {
    method: &'static str,
    params: Value,
}

impl CommandRoute {
    /// Validate the method name now, so registration fails loudly.
    pub fn new(method: &'static str, params: Value) -> Result<Self> {
        if methods::descriptor(method).is_none() {
            return Err(WShortError::MethodNotFound {
                method: method.to_owned(),
            });
        }
        let params = match params {
            Value::Null => Value::Object(Map::new()),
            other => other,
        };
        if !params.is_object() {
            return Err(WShortError::InvalidParams {
                method: method.to_owned(),
                detail: "default command params must be a JSON object".to_owned(),
            });
        }
        Ok(Self { method, params })
    }

    #[must_use]
    pub fn method(&self) -> &'static str {
        self.method
    }

    #[must_use]
    pub fn params(&self) -> &Value {
        &self.params
    }
}

/// Application facade. Cheap to wrap in `Arc` and share between transports.
pub struct Core {
    word: Arc<dyn WordPort>,
    clock: Arc<dyn Clock>,
    idempotency: IdempotencyTable,
    specs: CommandRegistry,
    routes: BTreeMap<CommandId, CommandRoute>,
    request_timeout: Duration,
}

impl Core {
    #[must_use]
    pub fn new(word: Arc<dyn WordPort>, clock: Arc<dyn Clock>) -> Self {
        Self::with_config(word, clock, IdempotencyConfig::default())
    }

    #[must_use]
    pub fn with_config(
        word: Arc<dyn WordPort>,
        clock: Arc<dyn Clock>,
        idempotency: IdempotencyConfig,
    ) -> Self {
        Self {
            idempotency: IdempotencyTable::new(Arc::clone(&clock), idempotency),
            word,
            clock,
            specs: CommandRegistry::new(),
            routes: BTreeMap::new(),
            request_timeout: DEFAULT_REQUEST_TIMEOUT,
        }
    }

    #[must_use]
    pub fn request_timeout(mut self, timeout: Duration) -> Self {
        self.request_timeout = timeout;
        self
    }

    #[must_use]
    pub fn capabilities(&self) -> CapabilitySet {
        self.word.capabilities()
    }

    #[must_use]
    pub fn commands(&self) -> Vec<&CommandSpec> {
        self.specs.list(None)
    }

    /// Register a builtin command. The spec must describe the same permission
    /// and capability as the route; a mismatch is a startup bug, not a warning.
    pub fn register_command(&mut self, spec: CommandSpec, route: CommandRoute) -> Result<()> {
        let descriptor =
            methods::descriptor(route.method()).ok_or_else(|| WShortError::MethodNotFound {
                method: route.method().to_owned(),
            })?;
        if spec.permission != descriptor.permission
            || spec.capability != Some(descriptor.capability)
        {
            return Err(WShortError::ConfigInvalid {
                path: "command.route".to_owned(),
                message: format!(
                    "command {} does not match method {}",
                    spec.id, descriptor.name
                ),
            });
        }
        self.specs.register(spec.clone())?;
        self.routes.insert(spec.id, route);
        Ok(())
    }

    /// `context.get`: read document state.
    pub async fn read_context(&self, principal: &Principal) -> Result<DocumentContext> {
        self.require_capability(Capability::DocumentReadContext)?;
        principal.require(Permission::DocumentRead)?;

        match tokio::time::timeout(self.request_timeout, self.word.context()).await {
            Ok(result) => result,
            Err(_) => Err(self.timeout("context.get")),
        }
    }

    /// Execute one typed `document.*` method.
    ///
    /// Every method in [`methods::DOCUMENT_METHODS`] mutates the document, so
    /// an idempotency key is mandatory. A key is never generated here.
    pub async fn execute_document_op(
        &self,
        principal: &Principal,
        method: &str,
        params: Value,
        idempotency_key: Option<&str>,
    ) -> Result<ExecutionResult> {
        let descriptor =
            methods::descriptor(method).ok_or_else(|| WShortError::MethodNotFound {
                method: method.to_owned(),
            })?;

        self.require_capability(descriptor.capability)?;
        principal.require(descriptor.permission)?;

        let op = methods::parse_params(method, params.clone())?;
        let key = match idempotency_key {
            Some(raw) => IdempotencyKey::parse(method, raw)?,
            None => {
                return Err(WShortError::IdempotencyKeyRequired {
                    method: method.to_owned(),
                })
            }
        };
        let hash = request_hash(method, &params)?;

        match self.idempotency.begin(principal.id(), method, &key, hash)? {
            Begin::Fresh => {}
            Begin::Replay(payload) => {
                let mut replay: ExecutionResult =
                    serde_json::from_str(&payload).map_err(|error| WShortError::Internal {
                        message: format!("stored idempotency result is corrupt: {error}"),
                    })?;
                replay.replayed = true;
                return Ok(replay);
            }
            Begin::Unknown => {
                return Err(WShortError::IdempotencyUnknown {
                    method: method.to_owned(),
                })
            }
            Begin::TooLarge => {
                return Err(WShortError::IdempotencyResultTooLarge {
                    method: method.to_owned(),
                })
            }
        }

        self.run(principal, method, op, &key).await
    }

    /// Execute a registered builtin command. Request params override the
    /// command defaults, then the same executor runs.
    pub async fn execute_command(
        &self,
        principal: &Principal,
        id: &CommandId,
        params: Value,
        idempotency_key: Option<&str>,
    ) -> Result<ExecutionResult> {
        let route = self
            .routes
            .get(id)
            .ok_or_else(|| WShortError::MethodNotFound {
                method: id.to_string(),
            })?;
        if self.specs.get(id).is_none() {
            return Err(WShortError::Internal {
                message: format!("command {id} has a route but no spec"),
            });
        }
        let params =
            merge_params(route.params(), params).map_err(|detail| WShortError::InvalidParams {
                method: format!("command.execute:{id}"),
                detail,
            })?;
        self.execute_document_op(principal, route.method(), params, idempotency_key)
            .await
    }

    async fn run(
        &self,
        principal: &Principal,
        method: &str,
        op: DocumentOp,
        key: &IdempotencyKey,
    ) -> Result<ExecutionResult> {
        let started = self.clock.now_ms();
        let outcome = match tokio::time::timeout(self.request_timeout, self.word.apply(op)).await {
            Ok(Ok(outcome)) => outcome,
            Ok(Err(error)) => {
                // The mutation may have partially run. Keep the reservation so a
                // retry with the same key reports `IdempotencyUnknown`.
                return Err(error);
            }
            Err(_) => return Err(self.timeout(method)),
        };

        let result = ExecutionResult {
            ok: true,
            method: method.to_owned(),
            trace_id: new_trace_id(),
            duration_ms: elapsed_ms(self.clock.as_ref(), started),
            affected: outcome.affected,
            warnings: outcome.warnings,
            replayed: false,
        };
        let payload = serde_json::to_string(&result).map_err(|error| WShortError::Internal {
            message: format!("could not serialize execution result: {error}"),
        })?;
        self.idempotency
            .complete(principal.id(), method, key, &payload)?;
        Ok(result)
    }

    fn require_capability(&self, capability: Capability) -> Result<()> {
        if self.word.capabilities().supports(capability) {
            return Ok(());
        }
        Err(WShortError::CapabilityUnavailable {
            capability: capability.as_str().to_owned(),
        })
    }

    fn timeout(&self, op: &str) -> WShortError {
        WShortError::Timeout {
            ms: self.request_timeout.as_millis().min(u128::from(u64::MAX)) as u64,
            op: op.to_owned(),
        }
    }
}

/// FNV-1a over method and canonical params. Identical requests replay;
/// different params under one key conflict.
///
/// Canonicalization sorts object keys explicitly: the workspace may enable
/// `serde_json/preserve_order`, so `Value::to_string` alone is not canonical
/// across builds.
fn request_hash(method: &str, params: &Value) -> Result<u64> {
    let encoded = canonical_json(params)?;
    let mut hash = 0xcbf2_9ce4_8422_2325_u64;
    for byte in method
        .bytes()
        .chain(std::iter::once(0))
        .chain(encoded.bytes())
    {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    Ok(hash)
}

fn canonical_json(value: &Value) -> Result<String> {
    let internal = |error: serde_json::Error| WShortError::Internal {
        message: format!("could not canonicalize params: {error}"),
    };
    match value {
        Value::Object(map) => {
            let mut keys: Vec<&String> = map.keys().collect();
            keys.sort_unstable();
            let mut encoded = String::from("{");
            for (index, key) in keys.into_iter().enumerate() {
                if index > 0 {
                    encoded.push(',');
                }
                encoded.push_str(&serde_json::to_string(key).map_err(internal)?);
                encoded.push(':');
                encoded.push_str(&canonical_json(&map[key])?);
            }
            encoded.push('}');
            Ok(encoded)
        }
        Value::Array(items) => {
            let mut encoded = String::from("[");
            for (index, item) in items.iter().enumerate() {
                if index > 0 {
                    encoded.push(',');
                }
                encoded.push_str(&canonical_json(item)?);
            }
            encoded.push(']');
            Ok(encoded)
        }
        scalar => serde_json::to_string(scalar).map_err(internal),
    }
}

fn merge_params(defaults: &Value, overrides: Value) -> std::result::Result<Value, String> {
    match (defaults, overrides) {
        (Value::Object(base), Value::Object(extra)) => {
            let mut merged = base.clone();
            for (key, value) in extra {
                merged.insert(key, value);
            }
            Ok(Value::Object(merged))
        }
        (Value::Object(base), Value::Null) => Ok(Value::Object(base.clone())),
        (_, _) => Err("command params must be a JSON object".to_owned()),
    }
}

fn elapsed_ms(clock: &dyn Clock, started: u64) -> u32 {
    let elapsed = clock.now_ms().saturating_sub(started);
    elapsed.min(u64::from(u32::MAX)) as u32
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod tests {
    use super::*;

    #[test]
    fn request_hash_is_stable_and_order_insensitive() {
        let a = serde_json::json!({ "target": { "kind": "selection" }, "style": "x" });
        let b = serde_json::json!({ "style": "x", "target": { "kind": "selection" } });
        assert_eq!(
            request_hash("m", &a).unwrap(),
            request_hash("m", &b).unwrap()
        );
        assert_ne!(
            request_hash("m", &a).unwrap(),
            request_hash("n", &a).unwrap()
        );
        let c = serde_json::json!({ "target": { "kind": "selection" }, "style": "y" });
        assert_ne!(
            request_hash("m", &a).unwrap(),
            request_hash("m", &c).unwrap()
        );
    }

    #[test]
    fn merge_params_overrides_defaults() {
        let merged = merge_params(
            &serde_json::json!({ "target": { "kind": "selection" }, "style": "Heading 1" }),
            serde_json::json!({ "style": "Heading 2" }),
        )
        .unwrap();
        assert_eq!(merged["style"], "Heading 2");
        assert_eq!(merged["target"]["kind"], "selection");
    }

    #[test]
    fn merge_params_rejects_non_objects() {
        assert!(merge_params(&serde_json::json!({}), serde_json::json!(3)).is_err());
    }

    #[test]
    fn principal_fails_closed() {
        let plugin = Principal::plugin("p", PermissionSet::from_grants([Permission::DocumentRead]));
        assert!(plugin.require(Permission::DocumentRead).is_ok());
        assert_eq!(
            plugin
                .require(Permission::DocumentWrite)
                .unwrap_err()
                .code(),
            "WSH-SEC-0703"
        );
        assert!(Principal::desktop()
            .require(Permission::PluginManage)
            .is_ok());
    }

    #[test]
    fn command_route_rejects_unknown_method() {
        let error = CommandRoute::new("document.nope", serde_json::json!({})).unwrap_err();
        assert_eq!(error.code(), "WSH-SYS-0804");
    }
}
