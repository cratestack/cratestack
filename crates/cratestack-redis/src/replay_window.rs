//! Redis [`ReplayWindowStore`] for ADR 0006 §5's `window` replay mode.
//!
//! The per-kid state is two keys sharing a hash tag (so a Cluster keeps them
//! in one slot): `{<prefix>:rw:<hex kid>}:h`, the highest counter, and
//! `{...}:b`, a 256-bit ring in which bit `counter % 256` records that the
//! counter was seen. One Lua script tests and records a counter, and Redis
//! runs a script without interleaving any other command, so two replicas
//! racing on one counter cannot both be told `Accepted`: the second finds the
//! bit that `SETBIT` just flipped. The ring rule is the one
//! [`cratestack_core::WindowState`] implements for the in-memory store.
//!
//! State is O(1) per device and never expires (a TTL would silently reopen
//! the window for a device that is quiet for a while); delete the two keys
//! when a device key is revoked.
//!
//! **Fail direction: closed.** Any Redis error (unreachable, timeout, script
//! error) is returned as `CratestackError::Internal`, never as `Accepted`;
//! the COSE opener then answers `500` and the handler does not run.

use std::sync::{Arc, LazyLock};

use cratestack_core::{
    CratestackError, DEFAULT_WINDOW, ReplayVerdict, ReplayWindowStore, validate_window,
};
use redis::Script;
use redis::aio::ConnectionManager;
use tokio::sync::OnceCell;

use crate::connection_config::manager_config;

/// `KEYS[1]` highest, `KEYS[2]` ring; `ARGV[1]` counter, `ARGV[2]` window.
/// Returns 0 accepted, 1 replay, 2 too old.
static ACCEPT_SCRIPT: LazyLock<Script> = LazyLock::new(|| {
    Script::new(
        r#"
local c = tonumber(ARGV[1])
local w = tonumber(ARGV[2])
local h = redis.call('GET', KEYS[1])
if not h then
  redis.call('DEL', KEYS[2])
  redis.call('SETBIT', KEYS[2], c % 256, 1)
  redis.call('SET', KEYS[1], ARGV[1])
  return 0
end
h = tonumber(h)
if c > h then
  if c - h >= 256 then
    redis.call('DEL', KEYS[2])
  else
    for i = h + 1, c do redis.call('SETBIT', KEYS[2], i % 256, 0) end
  end
  redis.call('SETBIT', KEYS[2], c % 256, 1)
  redis.call('SET', KEYS[1], ARGV[1])
  return 0
end
if h - c >= w then return 2 end
if redis.call('SETBIT', KEYS[2], c % 256, 1) == 1 then return 1 end
return 0
"#,
    )
});

/// A [`ReplayWindowStore`] on Redis; see the module docs.
#[derive(Clone)]
pub struct RedisReplayWindowStore {
    client: redis::Client,
    prefix: String,
    window: u16,
    conn: Arc<OnceCell<ConnectionManager>>,
}

impl RedisReplayWindowStore {
    /// A store with the default 64-counter window.
    pub fn open(
        redis_url: impl redis::IntoConnectionInfo,
        key_prefix: impl Into<String>,
    ) -> Result<Self, CratestackError> {
        let client = redis::Client::open(redis_url).map_err(redis_error)?;
        Self::from_client(client, key_prefix, DEFAULT_WINDOW)
    }

    /// A store on an existing client with a window of `1..=256` counters.
    pub fn from_client(
        client: redis::Client,
        key_prefix: impl Into<String>,
        window: u16,
    ) -> Result<Self, CratestackError> {
        let prefix = key_prefix.into();
        let prefix = prefix.trim().trim_matches(':').to_owned();
        Ok(Self {
            client,
            prefix: if prefix.is_empty() {
                "cratestack".to_owned()
            } else {
                prefix
            },
            window: validate_window(window)?,
            conn: Arc::new(OnceCell::new()),
        })
    }

    /// The `(highest, ring)` keys of one kid.
    pub fn keys(&self, kid: &[u8]) -> (String, String) {
        let mut tag = String::with_capacity(self.prefix.len() + 8 + 2 * kid.len());
        tag.push('{');
        tag.push_str(&self.prefix);
        tag.push_str(":rw:");
        for byte in kid {
            tag.push_str(&format!("{byte:02x}"));
        }
        tag.push('}');
        (format!("{tag}:h"), format!("{tag}:b"))
    }

    async fn connection(&self) -> Result<ConnectionManager, CratestackError> {
        let manager = self
            .conn
            .get_or_try_init(|| async {
                ConnectionManager::new_with_config(self.client.clone(), manager_config()).await
            })
            .await
            .map_err(redis_error)?;
        Ok(manager.clone())
    }
}

#[async_trait::async_trait]
impl ReplayWindowStore for RedisReplayWindowStore {
    async fn accept(&self, kid: &[u8], counter: u32) -> Result<ReplayVerdict, CratestackError> {
        let mut conn = self.connection().await?;
        let (highest, ring) = self.keys(kid);
        let code: i64 = ACCEPT_SCRIPT
            .key(highest)
            .key(ring)
            .arg(counter)
            .arg(self.window)
            .invoke_async(&mut conn)
            .await
            .map_err(redis_error)?;
        match code {
            0 => Ok(ReplayVerdict::Accepted),
            1 => Ok(ReplayVerdict::Replay),
            2 => Ok(ReplayVerdict::TooOld),
            other => Err(CratestackError::Internal(format!(
                "redis replay window: unexpected script result {other}"
            ))),
        }
    }
}

fn redis_error(error: redis::RedisError) -> CratestackError {
    CratestackError::Internal(format!("redis replay window: {error}"))
}
