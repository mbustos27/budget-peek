//! The window: a small web server on 127.0.0.1 that only this computer can reach.
//! It refuses any request whose Host is not this server. API requests need this window's own Origin (when the browser
//! sends one) and the X-Payback header, which another site's page cannot add.

use super::{model::Action, store};
use serde_json::{json, Value};
use std::io::Read;
use std::path::PathBuf;

pub const PORT: u16 = 8795;
const INDEX: &str = include_str!("../../assets/payback/index.html");
const CSS: &str = include_str!("../../assets/payback/app.css");
const JS: &str = include_str!("../../assets/payback/app.js");
const CSP: &str = "default-src 'none'; script-src 'self'; style-src 'self'; img-src 'self' data:; connect-src 'self'; base-uri 'none'; form-action 'none'; frame-ancestors 'none'";
const MAX_BODY: u64 = 16 * 1024;

pub struct Req<'a> {
    pub method: &'a str,
    pub url: &'a str,
    pub host: Option<&'a str>,
    pub origin: Option<&'a str>,
    pub marker: Option<&'a str>,
    pub body: &'a str,
}

pub struct Reply {
    pub status: u16,
    pub content_type: &'static str,
    pub body: String,
    /// Stop the server after this reply.
    pub close: bool,
}

fn reply(status: u16, content_type: &'static str, body: impl Into<String>) -> Reply {
    Reply {
        status,
        content_type,
        body: body.into(),
        close: false,
    }
}

fn api(status: u16, v: Value) -> Reply {
    reply(status, "application/json; charset=utf-8", v.to_string())
}

pub struct App {
    pub port: u16,
    pub dir: PathBuf,
}

impl App {
    fn own(&self, value: &str, prefix: &str) -> bool {
        ["127.0.0.1", "localhost"]
            .iter()
            .any(|h| value.eq_ignore_ascii_case(&format!("{prefix}{h}:{}", self.port)))
    }

    pub fn route(&self, r: &Req) -> Reply {
        const TEXT: &str = "text/plain; charset=utf-8";
        if !r.host.is_some_and(|h| self.own(h, "")) {
            return reply(421, TEXT, "This server answers only http://127.0.0.1 on its own port.");
        }
        let path = r.url.split('?').next().unwrap_or("/");
        match (r.method, path) {
            ("GET", "/") => return reply(200, "text/html; charset=utf-8", INDEX),
            ("GET", "/app.css") => return reply(200, "text/css; charset=utf-8", CSS),
            ("GET", "/app.js") => return reply(200, "text/javascript; charset=utf-8", JS),
            ("GET", "/api/ledger") | ("POST", "/api/do" | "/api/undo" | "/api/close") => {}
            ("GET" | "POST", _) => return reply(404, TEXT, "Not found."),
            _ => return reply(405, TEXT, "Method not allowed."),
        }
        if r.origin.is_some_and(|o| !self.own(o, "http://")) || r.marker != Some("1") {
            return api(
                403,
                json!({ "error": "Refused: API requests are answered only for this window's own page." }),
            );
        }
        let today = chrono::Local::now().date_naive();
        let said = match path {
            "/api/close" => {
                return Reply {
                    close: true,
                    ..api(200, json!({ "closed": true }))
                }
            }
            "/api/undo" => store::undo(&self.dir),
            "/api/do" => serde_json::from_str::<Action>(r.body)
                .map_err(|e| format!("The request was not understood: {e}"))
                .and_then(|a| super::change(&self.dir, |l| l.act(a, today))),
            _ => Ok(String::new()),
        };
        match said {
            Err(e) => api(400, json!({ "error": e })),
            Ok(said) => match store::load(&self.dir).and_then(|l| Ok((l, store::purchases(&self.dir)?))) {
                Ok((l, bought)) => api(
                    200,
                    json!({ "version": env!("CARGO_PKG_VERSION"), "said": said, "ledger": l.page(today), "purchases": bought }),
                ),
                Err(e) => api(500, json!({ "error": e })),
            },
        }
    }
}

