//! Opt-in smoke test of the production EWS client. Never runs in CI by default.

use std::time::Duration;

use mail_agent_ews::{Auth, EwsClient, EwsClientConfig, FolderRef, MailError, ProxyMode};
use url::Url;

#[tokio::test]
#[ignore = "requires an authorized live Exchange mailbox; only GetFolder is called"]
async fn live_inbox_get_folder() {
    let endpoint = std::env::var("EWS_SERVER").expect("set EWS_SERVER to the HTTPS EWS URL");
    let url = Url::parse(&endpoint).expect("invalid EWS endpoint");
    assert!(
        url.scheme() == "https"
            && url.host().is_some()
            && url.username().is_empty()
            && url.password().is_none()
            && url.query().is_none()
            && url.fragment().is_none()
            && url.path().eq_ignore_ascii_case("/EWS/Exchange.asmx"),
        "use a full HTTPS EWS endpoint without embedded credentials"
    );
    let username = std::env::var("EWS_USERNAME").expect("set EWS_USERNAME");
    let password = std::env::var("EWS_PASSWORD").expect("set EWS_PASSWORD securely");
    let mut config = EwsClientConfig::new(url, Auth::ntlm(username, password));
    config.connect_timeout = Duration::from_secs(8);
    config.request_timeout = Duration::from_secs(15);
    if std::env::var_os("EWS_NO_PROXY").is_some() {
        config.proxy = ProxyMode::None;
    }
    let mut client = EwsClient::new(config).unwrap_or_else(|_| panic!("EWS client setup failed"));
    if let Err(error) = client.get_folder(FolderRef::distinguished("inbox")).await {
        match error {
            MailError::HttpStatus { status, .. } => panic!("Inbox GetFolder failed: HTTP {status}"),
            MailError::Ews { .. } => panic!("Inbox GetFolder failed: Exchange SOAP error"),
            MailError::Transport(_) => panic!("Inbox GetFolder failed: transport error"),
            _ => panic!("Inbox GetFolder failed: invalid response or authentication setup"),
        }
    }
}
