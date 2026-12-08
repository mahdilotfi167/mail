//! The R1 diagnostic itself: one `GetFolder`, then N `FindItem` calls.
//!
//! Every result is expressed as counters and response classes. No mail body,
//! recipient, attachment, folder name, or credential is put in the report.

use std::collections::BTreeMap;
use std::time::Instant;

use serde::Serialize;
use tokio::time::sleep;

use crate::auth::Credentials;
use crate::config::RunConfig;
use crate::ews::DEFAULT_SERVER_VERSION;
use crate::transport::{EwsClient, ProxyMode, Stats, TransportConfig, TransportError};

#[derive(Debug, Serialize)]
pub struct Report {
    pub spike: &'static str,
    pub version: &'static str,
    pub target: String,
    pub user: String,
    pub proxy: String,
    pub request_version: String,
    pub tls: &'static str,
    pub read_only: bool,
    pub executed: bool,
    pub passed: Option<bool>,
    pub pool_settle_ms: u64,
    pub duration_ms: u64,
    pub operations: OperationReport,
    pub auth: AuthReport,
    pub http_statuses: BTreeMap<u16, u64>,
    pub server_version: Option<String>,
    pub checks: Checks,
    pub error: Option<Issue>,
}

#[derive(Debug, Default, Serialize)]
pub struct OperationReport {
    pub requested_find_items: u32,
    pub get_folder_ok: bool,
    pub find_item_ok: u32,
    pub find_item_failed: u32,
    pub items_seen: u64,
}

#[derive(Debug, Default, Serialize)]
pub struct AuthReport {
    pub connections_opened: u64,
    pub ntlm_handshakes: u64,
    pub probes: u64,
    pub reauths: u64,
    pub one_handshake_per_connection: bool,
    pub connection_reused: bool,
}

#[derive(Debug, Default, Serialize)]
pub struct Checks {
    pub get_folder_ok: bool,
    pub find_items_ok: bool,
    pub all_operations_ok: bool,
    pub one_handshake_per_connection: bool,
    pub connection_reused: bool,
    pub pass: bool,
    /// The stricter, preferred outcome: one connection for the whole run.
    pub strict_reuse_pass: bool,
}

#[derive(Debug, Serialize)]
pub struct Issue {
    pub kind: &'static str,
    pub message: String,
}

pub fn plan(config: &RunConfig) -> Report {
    Report {
        spike: "R1",
        version: env!("CARGO_PKG_VERSION"),
        target: config.url.to_string(),
        user: config.user.clone(),
        proxy: proxy_label(&config.proxy),
        request_version: config.exchange_version.clone(),
        tls: tls_label(config),
        read_only: true,
        executed: false,
        passed: None,
        pool_settle_ms: crate::transport::POOL_SETTLE_MS,
        duration_ms: 0,
        operations: OperationReport {
            requested_find_items: config.requests,
            ..OperationReport::default()
        },
        auth: AuthReport::default(),
        http_statuses: BTreeMap::new(),
        server_version: None,
        checks: Checks::default(),
        error: None,
    }
}

