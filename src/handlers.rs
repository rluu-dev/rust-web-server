use crate::{HttpRequest, HttpResponse, ResponseData};

// Handler is a convenience type to wrap around handler functions.
pub type Handler = dyn Fn(HttpRequest) -> HttpResponse + Send + Sync;

pub fn text_handler(_: HttpRequest) -> HttpResponse {
    println!("inside the text handler");
    let mut res = HttpResponse::default();
    res.status_code = 200;
    res.response_data = ResponseData::TEXT {
        text: "hello world this is a text handler".into(),
    };
    res
}

pub fn json_handler(req: HttpRequest) -> HttpResponse {
    let mut res = HttpResponse::default();
    println!("{:?}", req.body);
    res.status_code = 201;
    res.response_data = ResponseData::JSON {
        body: br#"{"message": "Hello, world!", "status": "success"}"#.into(),
    };
    res
}

pub fn file_handler(_: HttpRequest) -> HttpResponse {
    let mut res = HttpResponse::default();
    res.status_code = 200;
    res.response_data = ResponseData::FILE {
        file_name: "./static/html/index.html".into(),
    };
    res
}
