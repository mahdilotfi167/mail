//! Command-line configuration. Parsing is hand-written so the binary has no
//! argument-parsing dependency and the safety checks are easy to audit.

use std::path::PathBuf;
use std::time::Duration;

use thiserror::Error;
use url::Url;
use zeroize::Zeroizing;

use crate::transport::ProxyMode;

pub const PASSWORD_ENV: &str = "SPIKE_NTLM_PASSWORD";
pub const DEFAULT_URL: &str = "https://email.bluteam.ir/EWS/Exchange.asmx";
pub const DEFAULT_REQUESTS: u32 = 20;
pub const MAX_REQUESTS: u32 = 100;
pub const DEFAULT_EXCHANGE_VERSION: &str = "Exchange2016";

/// Parsed command line before credentials are resolved.
#[derive(Debug, Clone)]
pub struct Cli {
    pub url: String,
    pub user: Option<String>,
    pub requests: u32,
    pub proxy: ProxyMode,
    pub ca_file: Option<PathBuf>,
    pub timeout_secs: u64,
    pub connect_timeout_secs: u64,
    pub delay_ms: u64,
    pub exchange_version: String,
    pub execute: bool,
    pub allow_insecure_http: bool,
}

impl Default for Cli {
    fn default() -> Self {
        Self {
            url: DEFAULT_URL.to_owned(),
            user: None,
            requests: DEFAULT_REQUESTS,
            proxy: ProxyMode::System,
            ca_file: None,
            timeout_secs: 30,
            connect_timeout_secs: 10,
            delay_ms: 0,
            exchange_version: DEFAULT_EXCHANGE_VERSION.to_owned(),
            execute: false,
            allow_insecure_http: false,
        }
    }
}

/// A fully validated run, including the opt-in password.
pub struct RunConfig {
    pub url: Url,
    pub user: String,
    pub password: Zeroizing<String>,
    pub requests: u32,
    pub proxy: ProxyMode,
    pub ca_file: Option<PathBuf>,
    pub timeout: Duration,
    pub connect_timeout: Duration,
    pub delay: Duration,
    pub exchange_version: String,
    pub execute: bool,
}

impl std::fmt::Debug for RunConfig {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("RunConfig")
            .field("url", &self.url)
            .field("user", &self.user)
            .field("password", &"<redacted>")
            .field("requests", &self.requests)
            .field("proxy", &self.proxy)
            .field("ca_file", &self.ca_file)
            .field("timeout", &self.timeout)
            .field("connect_timeout", &self.connect_timeout)
            .field("delay", &self.delay)
            .field("exchange_version", &self.exchange_version)
            .field("execute", &self.execute)
            .finish()
    }
}

impl Cli {
    /// Resolve environment and safety checks.
    ///
    /// Nothing here opens a socket. The password is only read when `--execute`
    /// is present; in plan mode the diagnostic does not touch secrets.
    pub fn into_run_config(self) -> Result<RunConfig, ConfigError> {
        self.into_run_config_with_env(|key| std::env::var(key).ok())
    }

    /// Testable form of [`Self::into_run_config`] with an explicit environment.
    pub fn into_run_config_with_env(
        self,
        env: impl Fn(&str) -> Option<String>,
    ) -> Result<RunConfig, ConfigError> {
        let mut url = Url::parse(&self.url).map_err(|e| ConfigError::InvalidUrl(e.to_string()))?;
        if !url.username().is_empty() || url.password().is_some() {
            return Err(ConfigError::UrlCredentials);
        }
        if url.fragment().is_some() {
            return Err(ConfigError::InvalidUrl(
                "fragments are not allowed".to_owned(),
            ));
        }
        let is_http = url.scheme() == "http";
        if url.scheme() != "https" && !(is_http && self.allow_insecure_http) {
            return Err(ConfigError::InsecureScheme(url.scheme().to_owned()));
        }
        if url.host_str().is_none() {
            return Err(ConfigError::InvalidUrl("URL has no host".to_owned()));
        }
        url.set_fragment(None);

        if self.requests > MAX_REQUESTS {
            return Err(ConfigError::TooManyRequests(self.requests, MAX_REQUESTS));
        }
        if self.timeout_secs == 0 || self.connect_timeout_secs == 0 {
            return Err(ConfigError::InvalidTimeout);
        }
        if self.delay_ms > 60_000 {
            return Err(ConfigError::InvalidDelay);
        }

        let user = self
            .user
            .or_else(|| env("SPIKE_NTLM_USER"))
            .filter(|value| !value.trim().is_empty())
            .ok_or(ConfigError::MissingUser)?;

        let password = if self.execute {
            let value = env(PASSWORD_ENV).ok_or(ConfigError::MissingPassword(PASSWORD_ENV))?;
            if value.is_empty() {
                return Err(ConfigError::MissingPassword(PASSWORD_ENV));
            }
            Zeroizing::new(value)
        } else {
            Zeroizing::new(String::new())
        };

        Ok(RunConfig {
            url,
            user,
            password,
            requests: self.requests,
            proxy: self.proxy,
            ca_file: self.ca_file,
            timeout: Duration::from_secs(self.timeout_secs),
            connect_timeout: Duration::from_secs(self.connect_timeout_secs),
            delay: Duration::from_millis(self.delay_ms),
            exchange_version: self.exchange_version,
            execute: self.execute,
        })
    }
}