pub async fn run(config: RunConfig) -> Report {
    let started = Instant::now();
    let host = config
        .url
        .host_str()
        .expect("RunConfig validates a host")
        .to_owned();

    let mut report = Report {
        spike: "R1",
        version: env!("CARGO_PKG_VERSION"),
        target: config.url.to_string(),
        user: config.user.clone(),
        proxy: proxy_label(&config.proxy),
        request_version: config.exchange_version.clone(),
        tls: tls_label(&config),
        read_only: true,
        executed: true,
        passed: Some(false),
        pool_settle_ms: crate::transport::POOL_SETTLE_MS,
        duration_ms: 0,
        operations: OperationReport {
            requested_find_items: config.requests,
            ..OperationReport::default()
        },
        auth: AuthReport::default(),
        http_statuses: BTreeMap::new(),
        server_version: None,
        checks: Checks::default(),
        error: None,
    };

    let credentials = match Credentials::new(&config.user, config.password.to_string(), &host) {
        Ok(credentials) => credentials,
        Err(error) => {
            report.error = Some(Issue {
                kind: "configuration",
                message: error.to_string(),
            });
            report.duration_ms = started.elapsed().as_millis() as u64;
            return report;
        }
    };

    let transport = TransportConfig {
        url: config.url.clone(),
        proxy: config.proxy.clone(),
        ca_file: config.ca_file.clone(),
        connect_timeout: config.connect_timeout,
        request_timeout: config.timeout,
        exchange_version: config.exchange_version.clone(),
    };

    let mut client = match EwsClient::new(credentials, &transport) {
        Ok(client) => client,
        Err(error) => {
            report.error = Some(issue_from_transport(&error));
            report.duration_ms = started.elapsed().as_millis() as u64;
            return report;
        }
    };
    let stats = client.stats();

    match client.get_folder().await {
        Ok(response) => {
            report.operations.get_folder_ok = true;
            report.server_version = response.server_version;
        }
        Err(error) => {
            report.error = Some(issue_from_transport(&error));
            finish(&mut report, &stats, started);
            return report;
        }
    }

    for index in 0..config.requests {
        if index > 0 && !config.delay.is_zero() {
            sleep(config.delay).await;
        }
        match client.find_item(0).await {
            Ok(response) => {
                report.operations.find_item_ok += 1;
                report.operations.items_seen = report
                    .operations
                    .items_seen
                    .saturating_add(u64::from(response.total_items_in_view.unwrap_or(0)));
            }
            Err(error) => {
                report.operations.find_item_failed += 1;
                report.error = Some(issue_from_transport(&error));
                break;
            }
        }
    }

    finish(&mut report, &stats, started);
    report
}

fn finish(report: &mut Report, stats: &Stats, started: Instant) {
    let connections = stats.connections();
    let handshakes = stats.handshakes();
    let all_operations_ok = report.operations.get_folder_ok
        && report.operations.find_item_failed == 0
        && report.operations.find_item_ok == report.operations.requested_find_items;
    let one_handshake_per_connection = handshakes > 0 && handshakes == connections;
    let connection_reused = connections == 1 && handshakes == 1;

    report.auth = AuthReport {
        connections_opened: connections,
        ntlm_handshakes: handshakes,
        probes: stats.probes(),
        reauths: stats.reauths(),
        one_handshake_per_connection,
        connection_reused,
    };
    report.http_statuses = stats.statuses_snapshot();
    let pass = all_operations_ok && one_handshake_per_connection;
    report.checks = Checks {
        get_folder_ok: report.operations.get_folder_ok,
        find_items_ok: report.operations.find_item_ok == report.operations.requested_find_items,
        all_operations_ok,
        one_handshake_per_connection,
        connection_reused,
        pass,
        strict_reuse_pass: pass && connection_reused,
    };
    report.passed = Some(pass);
    report.duration_ms = started.elapsed().as_millis() as u64;
}

fn issue_from_transport(error: &TransportError) -> Issue {
    Issue {
        kind: error.kind(),
        message: truncate(error.to_string(), 500),
    }
}

fn truncate(mut value: String, max: usize) -> String {
    if value.len() > max {
        value.truncate(max);
        value.push('…');
    }
    value
}

fn proxy_label(proxy: &ProxyMode) -> String {
    match proxy {
        ProxyMode::System => "system".to_owned(),
        ProxyMode::None => "none".to_owned(),
        ProxyMode::Explicit(value) => {
            let label = redact(value);
            format!("explicit:{label}")
        }
    }
}

fn redact(value: &str) -> String {
    match url::Url::parse(value) {
        Ok(mut url) => {
            if !url.username().is_empty() || url.password().is_some() {
                let _ = url.set_username("redacted");
                let _ = url.set_password(Some("redacted"));
            }
            url.to_string()
        }
        Err(_) => "<unparseable>".to_owned(),
    }
}

