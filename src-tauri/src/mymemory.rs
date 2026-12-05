use async_trait::async_trait;
use serde::Serialize;
use serde_json::Value;
use std::sync::{Arc, RwLock};
use std::time::Duration;

const MAX_CHUNK_BYTES: usize = 500;
const TIMEOUT_SECONDS: u64 = 15;

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Translation {
    pub text: String,
    pub placeholder_warning: Option<String>,
}

#[derive(Debug, thiserror::Error, Clone)]
pub enum TranslateError {
    #[error("{0}")]
    InvalidInput(String),
    #[error("Network error: {0}")]
    Network(String),
    #[error("MyMemory error: {0}")]
    Api(String),
    #[error(
        "MyMemory's daily free quota is used up. Add a contact email in Settings to raise the limit, or try again tomorrow."
    )]
    Quota,
    #[error("{0}")]
    Chunking(String),
    #[error("Could not decode MyMemory response: {0}")]
    Decode(String),
}

impl TranslateError {
    pub fn code(&self) -> &'static str {
        match self {
            Self::InvalidInput(_) => "invalid_input",
            Self::Network(_) => "network_error",
            Self::Api(_) => "api_error",
            Self::Quota => "quota_exceeded",
            Self::Chunking(_) => "chunking_error",
            Self::Decode(_) => "decode_error",
        }
    }
}

#[async_trait]
pub trait Translator: Send + Sync {
    async fn translate(
        &self,
        text: &str,
        from: &str,
        to: &str,
    ) -> Result<Translation, TranslateError>;
}

pub struct MyMemoryClient {
    client: reqwest::Client,
    base_url: String,
    email: Arc<RwLock<Option<String>>>,
}

impl MyMemoryClient {
    pub fn new(email: Option<String>) -> Result<Self, TranslateError> {
        Self::with_base_url(email, "https://api.mymemory.translated.net/get".to_string())
    }

    pub fn with_base_url(email: Option<String>, base_url: String) -> Result<Self, TranslateError> {
        let client = reqwest::Client::builder()
            .timeout(Duration::from_secs(TIMEOUT_SECONDS))
            .user_agent("MultiTranslate/0.1")
            .build()
            .map_err(|e| TranslateError::Network(e.without_url().to_string()))?;
        Ok(Self {
            client,
            base_url,
            email: Arc::new(RwLock::new(email)),
        })
    }

    pub fn email_handle(&self) -> Arc<RwLock<Option<String>>> {
        Arc::clone(&self.email)
    }

    async fn send_with_retry(
        &self,
        query: &[(String, String)],
    ) -> Result<reqwest::Response, TranslateError> {
        let send = || self.client.get(&self.base_url).query(query).send();

        match send().await {
            Ok(response) => Ok(response),
            Err(err) if is_network_error(&err) => match send().await {
                Ok(response) => Ok(response),
                Err(err) => Err(TranslateError::Network(reqwest_message(err))),
            },
            Err(err) => Err(TranslateError::Network(reqwest_message(err))),
        }
    }

