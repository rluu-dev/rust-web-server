use std::fmt;
use std::fs::File;
use std::io::{BufRead, BufReader, Write};
use std::path::PathBuf;
use std::{collections::HashMap, fs};
use url::form_urlencoded;

/* Server */
#[derive(Debug)]
pub enum HttpMethod {
    UNKNOWN,
    GET,
    POST,
    PUT,
    PATCH,
    DELETE,
}

impl fmt::Display for HttpMethod {
    // Implements the stringified version of these enums.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let method_str = match self {
            HttpMethod::GET => "GET",
            HttpMethod::POST => "POST",
            HttpMethod::PUT => "PUT",
            HttpMethod::PATCH => "PATCH",
            HttpMethod::DELETE => "DELETE",
            _ => "UNKNOWN",
        };
        write!(f, "{}", method_str)
    }
}

impl From<String> for HttpMethod {
    fn from(method: String) -> Self {
        match method.to_uppercase().as_str() {
            "GET" => HttpMethod::GET,
            "POST" => HttpMethod::POST,
            "PUT" => HttpMethod::PUT,
            "PATCH" => HttpMethod::PATCH,
            "DELETE" => HttpMethod::DELETE,
            _ => HttpMethod::UNKNOWN,
        }
    }
}

/* Parser */
#[derive(Debug, Clone, PartialEq)]
pub enum RequestBody {
    TextPlain {
        value: String,
    },
    Json {
        value: serde_json::Value,
    },
    FormUrlEncoded {
        value: HashMap<String, String>,
    },
    MultipartForm {
        fields: HashMap<String, String>,
        files: Vec<UploadedFile>,
    },
}

#[derive(Debug, Clone, PartialEq)]
pub struct UploadedFile {
    pub field_name: String,
    pub filename: String,
    pub content_type: String,
    pub path: PathBuf,
}

impl Default for RequestBody {
    fn default() -> Self {
        Self::TextPlain { value: "".into() }
    }
}

#[derive(Debug, Default, Clone)]
pub struct HttpRequest {
    pub id: String,
    pub method: String,
    pub query_params: HashMap<String, String>,
    pub path: String,
    pub protocol: String,
    pub protocol_version: String,
    pub headers: HttpRequestHeaders,
    pub body: RequestBody,
}

#[derive(Debug, Default, Clone, PartialEq)]
pub struct HttpRequestHeaders {
    pub host: String,
    pub connection: String,
    pub content_type: String,
    pub accepted_encodings: Vec<String>,
    pub additional_headers: HashMap<String, String>,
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

    // parse_body parses the body coming in.
    fn parse_body(
        &self,
        content_type: &str,
        data_str: &str,
    ) -> Result<RequestBody, Box<(dyn std::error::Error + 'static)>> {
        // The multipart form update needs to take in the data as a stream
        // so that we don't parse an expensive potentially very large string.
        if content_type.starts_with("multipart/form-data") {
            return self.parse_multipart_body(content_type, data_str);
        }

        let parts: Vec<&str> = data_str.splitn(2, "\r\n\r\n").collect();
        if let Some(body_part) = parts.get(1) {
            // Just a note that "body_part" leaves trailing '\0' null bytes that need
            // to be trimmed, hence why we do trim_end_matches.
            if content_type == "application/json" {
                return Ok(RequestBody::Json {
                    value: serde_json::from_str::<serde_json::Value>(
                        body_part.trim_end_matches('\0'),
                    )?,
                });
            } else if content_type == "application/x-www-form-urlencoded" {
                return Ok(RequestBody::FormUrlEncoded {
                    value: form_urlencoded::parse(body_part.as_bytes())
                        .into_owned()
                        .collect(),
                });
            } else if content_type == "text/plain" {
                return Ok(RequestBody::TextPlain {
                    value: body_part.trim_end_matches("\r\n").to_string(),
                });
            }
            // TODO: handle other data types: urlform encoded, gzipped, etc.
        } // TODO: handle case where there is just no body and that's ok.
        Err(format!("could not parse body type: {}", content_type).into())
    }

