//! Reading a response body without trusting the length it declares.

use std::io;

use futures::AsyncReadExt as _;
use gpui_kit::http_client::{AsyncBody, Response, http::header};

/// The body, unless it is longer than `limit` bytes: refused at once when it says so,
/// else as soon as more than that has arrived.
pub async fn read_limited(response: Response<AsyncBody>, limit: u64) -> io::Result<Vec<u8>> {
    let too_large = || {
        io::Error::new(
            io::ErrorKind::InvalidData,
            format!(
                "the response is larger than the {} MB tbis accepts",
                limit >> 20
            ),
        )
    };
    let declared = response
        .headers()
        .get(header::CONTENT_LENGTH)
        .and_then(|value| value.to_str().ok()?.parse::<u64>().ok());
    if declared.is_some_and(|length| length > limit) {
        return Err(too_large());
    }
    let mut bytes = Vec::new();
    response
        .into_body()
        .take(limit.saturating_add(1))
        .read_to_end(&mut bytes)
        .await?;
    if bytes.len() as u64 > limit {
        return Err(too_large());
    }
    Ok(bytes)
}

#[cfg(test)]
mod tests {
    use super::read_limited;
    use futures::executor::block_on;
    use gpui_kit::http_client::{AsyncBody, Response};

    fn response(declared: Option<u64>, body: &str) -> Response<AsyncBody> {
        let mut builder = Response::builder();
        if let Some(length) = declared {
            builder = builder.header("Content-Length", length);
        }
        builder.body(AsyncBody::from(body.to_string())).unwrap()
    }

    #[test]
    fn a_body_within_the_limit_is_read_whole() {
        for declared in [None, Some(5)] {
            let bytes = block_on(read_limited(response(declared, "12345"), 5)).unwrap();
            assert_eq!(bytes, b"12345");
        }
    }

    #[test]
    fn a_longer_body_is_refused_whatever_it_declares() {
        for declared in [None, Some(2), Some(100)] {
            let err = block_on(read_limited(response(declared, "123456"), 5)).unwrap_err();
            assert_eq!(err.kind(), std::io::ErrorKind::InvalidData);
        }
    }
}
