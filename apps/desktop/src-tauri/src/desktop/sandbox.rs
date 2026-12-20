use rcord_proto::plugins::{sandbox_document, sandbox_headers, SANDBOX_DESKTOP_ANCESTORS};
use tauri::http::header::{HeaderName, HeaderValue};
use tauri::http::{Method, Request, Response, StatusCode};

fn refused() -> Response<Vec<u8>> {
    let mut response = Response::new(Vec::new());
    *response.status_mut() = StatusCode::NOT_FOUND;
    response
}

pub fn respond(request: &Request<Vec<u8>>) -> Response<Vec<u8>> {
    if request.method() != Method::GET || request.uri().path() != "/" {
        return refused();
    }
    let mut response = Response::new(sandbox_document().as_bytes().to_vec());
    for (name, value) in sandbox_headers(SANDBOX_DESKTOP_ANCESTORS) {
        let Ok(value) = HeaderValue::from_str(&value) else {
            return refused();
        };
        response
            .headers_mut()
            .insert(HeaderName::from_static(name), value);
    }
    response
}