    // parse_multipart_body parses out the multipart data line by line
    // and ensures that we get all the data and stream it directly
    // to a file that we can use later.
    fn parse_multipart_body(
        &self,
        content_type: &str,
        data_str: &str,
    ) -> Result<RequestBody, Box<dyn std::error::Error>> {
        let boundary = content_type
            .split("boundary=")
            .nth(1)
            .ok_or("Missing boundary")?;

        let boundary = format!("--{}", boundary);
        let mut reader = BufReader::new(data_str.as_bytes());

        let mut line = String::new();
        let mut fields = HashMap::new();
        let mut files = Vec::new();

        while reader.read_line(&mut line)? > 0 {
            if line.trim() == boundary {
                let mut headers = HashMap::new();
                line.clear();

                // Parse headers
                while reader.read_line(&mut line)? > 0 && line != "\r\n" {
                    if let Some((k, v)) = line.split_once(':') {
                        headers.insert(k.trim().to_lowercase(), v.trim().to_string());
                    }
                    line.clear();
                }

                // Content-Disposition must be present
                let cd = headers
                    .get("content-disposition")
                    .ok_or("Missing content-disposition")?;
                let parts: HashMap<_, _> = cd
                    .split(';')
                    .filter_map(|s| {
                        let kv: Vec<&str> = s.trim().split('=').collect();
                        if kv.len() == 2 {
                            Some((kv[0].to_string(), kv[1].trim_matches('"').to_string()))
                        } else {
                            None
                        }
                    })
                    .collect();

                let name = parts
                    .get("name")
                    .ok_or("Missing field name in content-disposition")?;

                let filename = parts.get("filename");

                line.clear();
                let mut body = Vec::new();
                while reader.read_line(&mut line)? > 0 {
                    if line.starts_with(&boundary) {
                        break;
                    }
                    body.extend_from_slice(line.as_bytes());
                    line.clear();
                }

                if let Some(fname) = filename {
                    // Write to temp file
                    let tmp_path = std::env::temp_dir().join(format!("upload_{}", fname));
                    let mut file = File::create(&tmp_path)?;
                    file.write_all(&body)?;
                    files.push(UploadedFile {
                        field_name: name.to_string(),
                        filename: fname.to_string(),
                        content_type: headers
                            .get("content-type")
                            .cloned()
                            .unwrap_or_else(|| "application/octet-stream".to_string()),
                        path: tmp_path,
                    });
                } else {
                    let value = String::from_utf8_lossy(&body)
                        .trim_end_matches("\r\n")
                        .to_string();
                    fields.insert(name.to_string(), value);
                }

                line.clear();
            } else {
                line.clear(); // Skip until we find boundary
            }
        }

        Ok(RequestBody::MultipartForm { fields, files })
    }

    // parse_headers parses the headers into the request.
    fn parse_headers<'a>(&self, data_str: &str, req: &'a mut HttpRequest) -> &'a HttpRequest {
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
                // Handles additional headers and puts them into a relevant hashmap, so that
                // folks can key off untyped header data that we don't care about as a
                // framework.
                if let Some((key, value)) = line.split_once(':') {
                    req.headers
                        .additional_headers
                        .insert(key.trim().to_string(), value.trim().to_string());
                } else {
                    println!("No rule for line: {}", line);
                }
            }
        }
        req
    }

    pub fn parse_request(
        &self,
        buf: &[u8],
    ) -> Result<HttpRequest, Box<dyn std::error::Error + Send + Sync + 'static>> {
        let data_str = String::from_utf8_lossy(&buf);
        let mut req = HttpRequest::default();

        // Parse the headers into the mutable request struct. The reason is
        // the amount of data fields we need to update here.
        self.parse_headers(&data_str, &mut req);

        // Only parse body for HTTP methods that typically have bodies
        if can_have_body(&req.method) {
            // Parse the body
            if let Ok(parsed_body) = self.parse_body(&req.headers.content_type, &data_str) {
                req.body = parsed_body
            } else {
                return Err("failed to parse body".into());
            }
        } else {
            // For GET, DELETE, etc., use default empty body
            req.body = RequestBody::default();
        }

        println!("{:?}", req);
        Ok(req)
    }
}