    async fn request_chunk(
        &self,
        text: &str,
        from: &str,
        to: &str,
    ) -> Result<String, TranslateError> {
        let mut query = vec![
            ("q".to_string(), text.to_string()),
            ("langpair".to_string(), format!("{from}|{to}")),
        ];
        if let Ok(guard) = self.email.read() {
            if let Some(email) = guard.as_ref().filter(|e| !e.trim().is_empty()) {
                query.push(("de".to_string(), email.clone()));
            }
        }

        let response = self.send_with_retry(&query).await?;
        let http_status = response.status();
        let body = response
            .text()
            .await
            .map_err(|e| TranslateError::Network(reqwest_message(e)))?;

        if http_status == reqwest::StatusCode::TOO_MANY_REQUESTS {
            return Err(TranslateError::Quota);
        }

        let value: Value = match serde_json::from_str(&body) {
            Ok(value) => value,
            Err(_) if !http_status.is_success() => {
                return Err(TranslateError::Api(format!(
                    "MyMemory returned HTTP {http_status}"
                )))
            }
            Err(err) => return Err(TranslateError::Decode(err.to_string())),
        };

        let details = value
            .get("responseDetails")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string();
        let response_status = value.get("responseStatus").and_then(parse_status);

        if http_status == reqwest::StatusCode::FORBIDDEN && is_quota_message(&details) {
            return Err(TranslateError::Quota);
        }

        match response_status {
            Some(200) => {}
            Some(status) => {
                if is_quota_message(&details) {
                    return Err(TranslateError::Quota);
                }
                let message = if details.trim().is_empty() {
                    format!("unexpected response status {status}")
                } else {
                    details
                };
                return Err(TranslateError::Api(message));
            }
            None => {
                if !http_status.is_success() {
                    return Err(TranslateError::Api(format!(
                        "MyMemory returned HTTP {http_status}"
                    )));
                }
                return Err(TranslateError::Decode(
                    "responseStatus is missing".to_string(),
                ));
            }
        }

        if !http_status.is_success() {
            return Err(TranslateError::Api(format!(
                "MyMemory returned HTTP {http_status}"
            )));
        }

        let translated = value
            .pointer("/responseData/translatedText")
            .and_then(Value::as_str)
            .unwrap_or("");

        if translated.trim().is_empty() {
            return Err(TranslateError::Api(
                "MyMemory returned an empty translation".into(),
            ));
        }
        if is_quota_message(translated) {
            return Err(TranslateError::Quota);
        }

        Ok(translated.to_string())
    }
}

fn parse_status(value: &Value) -> Option<i64> {
    match value {
        Value::Number(number) => number.as_i64(),
        Value::String(text) => text.trim().parse::<i64>().ok(),
        _ => None,
    }
}

fn is_quota_message(message: &str) -> bool {
    let lower = message.to_ascii_lowercase();
    lower.contains("quota")
        || lower.contains("available free translations")
        || lower.contains("usage limit")
        || lower.contains("exceeded the limit")
}

fn is_network_error(err: &reqwest::Error) -> bool {
    err.is_connect() || err.is_timeout() || err.is_request()
}

fn reqwest_message(err: reqwest::Error) -> String {
    err.without_url().to_string()
}

#[async_trait]
impl Translator for MyMemoryClient {
    async fn translate(
        &self,
        text: &str,
        from: &str,
        to: &str,
    ) -> Result<Translation, TranslateError> {
        let from = from.trim();
        let to = to.trim();
        if from.is_empty() || to.is_empty() {
            return Err(TranslateError::InvalidInput(
                "Both source and target languages are required".to_string(),
            ));
        }
        if from.eq_ignore_ascii_case(to) {
            return Ok(Translation {
                text: text.to_string(),
                placeholder_warning: None,
            });
        }
        if text.trim().is_empty() {
            return Ok(Translation {
                text: text.to_string(),
                placeholder_warning: None,
            });
        }

        let protected = protect_placeholders(text);
        let chunks = chunk_text(&protected.text)?;
        let mut translated = String::with_capacity(protected.text.len());

        for chunk in chunks {
            let (leading, body, trailing) = split_whitespace_edges(&chunk);
            if body.is_empty() {
                translated.push_str(&chunk);
                continue;
            }
            let result = self.request_chunk(body, from, to).await?;
            translated.push_str(leading);
            translated.push_str(&result);
            translated.push_str(trailing);
        }

        let decoded = decode_html_entities(&translated);
        let (restored, placeholder_warning) = restore_placeholders(&decoded, &protected.tokens);

        Ok(Translation {
            text: restored,
            placeholder_warning,
        })
    }
}

struct ProtectedText {
    text: String,
    tokens: Vec<(String, String)>,
}

