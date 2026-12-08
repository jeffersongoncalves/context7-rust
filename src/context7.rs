//! Context7 API client and the stored API key.

use serde_json::{Map, Value};
use std::path::PathBuf;

const BASE_URL: &str = "https://context7.com/api/v2";

/// Message shown when a command needs an API key and none is saved.
pub const NOT_AUTHENTICATED: &str = "No Context7 API key found. Run \"context7 auth:save <api-key>\" first (get one at https://context7.com/dashboard).";

/// Home directory the way the PHP version resolved it: HOME, then USERPROFILE,
/// then HOMEDRIVE+HOMEPATH, then `~`.
fn home() -> String {
    let var = |k: &str| std::env::var(k).ok().filter(|v| !v.is_empty());
    var("HOME")
        .or_else(|| var("USERPROFILE"))
        .or_else(|| Some(format!("{}{}", var("HOMEDRIVE")?, var("HOMEPATH")?)))
        .unwrap_or_else(|| "~".into())
}

/// `~/.context7-cli/config.json`, the same file the PHP version wrote.
pub fn config_path() -> PathBuf {
    let sep = std::path::MAIN_SEPARATOR;
    PathBuf::from(format!("{}{sep}.context7-cli{sep}config.json", home()))
}

/// The saved API key; None when the file is missing, malformed or empty.
pub fn load_api_key() -> Option<String> {
    let data: Value = serde_json::from_str(&std::fs::read_to_string(config_path()).ok()?).ok()?;
    if !(data.is_object() || data.is_array()) {
        return None;
    }
    let key = data
        .get("api_key")
        .filter(|v| !v.is_null())
        .map(crate::text)
        .unwrap_or_default();
    (!key.is_empty()).then_some(key)
}

pub fn save_api_key(api_key: &str) -> std::io::Result<()> {
    let path = config_path();
    if let Some(dir) = path.parent().filter(|d| !d.is_dir()) {
        let mut builder = std::fs::DirBuilder::new();
        builder.recursive(true);
        #[cfg(unix)]
        std::os::unix::fs::DirBuilderExt::mode(&mut builder, 0o700);
        builder.create(dir)?;
    }
    let mut data = Map::new();
    data.insert("api_key".into(), api_key.into());
    // json_encode(JSON_PRETTY_PRINT | JSON_UNESCAPED_SLASHES), no trailing newline.
    std::fs::write(&path, crate::php_json_pretty(&Value::Object(data)))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600));
    }
    Ok(())
}

pub fn forget_api_key() {
    let _ = std::fs::remove_file(config_path());
}

/// Human-readable message from an error body, like the PHP ApiException:
/// `error.message`, `error`, `message`, `errorMessages`, else `HTTP <status>`.
pub fn error_message(status: u16, body: &Value) -> String {
    let string = |v: Option<&Value>| v.and_then(Value::as_str).map(str::to_string);
    string(body.get("error").and_then(|e| e.get("message")))
        .or_else(|| string(body.get("error")))
        .or_else(|| string(body.get("message")))
        .or_else(|| {
            body.get("errorMessages")
                .and_then(Value::as_array)
                .map(|a| a.iter().map(crate::text).collect::<Vec<_>>().join("; "))
        })
        .filter(|m| !m.is_empty())
        .unwrap_or_else(|| format!("HTTP {status}"))
}

pub struct Client {
    base: String,
    agent: ureq::Agent,
    api_key: Option<String>,
}

type Query<'a> = [(&'a str, String)];

impl Client {
    pub fn new() -> Self {
        let config = ureq::Agent::config_builder()
            .http_status_as_error(false)
            .build();
        Self {
            base: std::env::var("CONTEXT7_API_BASE_URL")
                .ok()
                .filter(|v| !v.is_empty())
                .unwrap_or_else(|| BASE_URL.into()),
            agent: config.into(),
            api_key: load_api_key(),
        }
    }

    /// Relative paths extend the base URL; `/absolute` ones replace its path
    /// (Guzzle's base_uri resolution, which `refresh` relies on for /api/v1).
    fn url(&self, path: &str) -> String {
        let base = self.base.trim_end_matches('/');
        if path.starts_with('/') {
            let host_end = base
                .find("://")
                .and_then(|i| base[i + 3..].find('/').map(|j| i + 3 + j))
                .unwrap_or(base.len());
            format!("{}{path}", &base[..host_end])
        } else {
            format!("{base}/{path}")
        }
    }

