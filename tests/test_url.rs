//! `url` feature: read LAS files over HTTP from a local std::net server.
#![cfg(feature = "url")]

mod common;
use common::*;

use std::io::{Read, Write};
use std::net::TcpListener;
use std::thread;

use lasio_rs::{LasFile, ReadOptions};

/// Serve `routes` (path -> (status line, body bytes)) for `n` connections.
fn serve(
    routes: Vec<(&'static str, &'static str, Vec<u8>)>,
    n: usize,
) -> (String, thread::JoinHandle<()>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let handle = thread::spawn(move || {
        for _ in 0..n {
            let (mut stream, _) = listener.accept().unwrap();
            let mut req = Vec::new();
            let mut buf = [0u8; 1024];
            while !req.windows(4).any(|w| w == b"\r\n\r\n") {
                let k = stream.read(&mut buf).unwrap();
                if k == 0 {
                    break;
                }
                req.extend_from_slice(&buf[..k]);
            }
            let first = String::from_utf8_lossy(&req);
            let path = first.split_whitespace().nth(1).unwrap_or("/").to_string();
            let (status, body) = routes
                .iter()
                .find(|(p, _, _)| *p == path)
                .map(|(_, s, b)| (*s, b.clone()))
                .unwrap_or(("404 Not Found", b"nope".to_vec()));
            let head = format!(
                "HTTP/1.1 {status}\r\nContent-Type: text/plain\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                body.len()
            );
            stream.write_all(head.as_bytes()).unwrap();
            stream.write_all(&body).unwrap();
        }
    });
    (base, handle)
}

#[test]
fn read_url_matches_reading_the_file() {
    let bytes = std::fs::read(egfn("sample.las")).unwrap();
    let (base, h) = serve(vec![("/sample.las", "200 OK", bytes)], 3);
    let local = read("sample.las");
    let url = format!("{base}/sample.las");

    let a = LasFile::read_url(&url).unwrap();
    // read / read_with accept URLs too (lasio.read(str starting with http))
    let b = LasFile::read(&url).unwrap();
    let c = lasio_rs::read_url(&url).unwrap();
    h.join().unwrap();
    for las in [&a, &b, &c] {
        assert_eq!(las.curves.len(), local.curves.len());
        assert_eq!(las.well["WELL"].value, local.well["WELL"].value);
        assert_eq!(las["DT"].get(3), local["DT"].get(3));
    }
}

#[test]
fn read_url_decodes_like_a_file_and_honours_options() {
    let raw = std::fs::read(egfn("encodings_iso88591.las")).unwrap();
    let (base, h) = serve(vec![("/enc.las", "200 OK", raw)], 1);
    let las = LasFile::read_url_with(
        &format!("{base}/enc.las"),
        &ReadOptions::new().autodetect_encoding(true),
    )
    .unwrap();
    h.join().unwrap();
    assert_eq!(las.encoding.as_deref(), Some("ISO-8859-1"));
}

#[test]
fn read_url_http_error_is_an_error() {
    let (base, h) = serve(vec![], 1);
    let err = LasFile::read_url(&format!("{base}/missing.las")).unwrap_err();
    h.join().unwrap();
    assert!(matches!(err, lasio_rs::LasError::Io(_)), "{err}");
}