fn protect_placeholders(text: &str) -> ProtectedText {
    let mut prefix = "__MT_PH_".to_string();
    while text.contains(&prefix) {
        prefix.push('_');
    }

    let mut out = String::with_capacity(text.len());
    let mut tokens: Vec<(String, String)> = Vec::new();
    let mut cursor = 0;

    while cursor < text.len() {
        let Some((start, end)) = next_placeholder(text, cursor) else {
            out.push_str(&text[cursor..]);
            break;
        };
        out.push_str(&text[cursor..start]);
        let original = text[start..end].to_string();
        let token = format!("{prefix}{}__", tokens.len());
        out.push_str(&token);
        tokens.push((token, original));
        cursor = end;
    }

    ProtectedText { text: out, tokens }
}

fn next_placeholder(text: &str, from: usize) -> Option<(usize, usize)> {
    let mut i = from;
    while i < text.len() {
        if !text.is_char_boundary(i) {
            i += 1;
            continue;
        }
        let rest = &text[i..];
        if rest.starts_with("{{") {
            if let Some(close) = rest[2..].find("}}") {
                return Some((i, i + 2 + close + 2));
            }
        } else if rest.starts_with('{') {
            if let Some(close) = rest[1..].find('}') {
                return Some((i, i + 1 + close + 1));
            }
        } else if rest.starts_with('%') {
            if let Some(len) = percent_placeholder_len(rest) {
                return Some((i, i + len));
            }
        } else if rest.starts_with('<') {
            if is_html_tag_start(rest) {
                if let Some(close) = rest.find('>') {
                    return Some((i, i + close + 1));
                }
            }
        }
        i += rest.chars().next().map(char::len_utf8).unwrap_or(1);
    }
    None
}

fn percent_placeholder_len(rest: &str) -> Option<usize> {
    let bytes = rest.as_bytes();
    if bytes.first() != Some(&b'%') {
        return None;
    }
    let mut i = 1;
    while i < bytes.len() && bytes[i].is_ascii_digit() {
        i += 1;
    }
    if i < bytes.len() && bytes[i] == b'$' {
        i += 1;
    }
    if i < bytes.len() && (bytes[i] == b's' || bytes[i] == b'd') {
        Some(i + 1)
    } else {
        None
    }
}

fn is_html_tag_start(rest: &str) -> bool {
    let Some(next) = rest[1..].chars().next() else {
        return false;
    };
    next == '/' || next == '!' || next == '?' || next.is_ascii_alphabetic()
}

fn restore_placeholders(text: &str, tokens: &[(String, String)]) -> (String, Option<String>) {
    let mut out = text.to_string();
    let mut missing = Vec::new();
    for (token, original) in tokens {
        if !out.contains(token) {
            missing.push(original.clone());
        }
        out = out.replace(token, original);
    }
    let warning = if missing.is_empty() {
        None
    } else {
        Some(format!(
            "Some placeholders could not be restored: {}",
            missing.join(", ")
        ))
    };
    (out, warning)
}

fn decode_html_entities(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut i = 0;
    while i < text.len() {
        if text.as_bytes()[i] == b'&' {
            if let Some(relative_end) = text[i..].find(';') {
                let entity = &text[i + 1..i + relative_end];
                if let Some(ch) = decode_entity(entity) {
                    out.push(ch);
                    i += relative_end + 1;
                    continue;
                }
            }
        }
        let ch = text[i..].chars().next().unwrap();
        out.push(ch);
        i += ch.len_utf8();
    }
    out
}

fn decode_entity(entity: &str) -> Option<char> {
    match entity {
        "amp" => Some('&'),
        "lt" => Some('<'),
        "gt" => Some('>'),
        "quot" => Some('"'),
        "apos" => Some('\''),
        "nbsp" => Some('\u{a0}'),
        _ => {
            if let Some(hex) = entity
                .strip_prefix("#x")
                .or_else(|| entity.strip_prefix("#X"))
            {
                u32::from_str_radix(hex, 16).ok().and_then(char::from_u32)
            } else if let Some(decimal) = entity.strip_prefix('#') {
                decimal.parse::<u32>().ok().and_then(char::from_u32)
            } else {
                None
            }
        }
    }
}