    fn headers<B>(
        &self,
        request: ureq::RequestBuilder<B>,
        accept: &str,
    ) -> ureq::RequestBuilder<B> {
        let request = request
            .header("Accept", accept)
            .header("Content-Type", "application/json");
        match &self.api_key {
            Some(key) => request.header("Authorization", format!("Bearer {key}")),
            None => request,
        }
    }

    fn send(
        &self,
        method: &str,
        path: &str,
        query: &Query,
        body: Option<&Value>,
        accept: &str,
    ) -> Result<String, String> {
        let url = self.url(path);
        let query = query.iter().map(|(k, v)| (*k, v.as_str()));
        let body = body.map(Value::to_string).unwrap_or_default();
        let response = match method {
            "POST" => self
                .headers(self.agent.post(&url), accept)
                .query_pairs(query)
                .send(body),
            "PATCH" => self
                .headers(self.agent.patch(&url), accept)
                .query_pairs(query)
                .send(body),
            _ => self
                .headers(self.agent.get(&url), accept)
                .query_pairs(query)
                .call(),
        };
        let mut response = response.map_err(|e| format!("HTTP request failed: {e}"))?;
        let status = response.status().as_u16();
        let text = response
            .body_mut()
            .with_config()
            .limit(256 * 1024 * 1024)
            .read_to_string()
            .map_err(|e| format!("HTTP request failed: {e}"))?;
        if status >= 400 {
            let body = serde_json::from_str(&text).unwrap_or(Value::Null);
            return Err(error_message(status, &body));
        }
        Ok(text)
    }

    /// A decoded JSON body; an empty or non-JSON one is an empty object.
    fn json(
        &self,
        method: &str,
        path: &str,
        query: &Query,
        body: Option<&Value>,
    ) -> Result<Value, String> {
        let text = self.send(method, path, query, body, "application/json")?;
        Ok(match serde_json::from_str(&text) {
            Ok(v @ (Value::Object(_) | Value::Array(_))) => v,
            _ => Value::Object(Map::new()),
        })
    }

    pub fn get(&self, path: &str, query: &Query) -> Result<Value, String> {
        self.json("GET", path, query, None)
    }

    /// GET a plain-text endpoint (`context` with type=txt).
    pub fn get_text(&self, path: &str, query: &Query) -> Result<String, String> {
        self.send("GET", path, query, None, "text/plain")
    }

    pub fn post(&self, path: &str, body: &Value) -> Result<Value, String> {
        self.json("POST", path, &[], Some(body))
    }

    pub fn patch(&self, path: &str, body: &Value) -> Result<Value, String> {
        self.json("PATCH", path, &[], Some(body))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn client(base: &str) -> Client {
        Client {
            base: base.into(),
            agent: ureq::Agent::new_with_defaults(),
            api_key: None,
        }
    }

    #[test]
    fn resolves_paths_like_guzzle() {
        let c = client("https://context7.com/api/v2");
        assert_eq!(
            c.url("libs/search"),
            "https://context7.com/api/v2/libs/search"
        );
        assert_eq!(
            c.url("/api/v1/refresh"),
            "https://context7.com/api/v1/refresh"
        );
        let c = client("http://127.0.0.1:1234/");
        assert_eq!(
            c.url("/api/v1/refresh"),
            "http://127.0.0.1:1234/api/v1/refresh"
        );
        assert_eq!(c.url("policies"), "http://127.0.0.1:1234/policies");
    }

    #[test]
    fn extracts_error_messages() {
        assert_eq!(error_message(400, &json!({"error": {"message": "a"}})), "a");
        assert_eq!(
            error_message(
                404,
                &json!({"error": "library_not_found", "message": "Not found"})
            ),
            "library_not_found"
        );
        assert_eq!(
            error_message(429, &json!({"message": "Slow down"})),
            "Slow down"
        );
        assert_eq!(
            error_message(400, &json!({"errorMessages": ["a", "b"]})),
            "a; b"
        );
        assert_eq!(error_message(500, &Value::Null), "HTTP 500");
    }
}