fn can_have_body(method: &str) -> bool {
    method == "POST" || method == "PUT" || method == "PATCH"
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
    pub fn unauthorized(msg: &str) -> Self {
        let mut res = HttpResponse::default();
        res.status_code = 401;
        res.response_data = ResponseData::TEXT { text: msg.into() };
        res
    }

    pub fn forbidden(msg: &str) -> Self {
        let mut res = HttpResponse::default();
        res.status_code = 403;
        res.response_data = ResponseData::TEXT { text: msg.into() };
        res
    }

    pub fn response_data(
        &self,
    ) -> Result<String, Box<dyn std::error::Error + Send + Sync + 'static>> {
        // Match on the reference so that we borrow, instead of move.
        match &self.response_data {
            ResponseData::FILE { file_name } => {
                let contents = fs::read_to_string(file_name.clone())?;
                let status_line = format!(
                    "{}/{} {} {}",
                    self.protocol, self.protocol_version, self.status_code, self.status_text
                );
                Ok(String::from(format!(
                    "{}\r\nContent-Type: text/html\r\nContent-Length: {}\r\n\r\n{}",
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
                        "{}\r\nContent-Type: text/plain\r\nContent-Length: {}\r\n\r\n{}",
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
                            "{}\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{}",
                            status_line,
                            pretty.len(),
                            pretty
                        ))
                    }
                    Err(e) => Err(format!("Invalid JSON: {}", e).into()),
                },
                Err(_) => Err("Unable to turn u8 vector into a UTF-8 string".into()),
            },
        }
    }
}

/* Tests */
#[cfg(test)]
mod tests {
    use super::*;

    mod parser_tests {
        use super::*;

        struct PathQueryTestCase {
            name: String,
            input: String,
            expected_path: String,
            expected_query_params: HashMap<String, String>,
        }

        #[test]
        fn test_parse_path_query_param_test() {
            let test_cases = vec![
                PathQueryTestCase {
                    name: "empty path and multiple query params".into(),
                    input: "/?user=123&group=456".into(),
                    expected_path: "/".into(),
                    expected_query_params: HashMap::from([
                        ("user".into(), "123".into()),
                        ("group".into(), "456".into()),
                    ]),
                },
                PathQueryTestCase {
                    name: "empty path no query params".into(),
                    input: "/".into(),
                    expected_path: "/".into(),
                    expected_query_params: HashMap::new(),
                },
                PathQueryTestCase {
                    name: "non-empty path with one query param".into(),
                    input: "/user?referrer_id=12".into(),
                    expected_path: "/user".into(),
                    expected_query_params: HashMap::from([("referrer_id".into(), "12".into())]),
                },
                PathQueryTestCase {
                    name: "non-empty path with a query param marker but no params".into(),
                    input: "/user?".into(),
                    expected_path: "/user".into(),
                    expected_query_params: HashMap::new(),
                },
                PathQueryTestCase {
                    name: "non-empty path with no query params".into(),
                    input: "/user".into(),
                    expected_path: "/user".into(),
                    expected_query_params: HashMap::new(),
                },
                PathQueryTestCase {
                    name: "very long path".into(),
                    input: "/user/12345/posts/10/".into(),
                    expected_path: "/user/12345/posts/10".into(),
                    expected_query_params: HashMap::new(),
                },
            ];

            let parser = HttpParser::new();
            for tc in test_cases {
                let (actual_path, actual_query_params) =
                    parser.parse_path_and_query_params(&tc.input);
                assert_eq!(
                    actual_path, tc.expected_path,
                    "Failed path on test case: {}",
                    tc.name
                );
                assert_eq!(
                    actual_query_params, tc.expected_query_params,
                    "Failed query params on test case: {}",
                    tc.name
                );
            }
        }

        struct ParseBodyTestCase {
            name: String,
            input_type: String,
            input_str: String,
            expected_body: Result<RequestBody, Box<(dyn std::error::Error + 'static)>>,
        }
        use serde_json::json;

