//! A tiny S3 look-alike on 127.0.0.1, so nothing here ever contacts Backblaze.

use lc_backup::sigv4::sha256_hex;
use std::collections::BTreeMap;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::{Arc, Mutex};

#[derive(Default)]
struct Inner {
    objects: BTreeMap<String, (Vec<u8>, String)>,
    puts: usize,
    fail_after: Option<usize>,
    signed_ok: bool,
    hash_ok: bool,
    requests: usize,
}

pub struct Mock {
    addr: String,
    inner: Arc<Mutex<Inner>>,
}

impl Mock {
    pub fn start() -> std::io::Result<Mock> {
        let listener = TcpListener::bind("127.0.0.1:0")?;
        let addr = listener.local_addr()?.to_string();
        let inner = Arc::new(Mutex::new(Inner { signed_ok: true, hash_ok: true, ..Inner::default() }));
        let shared = inner.clone();
        std::thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                let shared = shared.clone();
                std::thread::spawn(move || serve(stream, shared));
            }
        });
        Ok(Mock { addr, inner })
    }
    pub fn endpoint(&self) -> String {
        format!("http://{}", self.addr)
    }
    fn lock(&self) -> std::sync::MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(|p| p.into_inner())
    }
    pub fn has(&self, key: &str) -> bool {
        self.lock().objects.contains_key(key)
    }
    pub fn puts(&self) -> usize {
        self.lock().puts
    }
    pub fn fail_puts_after(&self, n: usize) {
        let mut g = self.lock();
        g.puts = 0;
        g.fail_after = Some(n);
    }
    pub fn corrupt(&self, key: &str) {
        if let Some((body, _)) = self.lock().objects.get_mut(key)
            && let Some(b) = body.first_mut()
        {
            *b ^= 0xff;
        }
    }
    pub fn all_requests_signed(&self) -> bool {
        let g = self.lock();
        g.signed_ok && g.requests > 0
    }
    pub fn all_puts_hash_matches_body(&self) -> bool {
        let g = self.lock();
        g.hash_ok && g.puts > 0
    }
}

fn respond(s: &mut TcpStream, status: &str, headers: &[(String, String)], body: &[u8], head: bool) {
    let mut out = format!("HTTP/1.1 {status}\r\nContent-Length: {}\r\n", body.len());
    for (k, v) in headers {
        out.push_str(&format!("{k}: {v}\r\n"));
    }
    out.push_str("\r\n");
    let _ = s.write_all(out.as_bytes());
    if !head {
        let _ = s.write_all(body);
    }
}

fn serve(stream: TcpStream, shared: Arc<Mutex<Inner>>) {
    let Ok(mut writer) = stream.try_clone() else { return };
    let mut reader = BufReader::new(stream);
    loop {
        let mut line = String::new();
        if reader.read_line(&mut line).unwrap_or(0) == 0 {
            return;
        }
        let mut parts = line.split_whitespace();
        let (Some(method), Some(target)) = (parts.next(), parts.next()) else { return };
        let (method, target) = (method.to_string(), target.to_string());
        let mut headers: BTreeMap<String, String> = BTreeMap::new();
        loop {
            let mut h = String::new();
            if reader.read_line(&mut h).unwrap_or(0) == 0 {
                return;
            }
            let h = h.trim_end();
            if h.is_empty() {
                break;
            }
            if let Some((k, v)) = h.split_once(':') {
                headers.insert(k.to_ascii_lowercase(), v.trim().to_string());
            }
        }
        let len: usize = headers.get("content-length").and_then(|v| v.parse().ok()).unwrap_or(0);
        let mut body = vec![0u8; len];
        if reader.read_exact(&mut body).is_err() {
            return;
        }
        let (path, query) = target.split_once('?').unwrap_or((target.as_str(), ""));
        let path = decode(path);
        let key = path.trim_start_matches('/').strip_prefix("test-bucket/").unwrap_or("").to_string();

        let mut g = shared.lock().unwrap_or_else(|p| p.into_inner());
        g.requests += 1;
        let auth = headers.get("authorization").cloned().unwrap_or_default();
        if !(auth.starts_with("AWS4-HMAC-SHA256 Credential=TESTKEYID/") && auth.contains("/us-west-004/s3/aws4_request")) {
            g.signed_ok = false;
        }
        match method.as_str() {
            "PUT" => {
                g.puts += 1;
                if let Some(n) = g.fail_after
                    && g.puts > n
                {
                    drop(g);
                    respond(&mut writer, "500 Internal Server Error", &[], b"", false);
                    continue;
                }
                let claimed = headers.get("x-amz-content-sha256").cloned().unwrap_or_default();
                let actual = sha256_hex(&body);
                if claimed != actual {
                    g.hash_ok = false;
                    drop(g);
                    respond(&mut writer, "400 Bad Request", &[], b"BadDigest", false);
                    continue;
                }
                let meta = headers.get("x-amz-meta-sha256").cloned().unwrap_or_default();
                g.objects.insert(key, (body, meta));
                drop(g);
                respond(&mut writer, "200 OK", &[], b"", false);
            }
            "HEAD" | "GET" if key.is_empty() => {
                let prefix = query.split('&').find_map(|kv| kv.strip_prefix("prefix=")).map(decode).unwrap_or_default();
                let mut xml = String::from("<ListBucketResult><IsTruncated>false</IsTruncated>");
                for (k, (b, _)) in g.objects.iter().filter(|(k, _)| k.starts_with(&prefix)) {
                    xml.push_str(&format!("<Contents><Key>{k}</Key><Size>{}</Size></Contents>", b.len()));
                }
                xml.push_str("</ListBucketResult>");
                drop(g);
                respond(&mut writer, "200 OK", &[], xml.as_bytes(), false);
            }
            "HEAD" | "GET" => {
                let found = g.objects.get(&key).cloned();
                drop(g);
                match found {
                    Some((b, meta)) => {
                        let h = vec![("x-amz-meta-sha256".to_string(), meta)];
                        respond(&mut writer, "200 OK", &h, &b, method == "HEAD");
                    }
                    None => respond(&mut writer, "404 Not Found", &[], b"", method == "HEAD"),
                }
            }
            _ => {
                drop(g);
                respond(&mut writer, "405 Method Not Allowed", &[], b"", false);
            }
        }
    }
}

fn decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%'
            && i + 2 < b.len()
            && let Some(v) = std::str::from_utf8(&b[i + 1..i + 3]).ok().and_then(|h| u8::from_str_radix(h, 16).ok())
        {
            out.push(v);
            i += 3;
            continue;
        }
        out.push(b[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}
