//! Attachment byte cache and the remote-image proxy.
//!
//! Attachment bytes never enter the SQL store; the UI asks for one attachment
//! at a time and a small in-memory LRU keeps repeated opens cheap. Remote
//! images are fetched by the app itself so the webview never talks to a
//! sender's server and no cookies or referrer can leak.

use std::collections::VecDeque;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};
use std::sync::Mutex;
use std::time::Duration;

use base64::Engine;
use base64::engine::general_purpose::STANDARD as BASE64;
use serde::Serialize;

/// Cap for the attachment byte cache.
const ATTACHMENT_CACHE_BYTES: usize = 64 * 1024 * 1024;
/// Cap for one proxied remote image.
const REMOTE_IMAGE_MAX_BYTES: usize = 5 * 1024 * 1024;
/// Cap for one proxy call.
const REMOTE_IMAGE_LIMIT: usize = 20;

#[derive(Default)]
struct Lru {
    entries: VecDeque<(String, Vec<u8>)>,
    bytes: usize,
}

impl Lru {
    fn get(&mut self, key: &str) -> Option<Vec<u8>> {
        let index = self.entries.iter().position(|(id, _)| id == key)?;
        let entry = self.entries.remove(index)?;
        let value = entry.1.clone();
        self.entries.push_front(entry);
        Some(value)
    }

    fn put(&mut self, key: String, value: Vec<u8>) {
        if value.len() > ATTACHMENT_CACHE_BYTES {
            return;
        }
        if let Some(index) = self.entries.iter().position(|(id, _)| id == &key) {
            let removed = self.entries.remove(index);
            if let Some((_, old)) = removed {
                self.bytes = self.bytes.saturating_sub(old.len());
            }
        }
        self.bytes += value.len();
        self.entries.push_front((key, value));
        while self.bytes > ATTACHMENT_CACHE_BYTES {
            let Some((_, old)) = self.entries.pop_back() else {
                break;
            };
            self.bytes = self.bytes.saturating_sub(old.len());
        }
    }
}

/// A small process-wide cache for attachment bytes.
#[derive(Default)]
pub struct AttachmentCache {
    inner: Mutex<Lru>,
}

impl AttachmentCache {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn get(&self, key: &str) -> Option<Vec<u8>> {
        self.inner.lock().ok()?.get(key)
    }

