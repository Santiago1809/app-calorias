//! Pure last-write-wins merge decision, symmetric across devices.

/// Any timestamp beyond `now + 5 minutes` is clamped so a phone with a wrong
/// clock cannot win forever. The server applies the same clamp on push.
pub const MAX_FUTURE_SKEW_MS: i64 = 5 * 60 * 1000;

pub fn clamp_timestamp(edited_at_ms: i64, now_ms: i64) -> i64 {
    let upper = now_ms.max(0).saturating_add(MAX_FUTURE_SKEW_MS);
    edited_at_ms.clamp(0, upper)
}

/// Local version as known from `sync_state` and the local database.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LocalVersion {
    pub fingerprint: Option<String>,
    pub edited_at_ms: i64,
    pub device_id: String,
    pub deleted: bool,
    pub pending: bool,
    /// False when this local record was never in the cloud (`seq` absent).
    pub synced: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RemoteVersion {
    pub fingerprint: Option<String>,
    pub edited_at_ms: i64,
    pub device_id: String,
    pub deleted: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MergeDecision {
    NoOp,
    ApplyRemote,
    PushLocal,
}

/// Decides which side wins one record. Symmetric: both devices evaluate the
/// same `(edited_at_ms, device_id)` ordering and pick the same winner.
/// A local record never synced before loses to the cloud on first link.
pub fn decide_merge(
    local: Option<&LocalVersion>,
    remote: &RemoteVersion,
    now_ms: i64,
) -> MergeDecision {
    let Some(local) = local else {
        return MergeDecision::ApplyRemote;
    };
    if !local.synced {
        return MergeDecision::ApplyRemote;
    }
    let same_content =
        local.deleted == remote.deleted && local.fingerprint == remote.fingerprint;
    if same_content {
        return MergeDecision::NoOp;
    }
    let local_ts = clamp_timestamp(local.edited_at_ms, now_ms);
    let remote_ts = clamp_timestamp(remote.edited_at_ms, now_ms);
    let local_key = (
        local_ts,
        local.device_id.as_str(),
        local.deleted,
        local.fingerprint.as_deref().unwrap_or(""),
    );
    let remote_key = (
        remote_ts,
        remote.device_id.as_str(),
        remote.deleted,
        remote.fingerprint.as_deref().unwrap_or(""),
    );
    if local_key > remote_key {
        MergeDecision::PushLocal
    } else {
        MergeDecision::ApplyRemote
    }
}