/// Serves the window until Ctrl+C or the window's Close button.
pub fn serve(port: u16, open: bool) -> Result<(), String> {
    let url = format!("http://127.0.0.1:{port}/");
    let server = tiny_http::Server::http(("127.0.0.1", port))
        .map_err(|e| format!("Port {port} on 127.0.0.1 is not available ({e}). If the window is already running, it is at {url}"))?;
    println!("Who owes you: {url}  (Ctrl+C or the Close button stops it)");
    if open {
        let run = if cfg!(windows) { "explorer" } else { "xdg-open" };
        if std::process::Command::new(run).arg(&url).spawn().is_err() {
            println!("The browser did not open. The window is at {url}");
        }
    }
    let app = App {
        port,
        dir: store::data_dir(),
    };
    for mut req in server.incoming_requests() {
        let mut body = String::new();
        let read = req.as_reader().take(MAX_BODY).read_to_string(&mut body);
        let header = |name: &str| {
            let h = req.headers().iter().find(|h| h.field.as_str().as_str().eq_ignore_ascii_case(name));
            h.map(|h| h.value.as_str().to_string())
        };
        let (host, origin, marker) = (header("Host"), header("Origin"), header("X-Payback"));
        let out = match read {
            Err(_) => reply(400, "text/plain; charset=utf-8", "The request could not be read."),
            Ok(_) => app.route(&Req {
                method: req.method().as_str(),
                url: req.url(),
                host: host.as_deref(),
                origin: origin.as_deref(),
                marker: marker.as_deref(),
                body: &body,
            }),
        };
        let mut resp = tiny_http::Response::from_string(out.body).with_status_code(out.status);
        for (k, v) in [
            ("Content-Type", out.content_type),
            ("Content-Security-Policy", CSP),
            ("X-Content-Type-Options", "nosniff"),
            ("Cache-Control", "no-store"),
            ("Referrer-Policy", "no-referrer"),
            ("X-Frame-Options", "DENY"),
            ("Cross-Origin-Opener-Policy", "same-origin"),
            ("Cross-Origin-Resource-Policy", "same-origin"),
        ] {
            if let Ok(h) = tiny_http::Header::from_bytes(k.as_bytes(), v.as_bytes()) {
                resp.add_header(h);
            }
        }
        let _ = req.respond(resp);
        if out.close {
            println!("Window closed.");
            return Ok(());
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn req<'a>(method: &'a str, url: &'a str, body: &'a str) -> Req<'a> {
        Req {
            method,
            url,
            host: Some("127.0.0.1:8795"),
            origin: Some("http://127.0.0.1:8795"),
            marker: Some("1"),
            body,
        }
    }

    #[test]
    fn the_window_changes_and_undoes_and_strangers_are_refused() {
        let a = App {
            port: PORT,
            dir: std::env::temp_dir().join(format!("payback-ui-{}", std::process::id())),
        };
        let add = r#"{"do":"owe","who":"Sam","amount":"40","what":"lunch","date":null}"#;
        for (r, want) in [
            (
                Req {
                    host: Some("evil.example:8795"),
                    ..req("GET", "/", "")
                },
                421,
            ),
            (
                Req {
                    host: None,
                    ..req("GET", "/", "")
                },
                421,
            ),
            (
                Req {
                    origin: Some("https://evil.example"),
                    ..req("POST", "/api/do", add)
                },
                403,
            ),
            (
                Req {
                    marker: None,
                    ..req("POST", "/api/do", add)
                },
                403,
            ),
            (
                Req {
                    marker: None,
                    ..req("GET", "/api/ledger", "")
                },
                403,
            ),
            (req("GET", "/api/do", add), 404),
            (req("POST", "/api/do", r#"{"do":"owe","who":"Sam","amount":"x","what":""}"#), 400),
        ] {
            assert_eq!(a.route(&r).status, want, "{} {}", r.method, r.url);
        }
        let open = |r: Reply| serde_json::from_str::<Value>(&r.body).unwrap()["ledger"]["open_cents"].clone();
        assert_eq!(open(a.route(&req("GET", "/api/ledger", ""))), 0, "nothing refused was saved");
        assert_eq!(open(a.route(&req("POST", "/api/do", add))), 4000);
        assert_eq!(open(a.route(&req("POST", "/api/undo", ""))), 0);
        assert_eq!(open(a.route(&req("POST", "/api/undo", ""))), 4000);
        assert!(a.route(&req("POST", "/api/close", "")).close);
        let _ = std::fs::remove_dir_all(&a.dir);
    }
}
