mod common;

use common::zip_bytes;
use squall::net::{Http, WebHttp};
use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::net::TcpListener;
use std::thread;
use tempfile::tempdir;

#[test]
fn download_writes_the_body_to_disk() {
    let body = zip_bytes(&[("a.txt", &[7u8; 100_000])]);
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}/pack", listener.local_addr().unwrap());
    let served = body.clone();
    thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        let mut reader = BufReader::new(stream.try_clone().unwrap());
        let mut line = String::new();
        while line != "\r\n" {
            line.clear();
            reader.read_line(&mut line).unwrap();
        }
        let head = format!(
            "HTTP/1.1 200 OK\r\nContent-Length: {}\r\n\r\n",
            served.len()
        );
        stream.write_all(head.as_bytes()).unwrap();
        stream.write_all(&served).unwrap();
    });
    let root = tempdir().unwrap();
    let dest = root.path().join("pack.zip");
    WebHttp::new().download(&url, &dest).unwrap();
    assert_eq!(fs::read(dest).unwrap(), body);
}
