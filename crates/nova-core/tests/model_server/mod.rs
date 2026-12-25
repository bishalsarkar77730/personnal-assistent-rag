#![allow(dead_code)]

use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde_json::{Value, json};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};

#[derive(Clone, Copy, PartialEq)]
pub enum End {
    Clean,
    Abort,
    Hang,
}

pub struct Reply {
    pub status: u16,
    pub headers: String,
    pub chunks: Vec<Vec<u8>>,
    pub end: End,
}

impl Reply {
    pub fn raw(status: u16, chunks: Vec<Vec<u8>>, end: End) -> Self {
        Self { status, headers: String::new(), chunks, end }
    }
    pub fn error(status: u16, body: Value) -> Self {
        Self::raw(status, vec![body.to_string().into_bytes()], End::Clean)
    }
    pub fn ndjson(lines: &[Value], end: End) -> Self {
        Self::raw(200, lines.iter().map(|l| format!("{l}\n").into_bytes()).collect(), end)
    }
    pub fn sse(events: &[Value], end: End) -> Self {
        Self::raw(200, events.iter().map(|e| format!("data: {e}\r\n\r\n").into_bytes()).collect(), end)
    }
    pub fn header(mut self, line: &str) -> Self {
        self.headers.push_str(line);
        self.headers.push_str("\r\n");
        self
    }
}

#[derive(Clone)]
pub struct Seen {
    pub line: String,
    pub headers: String,
    pub body: Value,
}

pub struct Mock {
    pub url: String,
    pub seen: Arc<Mutex<Vec<Seen>>>,
}

impl Mock {
    pub async fn start(replies: Vec<Reply>) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        let seen = Arc::new(Mutex::new(Vec::new()));
        let log = seen.clone();
        tokio::spawn(async move {
            let mut replies = replies.into_iter();
            while let Ok((socket, _)) = listener.accept().await {
                let reply = replies.next().unwrap_or_else(|| Reply::error(418, json!({"error": "unscripted request"})));
                tokio::spawn(serve(socket, reply, log.clone()));
            }
        });
        Self { url, seen }
    }

    pub fn seen(&self) -> Vec<Seen> {
        self.seen.lock().unwrap().clone()
    }

    pub fn count(&self) -> usize {
        self.seen.lock().unwrap().len()
    }
}

async fn serve(mut socket: TcpStream, reply: Reply, log: Arc<Mutex<Vec<Seen>>>) {
    let mut data = Vec::new();
    let mut block = [0u8; 4096];
    let head_end = loop {
        if let Some(at) = data.windows(4).position(|w| w == b"\r\n\r\n") {
            break at + 4;
        }
        match socket.read(&mut block).await {
            Ok(n) if n > 0 => data.extend_from_slice(&block[..n]),
            _ => return,
        }
    };
    let head = String::from_utf8(data[..head_end].to_vec()).unwrap();
    let (line, headers) = head.split_once("\r\n").unwrap();
    let headers = headers.to_lowercase();
    let length: usize = headers.lines().find_map(|l| l.strip_prefix("content-length:")).map_or(0, |v| v.trim().parse().unwrap());
    while data.len() < head_end + length {
        let n = socket.read(&mut block).await.unwrap();
        assert!(n > 0);
        data.extend_from_slice(&block[..n]);
    }
    let body = serde_json::from_slice(&data[head_end..]).unwrap_or(Value::Null);
    let original_headers = head.split_once("\r\n").unwrap().1.to_string();
    log.lock().unwrap().push(Seen { line: line.to_string(), headers: original_headers, body });

    let head = format!("HTTP/1.1 {} Mock\r\n{}transfer-encoding: chunked\r\nconnection: close\r\n\r\n", reply.status, reply.headers);
    let _ = socket.write_all(head.as_bytes()).await;
    for chunk in reply.chunks {
        let _ = socket.write_all(format!("{:x}\r\n", chunk.len()).as_bytes()).await;
        let _ = socket.write_all(&chunk).await;
        let _ = socket.write_all(b"\r\n").await;
        let _ = socket.flush().await;
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    match reply.end {
        End::Clean => {
            let _ = socket.write_all(b"0\r\n\r\n").await;
            let _ = socket.shutdown().await;
        }
        End::Abort => {}
        End::Hang => tokio::time::sleep(Duration::from_secs(30)).await,
    }
}

pub async fn refused_url() -> String {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    format!("http://{}", listener.local_addr().unwrap())
}