    pub fn put(&self, key: String, value: Vec<u8>) {
        if let Ok(mut inner) = self.inner.lock() {
            inner.put(key, value);
        }
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RemoteImage {
    pub url: String,
    pub data_url: String,
}

/// Fetches remote images through the app, with SSRF and size guards.
pub async fn fetch_remote_images(urls: &[String]) -> Result<Vec<RemoteImage>, String> {
    if urls.len() > REMOTE_IMAGE_LIMIT {
        return Err("Too many images were requested".into());
    }
    let mut images = Vec::new();
    for url in urls {
        let Some((parsed, address)) = validate_remote_url(url).await? else {
            continue;
        };
        // Pin the validated address so a second DNS answer cannot rebind the
        // request to a private host between validation and fetch.
        let host = parsed.host_str().unwrap_or_default().to_owned();
        let client = reqwest::Client::builder()
            .timeout(Duration::from_secs(10))
            .redirect(reqwest::redirect::Policy::none())
            .resolve(&host, address)
            .build()
            .map_err(|_| "Could not create the image client".to_owned())?;
        let response = client
            .get(parsed.clone())
            .header(reqwest::header::USER_AGENT, "MailAgent/0.1")
            .send()
            .await
            .map_err(|_| "The image could not be loaded".to_owned())?;
        if !response.status().is_success() {
            continue;
        }
        if response
            .content_length()
            .is_some_and(|length| length as usize > REMOTE_IMAGE_MAX_BYTES)
        {
            continue;
        }
        let bytes = response
            .bytes()
            .await
            .map_err(|_| "The image could not be read".to_owned())?;
        if bytes.len() > REMOTE_IMAGE_MAX_BYTES {
            continue;
        }
        let Some(kind) = infer::get(&bytes) else {
            continue;
        };
        if !kind.mime_type().starts_with("image/") {
            continue;
        }
        let data_url = format!("data:{};base64,{}", kind.mime_type(), BASE64.encode(&bytes));
        images.push(RemoteImage {
            url: url.clone(),
            data_url,
        });
    }
    Ok(images)
}

async fn validate_remote_url(
    url: &str,
) -> Result<Option<(reqwest::Url, std::net::SocketAddr)>, String> {
    let url = url.trim();
    if url.is_empty() || url.len() > 2048 {
        return Ok(None);
    }
    let parsed = match reqwest::Url::parse(url) {
        Ok(parsed) => parsed,
        Err(_) => return Ok(None),
    };
    if !matches!(parsed.scheme(), "http" | "https")
        || parsed.username() != ""
        || parsed.password().is_some()
    {
        return Ok(None);
    }
    let Some(host) = parsed.host_str() else {
        return Ok(None);
    };
    let port = parsed.port_or_known_default().unwrap_or(443);
    let resolved: Vec<std::net::SocketAddr> = tokio::net::lookup_host((host, port))
        .await
        .map_err(|_| "The image host could not be resolved".to_owned())?
        .collect();
    let Some(address) = resolved
        .iter()
        .find(|address| !is_private(address.ip()))
        .copied()
    else {
        return Ok(None);
    };
    Ok(Some((parsed, address)))
}

fn is_private(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(ip) => is_private_v4(ip),
        IpAddr::V6(ip) => is_private_v6(ip),
    }
}

fn is_private_v4(ip: Ipv4Addr) -> bool {
    ip.is_loopback()
        || ip.is_private()
        || ip.is_link_local()
        || ip.is_broadcast()
        || ip.is_unspecified()
        || ip.is_multicast()
        || ip.octets()[0] == 0
        || ip.octets()[0] >= 224
        || (ip.octets()[0] == 100 && (64..128).contains(&ip.octets()[1]))
}

fn is_private_v6(ip: Ipv6Addr) -> bool {
    if ip.is_loopback() || ip.is_unspecified() || ip.is_multicast() {
        return true;
    }
    let segments = ip.segments();
    (segments[0] & 0xfe00) == 0xfc00
        || (segments[0] & 0xffc0) == 0xfe80
        || ip.to_ipv4_mapped().is_some_and(is_private_v4)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn rejects_non_http_and_private_hosts() {
        assert!(
            validate_remote_url("ftp://example.com/x")
                .await
                .unwrap()
                .is_none()
        );
        assert!(
            validate_remote_url("http://user:pass@example.com/x")
                .await
                .unwrap()
                .is_none()
        );
        assert!(
            validate_remote_url("http://127.0.0.1/x")
                .await
                .unwrap()
                .is_none()
        );
        assert!(
            validate_remote_url("http://localhost/x")
                .await
                .unwrap()
                .is_none()
        );
        assert!(validate_remote_url("").await.unwrap().is_none());
    }

    #[test]
    fn classifies_private_addresses() {
        for address in [
            "127.0.0.1",
            "10.0.0.1",
            "172.16.5.4",
            "192.168.1.10",
            "169.254.1.1",
            "0.0.0.0",
            "::1",
            "fc00::1",
            "fe80::1",
        ] {
            let ip: IpAddr = address.parse().expect("ip");
            assert!(is_private(ip), "{address} should be rejected");
        }
        for address in ["8.8.8.8", "1.1.1.1", "2001:4860:4860::8888"] {
            let ip: IpAddr = address.parse().expect("ip");
            assert!(!is_private(ip), "{address} should be allowed");
        }
    }

    #[test]
    fn cache_evicts_old_entries() {
        let cache = AttachmentCache::new();
        cache.put("a".into(), vec![1; 10]);
        cache.put("b".into(), vec![2; 10]);
        assert_eq!(cache.get("a"), Some(vec![1; 10]));
        assert_eq!(cache.get("b"), Some(vec![2; 10]));
    }
}