fn chunk_text(text: &str) -> Result<Vec<String>, TranslateError> {
    if text.len() <= MAX_CHUNK_BYTES {
        return Ok(vec![text.to_string()]);
    }

    let mut segments = split_sentences(text);
    let mut normalized = Vec::new();
    for segment in segments.drain(..) {
        if segment.len() > MAX_CHUNK_BYTES {
            normalized.extend(split_oversized(&segment)?);
        } else {
            normalized.push(segment);
        }
    }

    let mut chunks: Vec<String> = Vec::new();
    let mut current = String::new();
    for segment in normalized {
        if current.is_empty() {
            current = segment;
        } else if current.len() + segment.len() <= MAX_CHUNK_BYTES {
            current.push_str(&segment);
        } else {
            chunks.push(current);
            current = segment;
        }
    }
    if !current.is_empty() {
        chunks.push(current);
    }
    if chunks.is_empty() {
        chunks.push(text.to_string());
    }
    Ok(chunks)
}

fn split_sentences(text: &str) -> Vec<String> {
    let chars: Vec<(usize, char)> = text.char_indices().collect();
    let mut out = Vec::new();
    let mut start = 0;
    let mut i = 0;

    while i < chars.len() {
        let (index, ch) = chars[i];
        let next_is_whitespace = chars
            .get(i + 1)
            .map(|(_, next)| next.is_whitespace())
            .unwrap_or(true);
        let is_sentence_end = matches!(ch, '.' | '!' | '?' | '…') && next_is_whitespace;
        let is_newline = ch == '\n';

        if is_sentence_end || is_newline {
            let mut end = index + ch.len_utf8();
            let mut j = i + 1;
            while j < chars.len() && chars[j].1.is_whitespace() {
                end = chars[j].0 + chars[j].1.len_utf8();
                j += 1;
            }
            out.push(text[start..end].to_string());
            start = end;
            i = j;
        } else {
            i += 1;
        }
    }

    if start < text.len() {
        out.push(text[start..].to_string());
    }
    out
}

fn split_oversized(segment: &str) -> Result<Vec<String>, TranslateError> {
    let mut out = Vec::new();
    let mut start = 0;

    while segment.len() - start > MAX_CHUNK_BYTES {
        let limit = start + MAX_CHUNK_BYTES;
        let cut_limit = floor_char_boundary(segment, limit);
        let window = &segment[start..cut_limit];
        let Some(relative_cut) = find_break(window).filter(|cut| *cut > 0) else {
            return Err(TranslateError::Chunking(
                "Text contains a segment longer than 500 bytes that cannot be split safely"
                    .to_string(),
            ));
        };
        let cut = start + relative_cut;
        out.push(segment[start..cut].to_string());
        start = cut;
    }

    if start < segment.len() {
        out.push(segment[start..].to_string());
    }
    Ok(out)
}

fn find_break(window: &str) -> Option<usize> {
    let mut best = None;
    for pattern in [", ", "; ", ": ", " "] {
        if let Some(index) = window.rfind(pattern) {
            best = Some(best.map_or(index + pattern.len(), |b: usize| {
                b.max(index + pattern.len())
            }));
        }
    }
    best
}

fn floor_char_boundary(text: &str, index: usize) -> usize {
    let mut i = index.min(text.len());
    while i > 0 && !text.is_char_boundary(i) {
        i -= 1;
    }
    i
}

