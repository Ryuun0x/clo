use std::io;

use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};

const HEAD_MAX: usize = 16 * 1024;
const BODY_MAX: usize = 256 * 1024;

#[derive(Debug, Default)]
pub struct Request {
    pub method: String,
    pub path: String,
    headers: Vec<(String, String)>,
    pub body: Vec<u8>,
}

impl Request {
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(n, _)| n == name)
            .map(|(_, v)| v.as_str())
    }
}

fn head(text: &str) -> Option<Request> {
    let mut lines = text.split("\r\n");
    let mut first = lines.next()?.split(' ');
    let (method, path) = (first.next()?.to_owned(), first.next()?.to_owned());
    let headers = lines
        .filter(|l| !l.is_empty())
        .map(|l| {
            let (name, value) = l.split_once(':')?;
            Some((name.to_ascii_lowercase(), value.trim().to_owned()))
        })
        .collect::<Option<_>>()?;
    Some(Request {
        method,
        path,
        headers,
        body: Vec::new(),
    })
}

pub async fn read_head(stream: &mut (impl AsyncRead + Unpin)) -> Result<Request, u16> {
    let mut data = Vec::new();
    let end = loop {
        if let Some(at) = data.windows(4).position(|w| w == b"\r\n\r\n") {
            break at;
        }
        if data.len() > HEAD_MAX {
            return Err(431);
        }
        if stream.read_buf(&mut data).await.map_err(|_| 400u16)? == 0 {
            return Err(400);
        }
    };
    let text = std::str::from_utf8(&data[..end]).map_err(|_| 400u16)?;
    let mut request = head(text).ok_or(400u16)?;
    request.body = data.split_off(end + 4);
    Ok(request)
}

pub async fn read_body(
    stream: &mut (impl AsyncRead + Unpin),
    request: &mut Request,
) -> Result<(), u16> {
    let length: usize = request
        .header("content-length")
        .ok_or(411u16)?
        .parse()
        .map_err(|_| 400u16)?;
    if length > BODY_MAX {
        return Err(413);
    }
    while request.body.len() < length {
        if stream
            .read_buf(&mut request.body)
            .await
            .map_err(|_| 400u16)?
            == 0
        {
            return Err(400);
        }
    }
    request.body.truncate(length);
    Ok(())
}

pub async fn reply(
    stream: &mut (impl AsyncWrite + Unpin),
    status: u16,
    body: &str,
) -> io::Result<()> {
    let head = format!(
        "HTTP/1.1 {status} \r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        body.len()
    );
    stream.write_all(head.as_bytes()).await?;
    stream.write_all(body.as_bytes()).await?;
    stream.shutdown().await
}
