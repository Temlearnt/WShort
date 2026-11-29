//! Typed, classified errors with stable codes (see docs/SYSTEM_DESIGN.md §4.1).
//!
//! Codes are part of the public contract: never renumber an existing variant.

use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

pub type Result<T> = std::result::Result<T, WShortError>;

/// How the caller should react. This is the only field UI logic should branch on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ErrorClass {
    /// May succeed if retried after a short delay.
    Transient,
    /// Cannot be retried as-is; user must change something (open Word, select text).
    Recoverable,
    /// Configuration or permission problem.
    Configuration,
    /// Component must be restarted.
    Fatal,
    /// Our bug. Collect a trace id and a log.
    Bug,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ErrorInfo {
    pub code: String,
    pub class: ErrorClass,
    pub retryable: bool,
    pub message: String,
    pub trace_id: String,
}

#[derive(Debug, thiserror::Error)]
pub enum WShortError {
    #[error("Microsoft Word is not available: {detail}")]
    WordUnavailable { detail: String },

    #[error("COM call failed ({hresult:#010x}) during {context}")]
    ComFailure { hresult: i32, context: String },

    #[error("no active document")]
    NoActiveDocument,

    #[error("document is read-only: {reason}")]
    DocumentReadOnly { reason: String },

    #[error("invalid selection: {kind}")]
    InvalidSelection { kind: String },

    #[error("shortcut {chord} conflicts with: {with}")]
    ShortcutConflict { chord: String, with: String },

    #[error("plugin {id} failed: {reason}")]
    PluginFailure { id: String, reason: String },

    #[error("script error: {message}")]
    ScriptError { message: String },

    #[error("runtime for plugin {plugin} terminated: {reason}")]
    RuntimeTerminated { plugin: String, reason: String },

    #[error("module resolution denied for {specifier}: {reason}")]
    ModuleResolveDenied { specifier: String, reason: String },

    #[error("runtime initialization failed: {message}")]
    RuntimeInitFailed { message: String },

    #[error("runtime for plugin {plugin} is busy")]
    RuntimeBusy { plugin: String },

    #[error("permission denied for {perm} (plugin {plugin})")]
    PermissionDenied { perm: String, plugin: String },

    #[error("could not modify document during {op}: {detail}")]
    DocModificationFailed { op: String, detail: String },

    #[error("operation {op} timed out after {ms} ms")]
    Timeout { ms: u64, op: String },

    #[error("verification failed: expected {expected}, got {actual}")]
    VerificationFailed { expected: String, actual: String },

    #[error("invalid configuration at {path}: {message}")]
    ConfigInvalid { path: String, message: String },

    #[error("config migration {from} -> {to} failed: {reason}")]
    MigrationFailed { from: u32, to: u32, reason: String },

    #[error("unsupported on this platform: {feature}")]
    UnsupportedPlatform { feature: String },

    #[error("i/o error at {path}: {message}")]
    Io { path: String, message: String },

    #[error("internal error: {message}")]
    Internal { message: String },
}

impl WShortError {
    /// Stable machine-readable code. Changing one is a breaking API change.
    #[must_use]
    pub fn code(&self) -> &'static str {
        match self {
            Self::WordUnavailable { .. } => "WSH-WORD-0101",
            Self::ComFailure { .. } => "WSH-WORD-0102",
            Self::Timeout { .. } => "WSH-WORD-0103",
            Self::NoActiveDocument => "WSH-DOC-0201",
            Self::DocumentReadOnly { .. } => "WSH-DOC-0202",
            Self::InvalidSelection { .. } => "WSH-DOC-0203",
            Self::DocModificationFailed { .. } => "WSH-DOC-0410",
            Self::VerificationFailed { .. } => "WSH-DOC-0421",
            Self::ShortcutConflict { .. } => "WSH-SHORT-0301",
            Self::PluginFailure { .. } => "WSH-PLUG-0404",
            Self::ScriptError { .. } => "WSH-RT-0501",
            Self::RuntimeTerminated { .. } => "WSH-RT-0502",
            Self::ModuleResolveDenied { .. } => "WSH-RT-0503",
            Self::RuntimeInitFailed { .. } => "WSH-RT-0504",
            Self::RuntimeBusy { .. } => "WSH-RT-0505",
            Self::PermissionDenied { .. } => "WSH-SEC-0703",
            Self::ConfigInvalid { .. } => "WSH-CFG-0601",
            Self::MigrationFailed { .. } => "WSH-CFG-0602",
            Self::UnsupportedPlatform { .. } => "WSH-SYS-0802",
            Self::Io { .. } => "WSH-SYS-0801",
            Self::Internal { .. } => "WSH-SYS-0899",
        }
    }

    #[must_use]
    pub fn class(&self) -> ErrorClass {
        match self {
            Self::WordUnavailable { .. } | Self::ComFailure { .. } | Self::Timeout { .. } => {
                ErrorClass::Transient
            }
            Self::NoActiveDocument
            | Self::DocumentReadOnly { .. }
            | Self::InvalidSelection { .. }
            | Self::DocModificationFailed { .. }
            | Self::PluginFailure { .. }
            | Self::ScriptError { .. }
            | Self::Io { .. } => ErrorClass::Recoverable,
            Self::ShortcutConflict { .. }
            | Self::PermissionDenied { .. }
            | Self::ConfigInvalid { .. }
            | Self::MigrationFailed { .. }
            | Self::UnsupportedPlatform { .. }
            | Self::ModuleResolveDenied { .. } => ErrorClass::Configuration,
            Self::VerificationFailed { .. } | Self::Internal { .. } => ErrorClass::Bug,
            Self::RuntimeTerminated { .. } | Self::RuntimeInitFailed { .. } => ErrorClass::Fatal,
            Self::RuntimeBusy { .. } => ErrorClass::Transient,
        }
    }

    #[must_use]
    pub fn retryable(&self) -> bool {
        matches!(self.class(), ErrorClass::Transient)
    }

    #[must_use]
    pub fn info(&self) -> ErrorInfo {
        self.info_with_trace(new_trace_id())
    }

    #[must_use]
    pub fn info_with_trace(&self, trace_id: String) -> ErrorInfo {
        ErrorInfo {
            code: self.code().to_string(),
            class: self.class(),
            retryable: self.retryable(),
            message: self.to_string(),
            trace_id,
        }
    }
}

