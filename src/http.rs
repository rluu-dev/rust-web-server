use std::{collections::HashMap, fs};

#[derive(Debug, Default, Clone)]
pub struct HttpRequest {
    pub method: String,
    pub query_params: HashMap<String, String>,
    pub path: String,
    pub protocol: String,
    pub protocol_version: String,
    pub headers: HttpRequestHeaders,
    pub body: serde_json::Value,
}

#[derive(Debug, Default, Clone)]
pub struct HttpRequestHeaders {
    host: String,
    connection: String,
    content_type: String,
    accepted_encodings: Vec<String>,
}

#[derive(Clone, Copy)]
pub struct HttpParser();

impl HttpParser {
    pub fn new() -> Self {
        HttpParser()
    }
    
    // parse_path_and_query_params parses the path and query params from the full path.
    fn parse_path_and_query_params(&self, full_path: &str) -> (String, HashMap<String, String>) {
        let (mut path, query_str_opt) = match full_path.split_once('?') {
            Some((p, q)) => (p.to_string(), Some(q)),
            None => (full_path.to_string(), None),
        };
    
        let mut query_params = HashMap::new();
    
        if let Some(params_str) = query_str_opt {
            for pair in params_str.split('&') {
                let mut kv = pair.splitn(2, '=');
                if let (Some(k), Some(v)) = (kv.next(), kv.next()) {
                    query_params.insert(k.to_string(), v.to_string());
                }
            }
        }
    
        // Strip trailing suffixes but only if it's a non-empty path.
        if path.len() > 1 && path.ends_with("/") {
            if let Some(new_path) = path.strip_suffix("/") {
                path = new_path.into();
            }
        }
        (path, query_params)
    }
    

    // TODO: add in ability to parse body as varied types.
    pub fn parse_request(&self, buf: &[u8]) -> Result<HttpRequest, String> {
        let data_str = String::from_utf8_lossy(&buf);
        let mut req = HttpRequest::default();

        // Parse the headers.
        for line in data_str.split("\r\n") {
            if line.is_empty() {
                println!("End of headers");
                break;
            }
            println!("Line: {}", line);
            if line.contains("HTTP") {
                let mut protocol_line = line.split_whitespace();
                if let Some(method) = protocol_line.next() {
                    req.method = method.to_string();
                }

                if let Some(path) = protocol_line.next() {
                    let (path, query_params) = self.parse_path_and_query_params(path);
                    req.path = path.to_string();
                    req.query_params = query_params;
                }

                if let Some(version) = protocol_line.next() {
                    let version = version.split_once("/");
                    if let Some(version_data) = version {
                        req.protocol = version_data.0.to_string();
                        req.protocol_version = version_data.1.to_string();
                    }
                }
            } else if line.contains("Host:") {
                let host_data = line.split_once(":");
                if let Some(host_parts) = host_data {
                    req.headers.host = host_parts.1.trim().to_string();
                }
            } else if line.contains("Content-Type:") {
                let data = line.split_once(":");
                if let Some(parts) = data {
                    req.headers.content_type = parts.1.trim().to_string();
                }
            } else if line.contains("Connection:") {
                let data = line.split_once(":");
                if let Some(parts) = data {
                    req.headers.connection = parts.1.trim().to_string();
                }
            } else if line.contains("Accept-Encoding:") {
                let data = line.split_once(":");
                if let Some(parts) = data {
                    req.headers.accepted_encodings = parts
                        .1
                        .trim()
                        .split(",")
                        .map(|s| s.trim().to_string())
                        .collect();
                }
            } else {
                println!("no rule for line {}", line)
            }
        }

        // TODO: make this line by line parsing more efficient later.
        // Parse the body
        let parts: Vec<&str> = data_str.splitn(2, "\r\n\r\n").collect();
        if let Some(body_part) = parts.get(1) {
            // Just a note that "body_part" leaves trailing '\0' null bytes that need
            // to be trimmed, hence why we do trim_end_matches.
            if req.headers.content_type == "application/json"
                && let Ok(json_body) =
                    serde_json::from_str::<serde_json::Value>(body_part.trim_end_matches('\0'))
            {
                req.body = json_body;
            }
        }

        println!("{:?}", req);
        Ok(req)
    }
}

// This method splits from the first slash to the last delimiter
// that way we can actually get the final path and end query param args.
fn split_from_first_slash_to_last_delim(s: &str) -> (&str, Option<String>) {
    let start = match s.find('/') {
        Some(idx) => idx,
        None => return ("", None),
    };

    let end_slash = s.rfind('/');
    let end_qmark = s.find('?');

    let end = match (end_slash, end_qmark) {
        (Some(slash), Some(q)) => slash.max(q),
        (Some(slash), None) => slash,
        (None, Some(q)) => q,
        (None, None) => s.len() - 1,
    };

    let mut head = &s[start..=end];
    let tail = if end + 1 < s.len() {
        Some(s[end + 1..].to_string())
    } else {
        None
    };

    // We strip the query parameter delimiter since we don't
    // need this.
    if head.ends_with("?") {
        head = head.trim_end_matches('?');
    }
    (head, tail)
}

