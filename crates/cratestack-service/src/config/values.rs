//! The values a service builds its [`ServiceConfig`] from, when it read them from a file (ANR-1582).

use super::ServiceConfig;

/// Everything a [`ServiceConfig`] holds, for a service that read its settings from its own file rather than the
/// environment (ANR-1582). [`ServiceConfig::from_values`] builds the config from it without touching the process
/// environment; `production` replaces `{prefix}_ENV`.
///
/// It holds the same credentials as [`ServiceConfig`], so it deliberately has **no `Debug`**: a value that prints
/// itself is a value a log can print.
#[derive(Clone)]
pub struct ServiceConfigValues {
    /// The service's name.
    pub service_name: String,
    /// The listen host (the file supplies it; `from_env` defaults to `0.0.0.0`).
    pub host: String,
    /// The listen port.
    pub port: u16,
    /// The database connection URL; required when the `postgres` feature is enabled.
    #[cfg(feature = "postgres")]
    pub database_url: String,
    /// The Redis connection URL, when the service uses one.
    pub redis_url: Option<String>,
    /// The object-storage endpoint, when the service uses one.
    pub object_storage_endpoint: Option<String>,
    /// The object-storage public URL, when the service uses one.
    pub object_storage_public_url: Option<String>,
    /// The object-storage bucket, when the service uses one.
    pub object_storage_bucket: Option<String>,
    /// The object-storage access key, when the service uses one.
    pub object_storage_access_key: Option<String>,
    /// The object-storage secret key, when the service uses one.
    pub object_storage_secret_key: Option<String>,
    /// The public base URL the service is reached at.
    pub public_base_url: String,
    /// Whether this is a production deployment (the file's flag; no `{prefix}_ENV` read).
    pub production: bool,
}

impl ServiceConfig {
    /// Build the configuration from values a service read from its own file, without reading the process
    /// environment (ANR-1582). `from_env` stays the env-shaped wrapper it is.
    pub fn from_values(values: ServiceConfigValues) -> Self {
        Self {
            service_name: values.service_name,
            host: values.host,
            port: values.port,
            #[cfg(feature = "postgres")]
            database_url: values.database_url,
            redis_url: values.redis_url,
            object_storage_endpoint: values.object_storage_endpoint,
            object_storage_public_url: values.object_storage_public_url,
            object_storage_bucket: values.object_storage_bucket,
            object_storage_access_key: values.object_storage_access_key,
            object_storage_secret_key: values.object_storage_secret_key,
            public_base_url: values.public_base_url,
            production: values.production,
            env_prefix: String::new(),
        }
    }
}