/// Short correlation id: not a UUID, just enough to join a UI report to a log line.
#[must_use]
pub fn new_trace_id() -> String {
    use std::sync::atomic::{AtomicU64, Ordering};
    static COUNTER: AtomicU64 = AtomicU64::new(0);

    let n = COUNTER.fetch_add(1, Ordering::Relaxed);
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos() as u64);
    let hi = (nanos >> 32) as u32 ^ n as u32;
    let lo = nanos as u32 ^ std::process::id();
    format!("{hi:08x}{lo:08x}")
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod tests {
    use super::*;

    #[test]
    fn every_variant_has_a_stable_code() {
        let samples = [
            WShortError::WordUnavailable { detail: "x".into() },
            WShortError::ComFailure {
                hresult: -1,
                context: "x".into(),
            },
            WShortError::NoActiveDocument,
            WShortError::DocumentReadOnly { reason: "x".into() },
            WShortError::InvalidSelection { kind: "x".into() },
            WShortError::ShortcutConflict {
                chord: "Ctrl+A".into(),
                with: "x".into(),
            },
            WShortError::PluginFailure {
                id: "p".into(),
                reason: "x".into(),
            },
            WShortError::ScriptError {
                message: "x".into(),
            },
            WShortError::RuntimeTerminated {
                plugin: "p".into(),
                reason: "x".into(),
            },
            WShortError::ModuleResolveDenied {
                specifier: "s".into(),
                reason: "x".into(),
            },
            WShortError::RuntimeInitFailed {
                message: "x".into(),
            },
            WShortError::RuntimeBusy {
                plugin: "p".into(),
            },
            WShortError::PermissionDenied {
                perm: "p".into(),
                plugin: "x".into(),
            },
            WShortError::DocModificationFailed {
                op: "o".into(),
                detail: "x".into(),
            },
            WShortError::Timeout {
                ms: 1,
                op: "o".into(),
            },
            WShortError::VerificationFailed {
                expected: "a".into(),
                actual: "b".into(),
            },
            WShortError::ConfigInvalid {
                path: "p".into(),
                message: "m".into(),
            },
            WShortError::MigrationFailed {
                from: 1,
                to: 2,
                reason: "r".into(),
            },
            WShortError::UnsupportedPlatform {
                feature: "f".into(),
            },
            WShortError::Io {
                path: "p".into(),
                message: "m".into(),
            },
            WShortError::Internal {
                message: "m".into(),
            },
        ];

        for err in &samples {
            let code = err.code();
            let parts: Vec<&str> = code.split('-').collect();
            assert_eq!(parts.len(), 3, "code must be WSH-DOMAIN-NNNN: {code}");
            assert_eq!(parts[0], "WSH", "bad prefix: {code}");
            assert!(
                !parts[1].is_empty() && parts[1].chars().all(|c| c.is_ascii_uppercase()),
                "bad domain: {code}"
            );
            assert_eq!(parts[2].len(), 4, "bad number: {code}");
            assert!(
                parts[2].chars().all(|c| c.is_ascii_digit()),
                "bad number: {code}"
            );
            assert!(!err.to_string().is_empty());
        }
    }

    #[test]
    fn codes_are_unique_per_variant() {
        let mut seen = std::collections::HashSet::new();
        for e in [
            WShortError::NoActiveDocument,
            WShortError::DocumentReadOnly {
                reason: String::new(),
            },
            WShortError::InvalidSelection {
                kind: String::new(),
            },
            WShortError::VerificationFailed {
                expected: String::new(),
                actual: String::new(),
            },
            WShortError::Internal {
                message: String::new(),
            },
        ] {
            assert!(seen.insert(e.code()), "duplicate code {}", e.code());
        }
    }

    #[test]
    fn only_transient_errors_are_retryable() {
        assert!(WShortError::Timeout {
            ms: 5,
            op: "x".into()
        }
        .retryable());
        assert!(WShortError::RuntimeBusy {
            plugin: "p".into()
        }
        .retryable());
        assert!(!WShortError::RuntimeTerminated {
            plugin: "p".into(),
            reason: "x".into()
        }
        .retryable());
        assert!(!WShortError::NoActiveDocument.retryable());
        assert!(!WShortError::ConfigInvalid {
            path: "p".into(),
            message: "m".into()
        }
        .retryable());
    }

    #[test]
    fn trace_ids_differ_between_calls() {
        let a = new_trace_id();
        let b = new_trace_id();
        assert_ne!(a, b);
        assert_eq!(a.len(), 16);
    }

    #[test]
    fn error_info_serializes_camel_case() {
        let info = WShortError::NoActiveDocument.info();
        let json = serde_json::to_value(&info).unwrap();
        assert!(json.get("traceId").is_some());
        assert!(json.get("trace_id").is_none());
        assert_eq!(json["code"], "WSH-DOC-0201");
    }
}