#[derive(Debug, Error)]
pub enum ConfigError {
    #[error("invalid URL: {0}")]
    InvalidUrl(String),
    #[error("the URL must not contain credentials")]
    UrlCredentials,
    #[error("refusing {0}: use https, or add --allow-insecure-http for a local test only")]
    InsecureScheme(String),
    #[error("--requests must be at most {1} (got {0})")]
    TooManyRequests(u32, u32),
    #[error("timeouts must be greater than zero")]
    InvalidTimeout,
    #[error("--delay-ms must be at most 60000")]
    InvalidDelay,
    #[error("missing --user (or SPIKE_NTLM_USER)")]
    MissingUser,
    #[error("missing {0}; provide it through the secret card, never on the command line")]
    MissingPassword(&'static str),
}

/// Parse process arguments. `Err(ParseOutcome::Help)` is not a failure; the
/// caller prints the text and exits successfully.
pub fn parse_args<I>(args: I) -> Result<Cli, ParseOutcome>
where
    I: IntoIterator<Item = String>,
{
    let mut cli = Cli::default();
    let mut args = args.into_iter();
    let _program = args.next();

    while let Some(arg) = args.next() {
        match arg.as_str() {
            "-h" | "--help" => return Err(ParseOutcome::Help),
            "-V" | "--version" => return Err(ParseOutcome::Version),
            "--execute" => cli.execute = true,
            "--allow-insecure-http" => cli.allow_insecure_http = true,
            "--no-proxy" => cli.proxy = ProxyMode::None,
            "--url" => cli.url = take_value(&mut args, "--url")?,
            "--user" => cli.user = Some(take_value(&mut args, "--user")?),
            "--requests" => {
                cli.requests = take_value(&mut args, "--requests")?
                    .parse()
                    .map_err(|_| ParseOutcome::Error("--requests must be an integer".to_owned()))?
            }
            "--proxy" => cli.proxy = ProxyMode::Explicit(take_value(&mut args, "--proxy")?),
            "--ca-file" => cli.ca_file = Some(PathBuf::from(take_value(&mut args, "--ca-file")?)),
            "--timeout-secs" => {
                cli.timeout_secs =
                    take_value(&mut args, "--timeout-secs")?
                        .parse()
                        .map_err(|_| {
                            ParseOutcome::Error("--timeout-secs must be an integer".to_owned())
                        })?
            }
            "--connect-timeout-secs" => {
                cli.connect_timeout_secs = take_value(&mut args, "--connect-timeout-secs")?
                    .parse()
                    .map_err(|_| {
                        ParseOutcome::Error("--connect-timeout-secs must be an integer".to_owned())
                    })?
            }
            "--delay-ms" => {
                cli.delay_ms = take_value(&mut args, "--delay-ms")?
                    .parse()
                    .map_err(|_| ParseOutcome::Error("--delay-ms must be an integer".to_owned()))?
            }
            "--exchange-version" => {
                cli.exchange_version = take_value(&mut args, "--exchange-version")?
            }
            other if other.starts_with("--") && other.contains('=') => {
                let (name, value) = other.split_once('=').expect("contains =");
                apply_equals(&mut cli, name, value.to_owned())?;
            }
            other => {
                return Err(ParseOutcome::Error(format!(
                    "unknown argument {other}; use --help"
                )));
            }
        }
    }

    Ok(cli)
}

fn apply_equals(cli: &mut Cli, name: &str, value: String) -> Result<(), ParseOutcome> {
    match name {
        "--url" => cli.url = value,
        "--user" => cli.user = Some(value),
        "--requests" => {
            cli.requests = value
                .parse()
                .map_err(|_| ParseOutcome::Error("--requests must be an integer".to_owned()))?
        }
        "--proxy" => cli.proxy = ProxyMode::Explicit(value),
        "--ca-file" => cli.ca_file = Some(PathBuf::from(value)),
        "--timeout-secs" => {
            cli.timeout_secs = value
                .parse()
                .map_err(|_| ParseOutcome::Error("--timeout-secs must be an integer".to_owned()))?
        }
        "--connect-timeout-secs" => {
            cli.connect_timeout_secs = value.parse().map_err(|_| {
                ParseOutcome::Error("--connect-timeout-secs must be an integer".to_owned())
            })?
        }
        "--delay-ms" => {
            cli.delay_ms = value
                .parse()
                .map_err(|_| ParseOutcome::Error("--delay-ms must be an integer".to_owned()))?
        }
        "--exchange-version" => cli.exchange_version = value,
        other => {
            return Err(ParseOutcome::Error(format!(
                "unknown argument {other}; use --help"
            )));
        }
    }
    Ok(())
}

fn take_value<I>(args: &mut I, name: &str) -> Result<String, ParseOutcome>
where
    I: Iterator<Item = String>,
{
    args.next()
        .filter(|value| !value.is_empty())
        .ok_or_else(|| ParseOutcome::Error(format!("{name} needs a value")))
}

#[derive(Debug)]
pub enum ParseOutcome {
    Help,
    Version,
    Error(String),
}

pub fn help_text() -> &'static str {
    r#"spike-ntlm - PLAN-platform R1 opt-in diagnostic

Read-only NTLM/EWS check. It performs GetFolder(inbox) and then N FindItem
calls over one HTTP/1.1 connection and reports NTLM handshakes, TCP
connections, HTTP statuses and EWS response classes. It never writes mail.

SAFETY
  * No network is used unless --execute is present.
  * The password is read only from SPIKE_NTLM_PASSWORD (never argv).
  * The default URL is the plan's target; https is required unless a local
    test passes --allow-insecure-http.
  * Redirects are never followed. Responses are capped at 4 MiB.

USAGE
  spike-ntlm --user 'DOMAIN\user' [OPTIONS]
  SPIKE_NTLM_PASSWORD='...' spike-ntlm --execute --user 'DOMAIN\user'

OPTIONS
  --url URL                   EWS endpoint (default: https://email.bluteam.ir/EWS/Exchange.asmx)
  --user USER                 DOMAIN\user or user@domain (or SPIKE_NTLM_USER)
  --requests N               FindItem calls after GetFolder (default 20, max 100)
  --proxy URL                 explicit proxy; adding this disables system proxy
  --no-proxy                  ignore system/environment proxy settings
  --ca-file PATH              additional PEM CA for an on-prem certificate
  --timeout-secs N            total request timeout (default 30)
  --connect-timeout-secs N    TCP/TLS connect timeout (default 10)
  --delay-ms N                delay between FindItem calls (default 0)
  --exchange-version VALUE    RequestServerVersion (default Exchange2016)
  --execute                   opt in to network traffic; requires the password env
  --allow-insecure-http       permit http (local test only, never for the target)
  -h, --help                  show this help
  -V, --version               show the version

SECRET CARD
  In OpenChamber use a secret.run card with:
    program: cargo
    args: run --release --manifest-path tools/spike-ntlm/Cargo.toml -- --execute --user 'DOMAIN\user'
    input: SPIKE_NTLM_PASSWORD
  The card keeps the password out of argv, shell history and this chat.

EXIT CODES
  0  diagnostic completed and the requested checks passed
  1  diagnostic ran but one or more checks failed
  2  configuration or safety error (including missing password)
"#
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(values: &[&str]) -> Vec<String> {
        std::iter::once("spike-ntlm")
            .chain(values.iter().copied())
            .map(str::to_owned)
            .collect()
    }

    #[test]
    fn defaults_are_safe_and_do_not_execute() {
        let cli = parse_args(args(&[])).unwrap();
        assert!(!cli.execute);
        assert_eq!(cli.requests, DEFAULT_REQUESTS);
        assert_eq!(cli.url, DEFAULT_URL);
    }

    #[test]
    fn execute_requires_user_and_password() {
        let cli = parse_args(args(&["--execute"])).unwrap();
        let err = cli
            .into_run_config_with_env(|_| None)
            .unwrap_err()
            .to_string();
        assert!(err.contains("--user"));

        let cli = parse_args(args(&["--execute", "--user", "DOMAIN\\alice"])).unwrap();
        let err = cli
            .into_run_config_with_env(|_| None)
            .unwrap_err()
            .to_string();
        assert!(err.contains(PASSWORD_ENV));
    }

    #[test]
    fn rejects_plain_http_by_default() {
        let cli = parse_args(args(&[
            "--user",
            "u",
            "--url",
            "http://localhost:8080/EWS/Exchange.asmx",
        ]))
        .unwrap();
        let err = cli
            .into_run_config_with_env(|_| None)
            .unwrap_err()
            .to_string();
        assert!(err.contains("refusing"));
    }

    #[test]
    fn explicit_proxy_and_equals_forms_parse() {
        let cli = parse_args(args(&[
            "--user=DOMAIN\\alice",
            "--proxy=http://127.0.0.1:3128",
            "--requests=3",
            "--no-proxy",
        ]))
        .unwrap();
        assert_eq!(cli.requests, 3);
        assert_eq!(cli.proxy, ProxyMode::None);
        assert_eq!(cli.user.as_deref(), Some("DOMAIN\\alice"));
    }

    #[test]
    fn plan_mode_does_not_read_password_env() {
        let cli = parse_args(args(&["--user", "DOMAIN\\alice"])).unwrap();
        let config = cli
            .into_run_config_with_env(|key| {
                assert_ne!(key, PASSWORD_ENV, "plan mode must not read the password");
                Some("ignored".to_owned())
            })
            .unwrap();
        assert!(!config.execute);
        assert!(config.password.is_empty());
    }
}