        #[test]
        fn test_parse_body() {
            use std::collections::HashMap;
            use std::fs;
            use std::path::Path;

            let boundary = "X-BOUNDARY";
            let large_bin_path = Path::new("testdata/my_large_file.bin");
            let file_bytes = fs::read(large_bin_path).expect("Failed to read binary file");

            // Construct the multipart body string (using lossy UTF-8 for embedding binary)
            let mut multipart_body = format!(
                "--{boundary}\r\n\
                Content-Disposition: form-data; name=\"file\"; filename=\"my_large_file.bin\"\r\n\
                Content-Type: application/octet-stream\r\n\
                \r\n"
            );
            multipart_body.push_str(&String::from_utf8_lossy(&file_bytes));
            multipart_body.push_str(&format!("\r\n--{boundary}--\r\n"));

            // Construct the full HTTP request string
            let request_str = format!(
                "POST /upload HTTP/1.1\r\n\
                Host: example.com\r\n\
                Content-Type: multipart/form-data; boundary={boundary}\r\n\
                Content-Length: {}\r\n\
                \r\n\
                {}",
                multipart_body.len(),
                multipart_body
            );

            // Build expected MultipartForm body
            let expected_fields = HashMap::new(); // empty, no text fields in this test

            let expected_files = vec![UploadedFile {
                field_name: "file".to_string(),
                filename: "my_large_file.bin".to_string(),
                content_type: "application/octet-stream".to_string(),
                path: Path::new("/tmp/uploaded_my_large_file.bin").to_path_buf(), // adjust if your parser saves elsewhere
            }];

            let test_cases = vec![
                ParseBodyTestCase {
                    name: "json".into(),
                    input_type: "application/json".into(),
                    input_str: "POST /api HTTP/1.1\r\n\
    Host: example.com\r\n\
    Content-Type: application/json\r\n\
    Content-Length: 53\r\n\
    \r\n\
    {\n  \"name\": \"John Doe\",\n  \"email\": \"john@example.com\"\n}"
                        .into(),
                    expected_body: Ok(RequestBody::Json {
                        value: json!({
                            "name": "John Doe",
                            "email": "john@example.com"
                        }),
                    }),
                },
                ParseBodyTestCase {
                    name: "text plain data with carriage return and new line".into(),
                    input_type: "text/plain".into(),
                    input_str: "POST /api HTTP/1.1\r\n\
                Host: example.com\r\n\
                Content-Type: text/plain\r\n\
                Content-Length: 11\r\n\
                \r\n\
                Hello World\r\n"
                        .into(),
                    expected_body: Ok(RequestBody::TextPlain {
                        value: "Hello World".into(),
                    }),
                },
                ParseBodyTestCase {
                    name: "text plain data without carriage return and new line".into(),
                    input_type: "text/plain".into(),
                    input_str: "POST /api HTTP/1.1\r\n\
                Host: example.com\r\n\
                Content-Type: text/plain\r\n\
                Content-Length: 11\r\n\
                \r\n\
                Hello World"
                        .into(),
                    expected_body: Ok(RequestBody::TextPlain {
                        value: "Hello World".into(),
                    }),
                },
                ParseBodyTestCase {
                    name: "unsupported data type application/octet-stream".into(),
                    input_type: "application/octet-stream".into(),
                    input_str: "POST /api HTTP/1.1\r\n\
                Host: example.com\r\n\
                Content-Type: application/octet-stream\r\n\
                Content-Length: 11\r\n\
                \r\n\
                abcd"
                        .into(),
                    expected_body: Err("could not parse body type: application/octet-stream".into()),
                },
                ParseBodyTestCase {
                    name: "multipart form-data upload with binary file".into(),
                    input_type: format!("multipart/form-data; boundary={boundary}"),
                    input_str: request_str,
                    expected_body: Ok(RequestBody::MultipartForm {
                        fields: expected_fields,
                        files: expected_files,
                    }),
                },
            ];

            // The data needs to be in this format.
            for tc in test_cases {
                let parser = HttpParser::new();
                let actual = parser.parse_body(&tc.input_type, &tc.input_str);
                if actual.is_ok() {
                    let expected = tc.expected_body.unwrap().clone();
                    let actual_val = actual.unwrap();

                    match (&expected, &actual_val) {
                        (
                            RequestBody::MultipartForm {
                                fields: ef,
                                files: efiles,
                            },
                            RequestBody::MultipartForm {
                                fields: af,
                                files: afiles,
                            },
                        ) => {
                            // Compare fields fully except for the path, since the path
                            // is written to a temp directory.
                            assert_eq!(ef, af, "Multipart fields differ in test: {}", tc.name);
                            assert_eq!(
                                efiles.len(),
                                afiles.len(),
                                "Multipart files length differ in test: {}",
                                tc.name
                            );

                            for (e_file, a_file) in efiles.iter().zip(afiles.iter()) {
                                assert_eq!(
                                    e_file.field_name, a_file.field_name,
                                    "File field_name differs in test: {}",
                                    tc.name
                                );
                                assert_eq!(
                                    e_file.filename, a_file.filename,
                                    "File filename differs in test: {}",
                                    tc.name
                                );
                                assert_eq!(
                                    e_file.content_type, a_file.content_type,
                                    "File content_type differs in test: {}",
                                    tc.name
                                );
                            }
                        }
                        _ => {
                            // For all other types, compare fully
                            assert_eq!(
                                expected, actual_val,
                                "Failed body check on test case: {}",
                                tc.name
                            );
                        }
                    }
                } else {
                    let expected_err = tc.expected_body.as_ref().unwrap_err().to_string();
                    let actual_err = actual.as_ref().unwrap_err().to_string();

                    assert!(
                        actual_err.contains(&expected_err),
                        "Expected error containing: {:?}, got: {:?} (Test case: {})",
                        expected_err,
                        actual_err,
                        tc.name
                    );
                }
            }
        }

