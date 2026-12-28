//! `dev-server <dist directory> <data directory> [port]`
//!
//! Lets the interface run in an ordinary browser against the real core, for
//! development and end-to-end tests. It listens on the loopback address only
//! and requires a custom header, so that other web pages cannot call it.

use std::fs;
use std::io::Read;
use std::path::{Component, Path, PathBuf};
use std::sync::Arc;
use std::thread;

use anyhow::{Context, anyhow};
use application_core::{App, Reply};
use tiny_http::{Header, Method, Request, Response, Server};

const MAX_UPLOAD: u64 = 300 * 1024 * 1024;

fn header(name: &str, value: &str) -> Header {
    Header::from_bytes(name.as_bytes(), value.as_bytes()).expect("static header")
}

fn percent_decode(s: &str) -> Option<String> {
    let mut out = Vec::with_capacity(s.len());
    let mut bytes = s.bytes();
    while let Some(b) = bytes.next() {
        if b == b'%' {
            let hex = [bytes.next()?, bytes.next()?];
            out.push(u8::from_str_radix(std::str::from_utf8(&hex).ok()?, 16).ok()?);
        } else {
            out.push(b);
        }
    }
    String::from_utf8(out).ok()
}

fn mime(path: &Path) -> &'static str {
    match path.extension().and_then(|e| e.to_str()) {
        Some("html") => "text/html; charset=utf-8",
        Some("js") => "text/javascript",
        Some("css") => "text/css",
        Some("svg") => "image/svg+xml",
        Some("woff2") => "font/woff2",
        _ => "application/octet-stream",
    }
}

fn serve_file(request: Request, dist: &Path) -> std::io::Result<()> {
    let path = request.url().split('?').next().unwrap_or("/").trim_start_matches('/').to_string();
    let relative = Path::new(if path.is_empty() { "index.html" } else { &path });
    let safe = relative.components().all(|c| matches!(c, Component::Normal(_)));
    match safe.then(|| fs::read(dist.join(relative)).ok()).flatten() {
        Some(bytes) => {
            request.respond(Response::from_data(bytes).with_header(header("Content-Type", mime(relative))))
        }
        None => request.respond(Response::empty(404)),
    }
}

fn serve_api(mut request: Request, app: &App, op: String) -> std::io::Result<()> {
    let args = request
        .headers()
        .iter()
        .find(|h| h.field.equiv("x-floorconvert-args"))
        .and_then(|h| percent_decode(h.value.as_str()))
        .and_then(|s| serde_json::from_str(&s).ok());
    let Some(args) = args else { return request.respond(Response::empty(403)) };
    let mut payload = Vec::new();
    request.as_reader().take(MAX_UPLOAD).read_to_end(&mut payload)?;
    match app.dispatch(&op, &args, payload) {
        Ok(Reply::Json(v)) => request.respond(
            Response::from_string(v.to_string()).with_header(header("Content-Type", "application/json")),
        ),
        Ok(Reply::Bytes(b)) => request
            .respond(Response::from_data(b).with_header(header("Content-Type", "application/octet-stream"))),
        Err(message) => request.respond(Response::from_string(message).with_status_code(400)),
    }
}

fn main() -> anyhow::Result<()> {
    let mut args = std::env::args().skip(1);
    let dist = PathBuf::from(args.next().context("missing dist directory")?);
    let data = PathBuf::from(args.next().context("missing data directory")?);
    let port: u16 = args.next().map_or(Ok(4820), |p| p.parse())?;
    let server = Server::http(("127.0.0.1", port)).map_err(|e| anyhow!("{e}"))?;
    let app = Arc::new(App::new(data));
    println!("http://127.0.0.1:{port}");
    for request in server.incoming_requests() {
        let (app, dist) = (Arc::clone(&app), dist.clone());
        thread::spawn(move || {
            let op = request.url().strip_prefix("/api/").map(str::to_string);
            let result = match op {
                Some(op) if *request.method() == Method::Post => serve_api(request, &app, op),
                _ => serve_file(request, &dist),
            };
            if let Err(e) = result {
                eprintln!("{e}");
            }
        });
    }
    Ok(())
}