// ResponseData is the type of response and data
// given to the user.
#[derive(Debug)]
pub enum ResponseData {
    TEXT { text: Vec<u8> },
    JSON { body: Vec<u8> },
    FILE { file_name: String },
}

impl Default for ResponseData {
    fn default() -> Self {
        Self::JSON {
            body: Vec::<u8>::new(),
        }
    }
}

/* Response Writer */
#[derive(Default, Debug)]
pub struct HttpResponse {
    pub protocol: String,
    pub protocol_version: String,
    pub status_code: u16,
    pub status_text: String,
    pub response_data: ResponseData,
}

impl HttpResponse {
    pub fn response_data(&self) -> Result<String, Box<dyn std::error::Error>> {
        // Match on the reference so that we borrow, instead of move.
        match &self.response_data {
            ResponseData::FILE { file_name } => {
                let contents = fs::read_to_string(file_name.clone())?;
                let status_line = format!(
                    "{}/{} {} {}",
                    self.protocol, self.protocol_version, self.status_code, self.status_text
                );
                Ok(String::from(format!(
                    "{}\r\nContent-Length: {}\r\n\r\n{}",
                    status_line,
                    contents.len(),
                    contents
                )))
            }
            ResponseData::TEXT { text } => {
                if let Ok(contents) = String::from_utf8(text.clone()) {
                    let status_line = format!(
                        "{}/{} {} {}",
                        self.protocol, self.protocol_version, self.status_code, self.status_text
                    );
                    Ok(String::from(format!(
                        "{}\r\nContent-Length: {}\r\n\r\n{}",
                        status_line,
                        contents.len(),
                        contents
                    )))
                } else {
                    Err("unable to turn u8 vector into a string".into())
                }
            }
            ResponseData::JSON { body } => match String::from_utf8(body.clone()) {
                Ok(json_str) => match serde_json::from_str::<serde_json::Value>(&json_str) {
                    Ok(json_val) => {
                        let pretty = serde_json::to_string_pretty(&json_val)?;
                        let status_line = format!(
                            "{}/{} {} {}",
                            self.protocol,
                            self.protocol_version,
                            self.status_code,
                            self.status_text
                        );
                        Ok(format!(
                            "{}\r\nContent-Length: {}\r\n\r\n{}",
                            status_line,
                            pretty.len(),
                            pretty
                        ))
                    }
                    Err(e) => Err(format!("Invalid JSON: {}", e).into()),
                },
                Err(_) => Err("Unable to turn u8 vector into a UTF-8 string".into()),
            },
            _ => Err(format!(
                "could not send response with this type: {:?}",
                self.response_data
            )
            .into()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct PathQueryTestCase {
        name: String,
        input: String,
        expected_path: String,
        expected_query_params: HashMap<String, String>
    }

    #[test]
    fn test_parse_path_query_param_test() {
        let test_cases = vec![
            PathQueryTestCase {
                name: "empty path and multiple query params".into(),
                input: "/?user=123&group=456".into(),
                expected_path: "/".into(),
                expected_query_params: HashMap::from([("user".into(), "123".into()), ("group".into(), "456".into())])
            },
            PathQueryTestCase {
                name: "empty path no query params".into(),
                input: "/".into(),
                expected_path: "/".into(),
                expected_query_params: HashMap::new()
            },
            PathQueryTestCase {
                name: "non-empty path with one query param".into(),
                input: "/user?referrer_id=12".into(),
                expected_path: "/user".into(),
                expected_query_params: HashMap::from([("referrer_id".into(), "12".into())])
            },
            PathQueryTestCase {
                name: "non-empty path with a query param marker but no params".into(),
                input: "/user?".into(),
                expected_path: "/user".into(),
                expected_query_params: HashMap::new()
            },
            PathQueryTestCase {
                name: "non-empty path with no query params".into(),
                input: "/user".into(),
                expected_path: "/user".into(),
                expected_query_params: HashMap::new()
            },
            PathQueryTestCase {
                name: "very long path".into(),
                input: "/user/12345/posts/10/".into(),
                expected_path: "/user/12345/posts/10".into(),
                expected_query_params: HashMap::new()
            },
        ];

        let parser = HttpParser::new();
        for tc in test_cases {
            let (actual_path, actual_query_params) = parser.parse_path_and_query_params(&tc.input);
            assert_eq!(actual_path, tc.expected_path, "Failed path on test case: {}", tc.name);
            assert_eq!(actual_query_params, tc.expected_query_params, "Failed query params on test case: {}", tc.name);
        }
    }
}