        #[derive(Debug)]
        struct ParseHeadersTestCase {
            name: String,
            input_str: String,
            expected_method: String,
            expected_path: String,
            expected_query_params: HashMap<String, String>,
            expected_protocol: String,
            expected_protocol_version: String,
            expected_headers: HttpRequestHeaders,
        }

        #[test]
        fn test_parse_headers() {
            let test_cases = vec![
                ParseHeadersTestCase {
                    name: "GET with query params and standard headers".into(),
                    input_str: "GET /search?q=rust&lang=en HTTP/1.1\r\n\
    Host: example.com\r\n\
    Content-Type: text/plain\r\n\
    Connection: keep-alive\r\n\
    Accept-Encoding: gzip, deflate\r\n\r\n"
                        .into(),
                    expected_method: "GET".into(),
                    expected_path: "/search".into(),
                    expected_query_params: HashMap::from([
                        ("q".into(), "rust".into()),
                        ("lang".into(), "en".into()),
                    ]),
                    expected_protocol: "HTTP".into(),
                    expected_protocol_version: "1.1".into(),
                    expected_headers: HttpRequestHeaders {
                        host: "example.com".into(),
                        content_type: "text/plain".into(),
                        connection: "keep-alive".into(),
                        accepted_encodings: vec!["gzip".into(), "deflate".into()],
                        additional_headers: HashMap::new(),
                    },
                },
                ParseHeadersTestCase {
                    name: "POST with extra headers".into(),
                    input_str: "POST /submit HTTP/2.0\r\n\
    Host: foo.test\r\n\
    Content-Type: application/json\r\n\
    X-Custom-Header: Value123\r\n\
    Another-One: Yes\r\n\r\n"
                        .into(),
                    expected_method: "POST".into(),
                    expected_path: "/submit".into(),
                    expected_query_params: HashMap::new(),
                    expected_protocol: "HTTP".into(),
                    expected_protocol_version: "2.0".into(),
                    expected_headers: HttpRequestHeaders {
                        host: "foo.test".into(),
                        content_type: "application/json".into(),
                        connection: "".into(),
                        accepted_encodings: vec![],
                        additional_headers: HashMap::from([
                            ("X-Custom-Header".into(), "Value123".into()),
                            ("Another-One".into(), "Yes".into()),
                        ]),
                    },
                },
                ParseHeadersTestCase {
                    name: "request line only".into(),
                    input_str: "GET /index.html HTTP/1.1\r\n\r\n".into(),
                    expected_method: "GET".into(),
                    expected_path: "/index.html".into(),
                    expected_query_params: HashMap::new(),
                    expected_protocol: "HTTP".into(),
                    expected_protocol_version: "1.1".into(),
                    expected_headers: HttpRequestHeaders {
                        host: "".into(),
                        content_type: "".into(),
                        connection: "".into(),
                        accepted_encodings: vec![],
                        additional_headers: HashMap::new(),
                    },
                },
                ParseHeadersTestCase {
                    name: "host and connection only".into(),
                    input_str: "HEAD /status HTTP/1.0\r\n\
                Host: status.local\r\n\
                Connection: close\r\n\r\n"
                        .into(),
                    expected_method: "HEAD".into(),
                    expected_path: "/status".into(),
                    expected_query_params: HashMap::new(),
                    expected_protocol: "HTTP".into(),
                    expected_protocol_version: "1.0".into(),
                    expected_headers: HttpRequestHeaders {
                        host: "status.local".into(),
                        content_type: "".into(),
                        connection: "close".into(),
                        accepted_encodings: vec![],
                        additional_headers: HashMap::new(),
                    },
                },
                ParseHeadersTestCase {
                    name: "accept-encoding with extra spaces".into(),
                    input_str: "GET /gzip HTTP/1.1\r\n\
                Host: enc.test\r\n\
                Accept-Encoding:  gzip ,  br , deflate  \r\n\r\n"
                        .into(),
                    expected_method: "GET".into(),
                    expected_path: "/gzip".into(),
                    expected_query_params: HashMap::new(),
                    expected_protocol: "HTTP".into(),
                    expected_protocol_version: "1.1".into(),
                    expected_headers: HttpRequestHeaders {
                        host: "enc.test".into(),
                        content_type: "".into(),
                        connection: "".into(),
                        accepted_encodings: vec!["gzip".into(), "br".into(), "deflate".into()],
                        additional_headers: HashMap::new(),
                    },
                },
                ParseHeadersTestCase {
                    name: "extra custom header".into(),
                    input_str: "GET /x HTTP/1.1\r\n\
                Host: x.com\r\n\
                X-Request-ID: abc-123\r\n\r\n"
                        .into(),
                    expected_method: "GET".into(),
                    expected_path: "/x".into(),
                    expected_query_params: HashMap::new(),
                    expected_protocol: "HTTP".into(),
                    expected_protocol_version: "1.1".into(),
                    expected_headers: HttpRequestHeaders {
                        host: "x.com".into(),
                        content_type: "".into(),
                        connection: "".into(),
                        accepted_encodings: vec![],
                        additional_headers: HashMap::from([(
                            "X-Request-ID".into(),
                            "abc-123".into(),
                        )]),
                    },
                },
                ParseHeadersTestCase {
                    name: "full headers with query string".into(),
                    input_str: "POST /submit?form=feedback&lang=zh HTTP/1.1\r\n\
                Host: forms.io\r\n\
                Content-Type: application/x-www-form-urlencoded\r\n\
                Connection: keep-alive\r\n\
                Accept-Encoding: gzip\r\n\
                X-Forwarded-For: 192.0.2.1\r\n\r\n"
                        .into(),
                    expected_method: "POST".into(),
                    expected_path: "/submit".into(),
                    expected_query_params: HashMap::from([
                        ("form".into(), "feedback".into()),
                        ("lang".into(), "zh".into()),
                    ]),
                    expected_protocol: "HTTP".into(),
                    expected_protocol_version: "1.1".into(),
                    expected_headers: HttpRequestHeaders {
                        host: "forms.io".into(),
                        content_type: "application/x-www-form-urlencoded".into(),
                        connection: "keep-alive".into(),
                        accepted_encodings: vec!["gzip".into()],
                        additional_headers: HashMap::from([(
                            "X-Forwarded-For".into(),
                            "192.0.2.1".into(),
                        )]),
                    },
                },
            ];

            for tc in test_cases {
                let parser = HttpParser::new();
                let mut req = HttpRequest::default();
                let req = parser.parse_headers(&tc.input_str, &mut req);

                assert_eq!(
                    req.method, tc.expected_method,
                    "Method mismatch in: {}",
                    tc.name
                );
                assert_eq!(req.path, tc.expected_path, "Path mismatch in: {}", tc.name);
                assert_eq!(
                    req.query_params, tc.expected_query_params,
                    "Query params mismatch in: {}",
                    tc.name
                );
                assert_eq!(
                    req.protocol, tc.expected_protocol,
                    "Protocol mismatch in: {}",
                    tc.name
                );
                assert_eq!(
                    req.protocol_version, tc.expected_protocol_version,
                    "Protocol version mismatch in: {}",
                    tc.name
                );
                assert_eq!(
                    req.headers, tc.expected_headers,
                    "Header mismatch in: {}",
                    tc.name
                );
            }
        }
    }

