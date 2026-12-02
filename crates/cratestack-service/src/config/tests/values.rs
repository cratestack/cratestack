//! The value path: a service that read its own file (ANR-1582).

use super::super::{ServiceConfig, ServiceConfigValues};
use super::lookup_from;

fn values() -> ServiceConfigValues {
    ServiceConfigValues {
        service_name: "auth-service".to_owned(),
        host: "10.0.0.5".to_owned(),
        port: 9090,
        #[cfg(feature = "postgres")]
        database_url: "postgres://a/b".to_owned(),
        redis_url: Some("redis://localhost:6379".to_owned()),
        object_storage_endpoint: None,
        object_storage_public_url: None,
        object_storage_bucket: None,
        object_storage_access_key: None,
        object_storage_secret_key: None,
        public_base_url: "https://auth.example.com".to_owned(),
        production: true,
    }
}

#[test]
fn values_build_the_config_without_the_environment() {
    let config = ServiceConfig::from_values(values());

    assert_eq!(config.service_name, "auth-service");
    assert_eq!(config.host, "10.0.0.5");
    assert_eq!(config.port, 9090);
    assert_eq!(config.public_base_url, "https://auth.example.com");
    assert!(
        config.is_production(),
        "the value is the answer, not {{prefix}}_ENV"
    );
}

#[test]
fn values_can_say_not_production() {
    let mut values = values();
    values.production = false;
    assert!(!ServiceConfig::from_values(values).is_production());
}

#[test]
fn env_production_flag_is_read() {
    let lookup = lookup_from(&[
        ("AUTH_ENV", "prod"),
        ("AUTH_DATABASE_URL", "postgres://a/b"),
    ]);
    let config = ServiceConfig::from_env_with("AUTH", "auth-service", 8080, &lookup).unwrap();
    assert!(config.is_production());

    let lookup = lookup_from(&[("AUTH_ENV", "dev"), ("AUTH_DATABASE_URL", "postgres://a/b")]);
    let config = ServiceConfig::from_env_with("AUTH", "auth-service", 8080, &lookup).unwrap();
    assert!(!config.is_production());
}

#[test]
fn require_redis_url_without_a_prefix_names_the_bare_variable() {
    let mut values = values();
    values.redis_url = None;
    let config = ServiceConfig::from_values(values);

    let error = config
        .require_redis_url("rate limiter")
        .expect_err("no redis url");

    let message = error.to_string();
    assert!(message.contains("rate limiter"), "{message}");
    assert!(
        message.contains("requires REDIS_URL to be configured"),
        "{message}"
    );
}