fn tls_label(config: &RunConfig) -> &'static str {
    if config.url.scheme() == "https" {
        if config.ca_file.is_some() {
            "rustls + OS roots + extra CA"
        } else {
            "rustls + OS roots"
        }
    } else {
        "plain HTTP (local test only)"
    }
}

/// The default server version used by request envelopes. Kept public so a
/// future run can report it in the same place.
pub fn request_version() -> &'static str {
    DEFAULT_SERVER_VERSION
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Cli;

    #[test]
    fn plan_report_has_no_network_results() {
        let cli = Cli {
            user: Some("DOMAIN\\alice".to_owned()),
            ..Cli::default()
        };
        let config = cli.into_run_config_with_env(|_| None).unwrap();
        let report = plan(&config);
        assert!(!report.executed);
        assert_eq!(report.passed, None);
        assert_eq!(report.operations.requested_find_items, 20);
        assert!(report.read_only);
        assert!(report.proxy == "system");
    }

    #[test]
    fn pass_requires_one_handshake_per_connection() {
        let stats = Stats::default();
        stats
            .connections_opened
            .store(2, std::sync::atomic::Ordering::SeqCst);
        stats
            .handshakes
            .store(2, std::sync::atomic::Ordering::SeqCst);
        let mut report = Report {
            spike: "R1",
            version: "test",
            target: "https://example/EWS/Exchange.asmx".to_owned(),
            user: "u".to_owned(),
            proxy: "none".to_owned(),
            request_version: "Exchange2016".to_owned(),
            tls: "test",
            read_only: true,
            executed: true,
            passed: Some(false),
            pool_settle_ms: crate::transport::POOL_SETTLE_MS,
            duration_ms: 0,
            operations: OperationReport {
                requested_find_items: 2,
                get_folder_ok: true,
                find_item_ok: 2,
                find_item_failed: 0,
                items_seen: 6,
            },
            auth: AuthReport::default(),
            http_statuses: BTreeMap::new(),
            server_version: None,
            checks: Checks::default(),
            error: None,
        };
        finish(&mut report, &stats, Instant::now());
        assert!(report.checks.all_operations_ok);
        assert!(report.checks.one_handshake_per_connection);
        assert!(!report.checks.connection_reused);
        assert_eq!(report.passed, Some(true));
        assert!(!report.checks.strict_reuse_pass);
    }

    #[test]
    fn strict_reuse_pass_needs_one_connection() {
        let stats = Stats::default();
        stats
            .connections_opened
            .store(1, std::sync::atomic::Ordering::SeqCst);
        stats
            .handshakes
            .store(1, std::sync::atomic::Ordering::SeqCst);
        let mut report = Report {
            spike: "R1",
            version: "test",
            target: "https://example/EWS/Exchange.asmx".to_owned(),
            user: "u".to_owned(),
            proxy: "none".to_owned(),
            request_version: "Exchange2016".to_owned(),
            tls: "test",
            read_only: true,
            executed: true,
            passed: Some(false),
            pool_settle_ms: crate::transport::POOL_SETTLE_MS,
            duration_ms: 0,
            operations: OperationReport {
                requested_find_items: 1,
                get_folder_ok: true,
                find_item_ok: 1,
                find_item_failed: 0,
                items_seen: 3,
            },
            auth: AuthReport::default(),
            http_statuses: BTreeMap::new(),
            server_version: None,
            checks: Checks::default(),
            error: None,
        };
        finish(&mut report, &stats, Instant::now());
        assert_eq!(report.passed, Some(true));
        assert!(report.checks.strict_reuse_pass);
    }

    #[test]
    fn redacts_proxy_credentials() {
        let label = redact("http://alice:secret@proxy:8080");
        assert!(label.contains("redacted"));
        assert!(!label.contains("alice"));
        assert!(!label.contains("secret"));
    }
}