    /* Test cases for the HTTP responser. */
    mod responser_tests {
        use super::*;
        use std::io::Write;
        use tempfile::NamedTempFile;

        fn base_response() -> HttpResponse {
            HttpResponse {
                protocol: "HTTP".into(),
                protocol_version: "1.1".into(),
                status_code: 200,
                status_text: "OK".into(),
                ..Default::default()
            }
        }

        #[test]
        fn test_text_valid_utf8() {
            let mut res = base_response();
            res.response_data = ResponseData::TEXT {
                text: b"Hello, world!".to_vec(),
            };

            let output = res.response_data().unwrap();
            let expected = "HTTP/1.1 200 OK\r\nContent-Type: text/plain\r\nContent-Length: 13\r\n\r\nHello, world!";
            assert_eq!(output, expected);
        }

        #[test]
        fn test_text_invalid_utf8() {
            let mut res = base_response();
            res.response_data = ResponseData::TEXT {
                text: vec![0xff, 0xfe, 0xfd], // invalid UTF-8
            };

            let err = res.response_data().unwrap_err();
            assert!(
                err.to_string()
                    .contains("unable to turn u8 vector into a string")
            );
        }

        #[test]
        fn test_json_valid() {
            let mut res = base_response();
            let raw_json = br#"{"name": "ChatGPT", "status": "ok"}"#.to_vec();
            res.response_data = ResponseData::JSON { body: raw_json };

            let output = res.response_data().unwrap();

            let pretty_json = "{\n  \"name\": \"ChatGPT\",\n  \"status\": \"ok\"\n}";
            let expected = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{}",
                pretty_json.len(),
                pretty_json
            );