fn split_whitespace_edges(text: &str) -> (&str, &str, &str) {
    let start = text
        .find(|c: char| !c.is_whitespace())
        .unwrap_or(text.len());
    if start == text.len() {
        return (&text[..], "", "");
    }
    let last = text[start..]
        .rfind(|c: char| !c.is_whitespace())
        .map(|relative| start + relative)
        .unwrap_or(start);
    let end = last + text[last..].chars().next().map(char::len_utf8).unwrap_or(1);
    (&text[..start], &text[start..end], &text[end..])
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use wiremock::matchers::{method, path, query_param};
    use wiremock::{Mock, MockServer, ResponseTemplate};

    fn ok_body(translated: &str, status: Value) -> Value {
        json!({
            "responseData": { "translatedText": translated },
            "responseStatus": status,
            "responseDetails": ""
        })
    }

    fn reassemble(chunks: &[String]) -> String {
        chunks
            .iter()
            .map(|chunk| {
                let (leading, body, trailing) = split_whitespace_edges(chunk);
                format!("{leading}{body}{trailing}")
            })
            .collect()
    }

    #[test]
    fn chunks_long_text_at_sentence_boundaries() {
        let text = "This is a sentence. ".repeat(40);
        let chunks = chunk_text(&text).unwrap();
        assert!(chunks.len() > 1);
        assert!(chunks.iter().all(|c| c.len() <= MAX_CHUNK_BYTES));
        assert_eq!(reassemble(&chunks), text);
    }

    #[test]
    fn chunks_multibyte_text_on_char_boundaries() {
        let text = "ä ".repeat(400);
        let chunks = chunk_text(&text).unwrap();
        assert!(chunks.iter().all(|c| c.len() <= MAX_CHUNK_BYTES));
        assert_eq!(reassemble(&chunks), text);
    }

    #[test]
    fn refuses_unsplittable_long_segment() {
        let text = "a".repeat(501);
        assert!(matches!(
            chunk_text(&text),
            Err(TranslateError::Chunking(_))
        ));
    }

    #[test]
    fn short_text_is_one_chunk() {
        let chunks = chunk_text("Hello").unwrap();
        assert_eq!(chunks, vec!["Hello".to_string()]);
    }

    #[test]
    fn placeholders_round_trip() {
        let text = "Hi {name}, %s and %1$d plus {{var}} in <b>bold</b>";
        let protected = protect_placeholders(text);
        assert!(!protected.text.contains("{name}"));
        assert!(!protected.text.contains("%s"));
        assert!(!protected.text.contains("<b>"));
        let (restored, warning) = restore_placeholders(&protected.text, &protected.tokens);
        assert_eq!(restored, text);
        assert!(warning.is_none());
    }

    #[test]
    fn missing_placeholder_produces_warning() {
        let protected = protect_placeholders("Hello {name}");
        let (restored, warning) = restore_placeholders("Hei", &protected.tokens);
        assert_eq!(restored, "Hei");
        assert!(warning.unwrap().contains("{name}"));
    }

    #[test]
    fn decodes_html_entities_once() {
        assert_eq!(
            decode_html_entities("Tom &#39;x&#39; &amp; &quot;y&quot; &#x27;z&#x27; &amp;#39;"),
            "Tom 'x' & \"y\" 'z' &#39;"
        );
    }

    #[test]
    fn accepts_numeric_and_string_status() {
        assert_eq!(parse_status(&json!(200)), Some(200));
        assert_eq!(parse_status(&json!("200")), Some(200));
        assert_eq!(parse_status(&json!("403")), Some(403));
    }

    #[tokio::test]
    async fn translates_and_decodes_entities() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/"))
            .respond_with(
                ResponseTemplate::new(200)
                    .set_body_json(ok_body("Hei &#39;maailma&#39;", json!(200))),
            )
            .mount(&server)
            .await;

        let client = MyMemoryClient::with_base_url(None, server.uri()).unwrap();
        let result = client.translate("Hello 'world'", "en", "fi").await.unwrap();
        assert_eq!(result.text, "Hei 'maailma'");
        assert!(result.placeholder_warning.is_none());
    }

    #[test]
    fn accepts_string_response_status_in_body() {
        // Parsing is covered above; this documents that the API may send either form.
        assert_eq!(parse_status(&json!("200")), Some(200));
    }

    #[tokio::test]
    async fn non_200_uses_response_details() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({
                "responseData": { "translatedText": "" },
                "responseStatus": 403,
                "responseDetails": "INVALID LANGUAGE PAIR"
            })))
            .mount(&server)
            .await;

        let client = MyMemoryClient::with_base_url(None, server.uri()).unwrap();
        let err = client.translate("Hello", "en", "fi").await.unwrap_err();
        assert!(
            matches!(err, TranslateError::Api(message) if message.contains("INVALID LANGUAGE PAIR"))
        );
    }

    #[tokio::test]
    async fn http_429_is_quota() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .respond_with(ResponseTemplate::new(429))
            .mount(&server)
            .await;

        let client = MyMemoryClient::with_base_url(None, server.uri()).unwrap();
        assert!(matches!(
            client.translate("Hello", "en", "fi").await,
            Err(TranslateError::Quota)
        ));
    }

    #[tokio::test]
    async fn quota_message_is_quota() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({
                "responseData": { "translatedText": "" },
                "responseStatus": 403,
                "responseDetails": "MYMEMORY WARNING: YOU USED ALL AVAILABLE FREE TRANSLATIONS FOR TODAY"
            })))
            .mount(&server)
            .await;

        let client = MyMemoryClient::with_base_url(None, server.uri()).unwrap();
        assert!(matches!(
            client.translate("Hello", "en", "fi").await,
            Err(TranslateError::Quota)
        ));
    }

    #[tokio::test]
    async fn sends_contact_email_as_de() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(query_param("de", "leon@example.com"))
            .respond_with(ResponseTemplate::new(200).set_body_json(ok_body("Hei", json!("200"))))
            .mount(&server)
            .await;

        let client =
            MyMemoryClient::with_base_url(Some("leon@example.com".into()), server.uri()).unwrap();
        let result = client.translate("Hello", "en", "fi").await.unwrap();
        assert_eq!(result.text, "Hei");
    }

    #[tokio::test]
    async fn retries_once_on_network_failure() {
        use std::io::{Read, Write};
        use std::net::TcpListener;

        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();

        let server = std::thread::spawn(move || {
            // First connection is accepted and dropped before a response is sent.
            let (mut first, _) = listener.accept().unwrap();
            let mut buffer = [0u8; 2048];
            let _ = first.read(&mut buffer);
            drop(first);

            // The client should retry once and succeed on the second connection.
            let (mut second, _) = listener.accept().unwrap();
            let mut buffer = [0u8; 4096];
            let _ = second.read(&mut buffer);
            let body = r#"{"responseData":{"translatedText":"Hei"},"responseStatus":200,"responseDetails":""}"#;
            let response = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                body.len(),
                body
            );
            second.write_all(response.as_bytes()).unwrap();
            second.flush().unwrap();
        });

        let client = MyMemoryClient::with_base_url(None, format!("http://{addr}")).unwrap();
        let result = client.translate("Hello", "en", "fi").await.unwrap();
        assert_eq!(result.text, "Hei");
        server.join().unwrap();
    }

    #[tokio::test]
    async fn protects_placeholders_across_http() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .respond_with(
                ResponseTemplate::new(200).set_body_json(ok_body("Hei __MT_PH_0__", json!(200))),
            )
            .mount(&server)
            .await;

        let client = MyMemoryClient::with_base_url(None, server.uri()).unwrap();
        let result = client.translate("Hello {name}", "en", "fi").await.unwrap();
        assert_eq!(result.text, "Hei {name}");
        assert!(result.placeholder_warning.is_none());
    }

    #[tokio::test]
    async fn same_language_returns_input() {
        let client = MyMemoryClient::with_base_url(None, "http://127.0.0.1:1".into()).unwrap();
        let result = client.translate("Hello", "en", "EN").await.unwrap();
        assert_eq!(result.text, "Hello");
    }
}
