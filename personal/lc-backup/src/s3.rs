//! A small S3 client: put, head, get and list, path-style, signed with SigV4.

use crate::error::{Error, Result, err};
use crate::keystore::Credentials;
use crate::sigv4::{SignInput, authorization, sha256_hex, uri_encode};
use std::io::Read;

pub struct S3 {
    agent: ureq::Agent,
    /// e.g. `https://s3.us-west-004.backblazeb2.com` (no trailing slash)
    endpoint: String,
    host: String,
    region: String,
    bucket: String,
    creds: Credentials,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Remote {
    pub key: String,
    pub size: u64,
}

pub struct Head {
    pub size: u64,
    pub sha256: Option<String>,
}

fn amz_now() -> String {
    chrono::Utc::now().format("%Y%m%dT%H%M%SZ").to_string()
}

impl S3 {
    pub fn new(endpoint: &str, region: &str, bucket: &str, creds: Credentials) -> Result<S3> {
        let endpoint = endpoint.trim_end_matches('/').to_string();
        let host = endpoint
            .split_once("://")
            .map(|(_, h)| h)
            .ok_or_else(|| Error("endpoint must start with https:// (or http:// for a test)".into()))?
            .to_string();
        let config = ureq::Agent::config_builder().http_status_as_error(false).build();
        Ok(S3 { agent: ureq::Agent::new_with_config(config), endpoint, host, region: region.to_string(), bucket: bucket.to_string(), creds })
    }

    fn path(&self, key: &str) -> String {
        if key.is_empty() { format!("/{}", self.bucket) } else { format!("/{}/{key}", self.bucket) }
    }

    /// Signed headers for one request: (name, value) pairs ready to send.
    fn signed(&self, method: &str, path: &str, query: &[(&str, &str)], payload_hash: &str, meta_sha: Option<&str>) -> Vec<(String, String)> {
        let date = amz_now();
        let mut headers: Vec<(&str, &str)> = vec![("host", &self.host), ("x-amz-content-sha256", payload_hash), ("x-amz-date", &date)];
        if let Some(s) = meta_sha {
            headers.push(("x-amz-meta-sha256", s));
        }
        let auth = authorization(&SignInput {
            method,
            path,
            query,
            headers: &headers,
            payload_hash,
            region: &self.region,
            access_key: &self.creds.key_id,
            secret_key: &self.creds.secret,
            amz_date: &date,
        });
        let mut out: Vec<(String, String)> = headers.iter().filter(|(k, _)| *k != "host").map(|(k, v)| (k.to_string(), v.to_string())).collect();
        out.push(("authorization".into(), auth));
        out
    }

    fn url(&self, path: &str, query: &[(&str, &str)]) -> String {
        let mut url = format!("{}{}", self.endpoint, uri_encode(path, true));
        if !query.is_empty() {
            let q: Vec<String> = query.iter().map(|(k, v)| format!("{}={}", uri_encode(k, false), uri_encode(v, false))).collect();
            url.push('?');
            url.push_str(&q.join("&"));
        }
        url
    }

    /// Upload `body` under `key`. `sha256` is its SHA-256; the server rejects the upload if it differs.
    pub fn put(&self, key: &str, body: &[u8], sha256: &str) -> Result<()> {
        let path = self.path(key);
        let mut req = self.agent.put(&self.url(&path, &[]));
        for (k, v) in self.signed("PUT", &path, &[], sha256, Some(sha256)) {
            req = req.header(&k, &v);
        }
        let resp = req.send(body).map_err(|e| Error(format!("upload of {key} failed: {e}")))?;
        if resp.status().is_success() { Ok(()) } else { err(format!("upload of {key} refused: HTTP {}", resp.status().as_u16())) }
    }