            assert_eq!(output, expected);
        }

        #[test]
        fn test_json_invalid_json_structure() {
            let mut res = base_response();
            let invalid_json = br#"{"name": "ChatGPT""#.to_vec(); // Missing closing brace
            res.response_data = ResponseData::JSON { body: invalid_json };

            let err = res.response_data().unwrap_err();
            assert!(err.to_string().contains("Invalid JSON"));
        }

        #[test]
        fn test_json_invalid_utf8() {
            let mut res = base_response();
            res.response_data = ResponseData::JSON {
                body: vec![0xff, 0xfe],
            };

            let err = res.response_data().unwrap_err();
            assert!(
                err.to_string()
                    .contains("Unable to turn u8 vector into a UTF-8 string")
            );
        }

        #[test]
        fn test_file_success() {
            let mut temp_file = NamedTempFile::new().unwrap();
            write!(temp_file, "file response body").unwrap();
            let path = temp_file.path().to_str().unwrap().to_string();

            let mut res = base_response();
            res.response_data = ResponseData::FILE { file_name: path };

            let output = res.response_data().unwrap();
            println!("{}", output);
            assert!(output.contains("file response body"));
            assert!(output.contains("Content-Type: text/html"));
            assert!(output.contains("Content-Length: 18"));
        }

        #[test]
        fn test_file_not_found() {
            let mut res = base_response();
            res.response_data = ResponseData::FILE {
                file_name: "nonexistent_file.txt".into(),
            };

            let err = res.response_data().unwrap_err();
            assert!(err.to_string().contains("No such file"));
        }
    }
}