    pub fn head(&self, key: &str) -> Result<Option<Head>> {
        let path = self.path(key);
        let empty = sha256_hex(b"");
        let mut req = self.agent.head(&self.url(&path, &[]));
        for (k, v) in self.signed("HEAD", &path, &[], &empty, None) {
            req = req.header(&k, &v);
        }
        let resp = req.call().map_err(|e| Error(format!("check of {key} failed: {e}")))?;
        let status = resp.status().as_u16();
        if status == 404 {
            return Ok(None);
        }
        if !(200..300).contains(&status) {
            return err(format!("check of {key} refused: HTTP {status}"));
        }
        let size = resp.headers().get("content-length").and_then(|v| v.to_str().ok()).and_then(|v| v.parse().ok()).unwrap_or(0);
        let sha256 = resp.headers().get("x-amz-meta-sha256").and_then(|v| v.to_str().ok()).map(str::to_string);
        Ok(Some(Head { size, sha256 }))
    }

    /// Download `key` into `out`. Returns the number of bytes written.
    pub fn get_into(&self, key: &str, out: &mut dyn std::io::Write) -> Result<(u64, Option<String>)> {
        let path = self.path(key);
        let empty = sha256_hex(b"");
        let mut req = self.agent.get(&self.url(&path, &[]));
        for (k, v) in self.signed("GET", &path, &[], &empty, None) {
            req = req.header(&k, &v);
        }
        let mut resp = req.call().map_err(|e| Error(format!("download of {key} failed: {e}")))?;
        let status = resp.status().as_u16();
        if !(200..300).contains(&status) {
            return err(format!("download of {key} refused: HTTP {status}"));
        }
        let sha = resp.headers().get("x-amz-meta-sha256").and_then(|v| v.to_str().ok()).map(str::to_string);
        let mut reader = resp.body_mut().as_reader();
        let n = std::io::copy(&mut reader, out)?;
        Ok((n, sha))
    }

    /// Every object under `prefix`.
    pub fn list(&self, prefix: &str) -> Result<Vec<Remote>> {
        let path = self.path("");
        let empty = sha256_hex(b"");
        let mut token: Option<String> = None;
        let mut all = Vec::new();
        loop {
            let mut query: Vec<(&str, &str)> = vec![("list-type", "2"), ("prefix", prefix)];
            if let Some(t) = token.as_deref() {
                query.push(("continuation-token", t));
            }
            let mut req = self.agent.get(&self.url(&path, &query));
            for (k, v) in self.signed("GET", &path, &query, &empty, None) {
                req = req.header(&k, &v);
            }
            let mut resp = req.call().map_err(|e| Error(format!("listing failed: {e}")))?;
            let status = resp.status().as_u16();
            let mut text = String::new();
            resp.body_mut().as_reader().read_to_string(&mut text)?;
            if !(200..300).contains(&status) {
                return err(format!("listing refused: HTTP {status}"));
            }
            all.extend(parse_list(&text));
            if tag(&text, "IsTruncated").as_deref() == Some("true") {
                token = tag(&text, "NextContinuationToken");
                if token.is_none() {
                    return err("listing was cut off without a continuation token");
                }
            } else {
                return Ok(all);
            }
        }
    }
}

fn unescape(s: &str) -> String {
    s.replace("&lt;", "<").replace("&gt;", ">").replace("&quot;", "\"").replace("&apos;", "'").replace("&amp;", "&")
}

fn tag(xml: &str, name: &str) -> Option<String> {
    let open = format!("<{name}>");
    let start = xml.find(&open)? + open.len();
    let end = xml[start..].find(&format!("</{name}>"))? + start;
    Some(unescape(&xml[start..end]))
}

pub fn parse_list(xml: &str) -> Vec<Remote> {
    let mut out = Vec::new();
    let mut rest = xml;
    while let Some(i) = rest.find("<Contents>") {
        let after = &rest[i..];
        let end = after.find("</Contents>").unwrap_or(after.len());
        let block = &after[..end];
        if let (Some(key), Some(size)) = (tag(block, "Key"), tag(block, "Size").and_then(|s| s.parse().ok())) {
            out.push(Remote { key, size });
        }
        rest = &after[end..];
    }
    out
}
