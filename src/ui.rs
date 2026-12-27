//! The window: a small web server on 127.0.0.1 that only this computer can reach.
//! - it binds to 127.0.0.1 only and refuses any request whose Host is not this server;
//! - API requests need this window's own Origin (when the browser sends one) and the
//!   `X-Budget-Peek` header, which another site's page cannot add;
//! - the one thing it writes is which category a purchase is in, and only with this window's own Origin;
//!   numbers change through the command line. The page places everything with textContent.

use crate::{list, model, prices, sort, spend, store, trip};
use serde_json::{json, Value};
use std::io::Read;
use std::path::PathBuf;

pub const PORT: u16 = 8793;
const MARKER: &str = "X-Budget-Peek";
const INDEX: &str = include_str!("../assets/index.html");
const CSS: &str = include_str!("../assets/app.css");
pub const SCRIPTS: [(&str, &str); 6] = [
    ("/base.js", include_str!("../assets/base.js")),
    ("/top.js", include_str!("../assets/top.js")),
    ("/spend.js", include_str!("../assets/spend.js")),
    ("/list.js", include_str!("../assets/list.js")),
    ("/trip.js", include_str!("../assets/trip.js")),
    ("/app.js", include_str!("../assets/app.js")),
];
/// Changes with the page's own files, so a page that stayed open through an update can load itself again.
fn build() -> String {
    use std::hash::{DefaultHasher, Hash, Hasher};
    let mut h = DefaultHasher::new();
    (INDEX, CSS, SCRIPTS).hash(&mut h);
    format!("{:x}", h.finish())
}

const CSP: &str = "default-src 'none'; script-src 'self'; style-src 'self'; img-src 'self' data:; connect-src 'self'; base-uri 'none'; form-action 'none'; frame-ancestors 'none'";

#[derive(Debug, Clone, Copy, Default)]
pub struct Req<'a> {
    pub method: &'a str,
    pub url: &'a str,
    pub host: Option<&'a str>,
    pub origin: Option<&'a str>,
    pub marker: Option<&'a str>,
    pub body: &'a str,
}

#[derive(Debug, Clone)]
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

/// One change of the shopping list.
#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct Listed {
    at: i64,
    items: Vec<list::Item>,
}

impl App {
    fn own(&self, value: &str, prefix: &str) -> bool {
        let p = self.port;
        ["127.0.0.1", "localhost"]
            .iter()
            .any(|h| value.eq_ignore_ascii_case(&format!("{prefix}{h}:{p}")))
    }

    fn sort(&self, path: &str, body: &str) -> Result<(), String> {
        // With no data folder there is nothing to change, and a refused change must not make one.
        let _held = if self.dir.exists() { Some(store::lock(&self.dir)?) } else { None };
        if path == "/api/list" {
            let c: Listed = serde_json::from_str(body).map_err(|_| "The window sent something this version cannot read.".to_string())?;
            return list::put(&self.dir, c.items, c.at);
        }
        if path == "/api/price" {
            let t: prices::Typed =
                serde_json::from_str(body).map_err(|_| "The window sent something this version cannot read.".to_string())?;
            return prices::put(&self.dir, t, chrono::Local::now().date_naive());
        }
        if !sort::enabled(&self.dir) {
            return Err("Sorting from this window is off. `peek sorting on` turns it on.".into());
        }
        if path == "/api/unsort" {
            return sort::undo(&self.dir);
        }
        if path == "/api/split" {
            let c: sort::Cut = serde_json::from_str(body).map_err(|_| "The window sent something this version cannot read.".to_string())?;
            let b = store::load(&self.dir)?.unwrap_or_default();
            return sort::split(&self.dir, &c, &b.covered());
        }
        let m: sort::Move = serde_json::from_str(body).map_err(|_| "The window sent something this version cannot read.".to_string())?;
        let b = store::load(&self.dir)?.unwrap_or_default();
        sort::sort(&self.dir, &m, &b.covered())
    }

    pub fn route(&self, r: &Req) -> Reply {
        if !r.host.is_some_and(|h| self.own(h, "")) {
            return reply(
                421,
                "text/plain; charset=utf-8",
                "This server answers only http://127.0.0.1 on its own port.",
            );
        }
        let path = r.url.split('?').next().unwrap_or("/");
        if let Some((_, js)) = SCRIPTS.iter().find(|(p, _)| r.method == "GET" && *p == path) {
            return reply(200, "text/javascript; charset=utf-8", *js);
        }
        match (r.method, path) {
            ("GET", "/") => return reply(200, "text/html; charset=utf-8", INDEX),
            ("GET", "/app.css") => return reply(200, "text/css; charset=utf-8", CSS),
            ("GET", "/api/budget")
            | ("POST", "/api/payback" | "/api/close" | "/api/sort" | "/api/unsort" | "/api/split" | "/api/list" | "/api/price") => {}
            ("GET" | "POST", _) => return reply(404, "text/plain; charset=utf-8", "Not found."),
            _ => return reply(405, "text/plain; charset=utf-8", "Method not allowed."),
        }
        if r.origin.is_some_and(|o| !self.own(o, "http://")) || r.marker != Some("1") {
            return api(
                403,
                json!({ "error": "Refused: API requests are answered only for this window's own page." }),
            );
        }
        if path.ends_with("sort") || ["/api/split", "/api/list", "/api/price"].contains(&path) {
            // A browser always sends Origin with a POST; without one the caller is not this window.
            if r.origin.is_none() {
                return api(403, json!({ "error": "Refused: changes come only from this window's own page." }));
            }
            return match self.sort(path, r.body) {
                Ok(()) => api(200, json!({ "done": true })),
                Err(e) => api(400, json!({ "error": e })),
            };
        }
        if path == "/api/payback" {
            return match open_payback() {
                Ok(url) => api(200, json!({ "url": url })),
                Err(e) => api(500, json!({ "error": e })),
            };
        }
        if path == "/api/close" {
            return Reply {
                close: true,
                ..api(200, json!({ "closed": true }))
            };
        }
        match store::load(&self.dir).and_then(|b| Ok((b, spend::load(&self.dir)?, store::owed(&self.dir)?, list::load(&self.dir)?))) {
            Ok((b, s, owed, list)) => {
                let today = chrono::Local::now().date_naive();
                // Nothing saved yet: a made-up budget to look around in. It is not written anywhere.
                let sample = b.is_none() && s == spend::Spending::default();
                let sorts = b
                    .as_ref()
                    .filter(|_| s.through.is_some() && sort::enabled(&self.dir))
                    .map(|b| sort::categories(&s, &b.covered()));
                let list = if sample { list::sample() } else { list };
                let (prices, sets) = if sample {
                    (prices::sample(today), vec![])
                } else {
                    let sets = prices::sets(&self.dir, &list).unwrap_or_default();
                    (prices::load(&self.dir, &list).unwrap_or_default(), sets)
                };
                let trip = trip::load(&self.dir).ok().flatten().filter(|_| !sample);
                let budget = if sample {
                    Some(model::View {
                        owed_cents: 4_000,
                        ..model::page(&model::sample(today), &spend::sample(today), today)
                    })
                } else {
                    b.map(|b| model::View {
                        owed_cents: owed,
                        ..model::page(&b, &s, today)
                    })
                };
                api(
                    200,
                    json!({ "version": env!("CARGO_PKG_VERSION"), "build": build(), "sample": sample, "sorts": sorts, "prices": prices, "sets": sets, "trip": trip.as_ref().map(trip::view), "list": list, "budget": budget }),
                )
            }
            Err(e) => api(500, json!({ "error": e })),
        }
    }
}

/// Starts the "Who owes you" page in this process unless one is running already.
fn open_payback() -> Result<String, String> {
    use crate::payback::ui::{serve, PORT};
    let answers = || std::net::TcpStream::connect_timeout(&([127, 0, 0, 1], PORT).into(), std::time::Duration::from_millis(200)).is_ok();
    let url = format!("http://127.0.0.1:{PORT}/");
    if !answers() {
        std::thread::spawn(|| serve(PORT, false).unwrap_or_else(|e| eprintln!("{e}")));
        if !(0..60).any(|_| {
            std::thread::sleep(std::time::Duration::from_millis(50));
            answers()
        }) {
            return Err(format!("{url} did not start."));
        }
    }
    Ok(url)
}

fn headers() -> Vec<tiny_http::Header> {
    [
        ("Content-Security-Policy", CSP),
        ("X-Content-Type-Options", "nosniff"),
        ("Cache-Control", "no-store"),
        ("Referrer-Policy", "no-referrer"),
        ("X-Frame-Options", "DENY"),
        ("Cross-Origin-Opener-Policy", "same-origin"),
        ("Cross-Origin-Resource-Policy", "same-origin"),
    ]
    .iter()
    .filter_map(|(k, v)| tiny_http::Header::from_bytes(k.as_bytes(), v.as_bytes()).ok())
    .collect()
}

/// Serves the window until Ctrl+C or the window's Close button.
pub fn serve(port: u16, open: bool) -> Result<(), String> {
    let url = format!("http://127.0.0.1:{port}/");
    let server = tiny_http::Server::http(("127.0.0.1", port))
        .map_err(|e| format!("Port {port} on 127.0.0.1 is not available ({e}). If the window is already running, it is at {url}"))?;
    println!("budget-peek window: {url}  (Ctrl+C or the Close button stops it)");
    if open {
        open_url(&url);
    }
    let app = App {
        port,
        dir: store::data_dir(),
    };
    for mut req in server.incoming_requests() {
        // A move is a few hundred bytes. Anything longer is cut, and then refused as unreadable.
        let mut body = String::new();
        if req.method() == &tiny_http::Method::Post {
            let _ = req.as_reader().take(4096).read_to_string(&mut body);
        }
        let header = |name: &str| {
            req.headers()
                .iter()
                .find(|h| h.field.as_str().as_str().eq_ignore_ascii_case(name))
                .map(|h| h.value.as_str().to_string())
        };
        let (host, origin, marker) = (header("Host"), header("Origin"), header(MARKER));
        let out = app.route(&Req {
            method: req.method().as_str(),
            url: req.url(),
            host: host.as_deref(),
            origin: origin.as_deref(),
            marker: marker.as_deref(),
            body: &body,
        });
        let mut resp = tiny_http::Response::from_string(out.body).with_status_code(out.status);
        for h in headers() {
            resp.add_header(h);
        }
        if let Ok(h) = tiny_http::Header::from_bytes(&b"Content-Type"[..], out.content_type.as_bytes()) {
            resp.add_header(h);
        }
        let _ = req.respond(resp);
        if out.close {
            println!("Window closed.");
            return Ok(());
        }
    }
    Ok(())
}

fn open_url(url: &str) {
    let r = std::process::Command::new(if cfg!(windows) {
        "explorer"
    } else if cfg!(target_os = "macos") {
        "open"
    } else {
        "xdg-open"
    })
    .arg(url)
    .spawn();
    if r.is_err() {
        println!("The browser did not open. The window is at {url}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn app(name: &str) -> App {
        App {
            port: PORT,
            dir: std::env::temp_dir().join(format!("budget-peek-ui-{name}-{}", std::process::id())),
        }
    }

    fn req<'a>(method: &'a str, url: &'a str) -> Req<'a> {
        Req {
            method,
            url,
            host: Some("127.0.0.1:8793"),
            origin: Some("http://127.0.0.1:8793"),
            marker: Some("1"),
            body: "",
        }
    }

    #[test]
    fn budget_is_refused_to_other_hosts_sites_and_callers_without_the_header() {
        let a = app("gate");
        assert_eq!(
            a.route(&Req {
                host: Some("evil.example:8793"),
                ..req("GET", "/")
            })
            .status,
            421
        );
        assert_eq!(
            a.route(&Req {
                host: None,
                ..req("GET", "/")
            })
            .status,
            421
        );
        assert_eq!(
            a.route(&Req {
                origin: Some("https://evil.example"),
                ..req("GET", "/api/budget")
            })
            .status,
            403
        );
        assert_eq!(
            a.route(&Req {
                marker: None,
                ..req("GET", "/api/budget")
            })
            .status,
            403
        );
        assert_eq!(
            a.route(&req("POST", "/api/budget?x=1")).status,
            404,
            "the numbers cannot be written"
        );
        for path in ["/api/sort", "/api/unsort", "/api/split", "/api/list", "/api/price"] {
            assert_eq!(
                a.route(&Req {
                    origin: None,
                    ..req("POST", path)
                })
                .status,
                403,
                "no Origin, no change"
            );
            assert_eq!(
                a.route(&Req {
                    origin: Some("https://evil.example"),
                    ..req("POST", path)
                })
                .status,
                403
            );
            assert_eq!(
                a.route(&Req {
                    marker: None,
                    ..req("POST", path)
                })
                .status,
                403
            );
            assert_eq!(a.route(&req("GET", path)).status, 404);
            assert_eq!(
                a.route(&Req {
                    body: "{\"rules\":[]}",
                    ..req("POST", path)
                })
                .status,
                400
            );
        }
        assert!(!a.dir.exists(), "a refused change writes nothing");
        let m = r#"{"date":"2027-01-02","name":"CAFE","cents":500,"category":"Coffee"}"#;
        let mv = |body| {
            a.route(&Req {
                body,
                ..req("POST", "/api/sort")
            })
        };
        let shown = || a.route(&req("GET", "/api/budget")).body;
        let mut s = spend::Spending::default();
        s.import(
            spend::read("Date,Merchant,Category,Amount\n2027-01-02,CAFE,Snacks,5.00\n2027-01-02,BEANS,Coffee,6.00\n")
                .unwrap()
                .purchases,
            "2027-01-02".parse().unwrap(),
            "2027-01-02".parse().unwrap(),
        )
        .unwrap();
        spend::save(&a.dir, &s).unwrap();
        store::save(&a.dir, &model::Budget::default()).unwrap();
        assert!(mv(m).body.contains("peek sorting on"), "off until turned on");
        assert!(shown().contains("\"sorts\":null"));
        assert_eq!(spend::load(&a.dir).unwrap(), s);
        sort::enable(&a.dir, true).unwrap();
        assert_eq!(mv(m).status, 200);
        assert!(shown().contains("\"sorts\":["));
        sort::enable(&a.dir, false).unwrap();
        assert_eq!(a.route(&req("POST", "/api/unsort")).status, 400, "and off again");
        let _ = std::fs::remove_dir_all(&a.dir);
        assert!(a.route(&req("POST", "/api/close")).close);
    }

    #[test]
    fn budget_answer_is_a_sample_then_the_real_one_then_a_plain_error() {
        let a = app("states");
        let body = |a: &App| -> Value { serde_json::from_str(&a.route(&req("GET", "/api/budget")).body).unwrap() };
        let v = body(&a);
        assert_eq!((&v["sample"], v["budget"]["lines"].is_array()), (&Value::Bool(true), true));
        assert!(!a.dir.exists(), "the sample is not saved");
        // Purchases without a budget are real: no made-up numbers beside them.
        let real = spend::Spending {
            through: Some("2027-01-01".parse().unwrap()),
            ..Default::default()
        };
        spend::save(&a.dir, &real).unwrap();
        assert_eq!(body(&a)["budget"], Value::Null);
        store::save(&a.dir, &model::sample(chrono::Local::now().date_naive())).unwrap();
        let v = body(&a);
        assert_eq!(v["sample"], false);
        assert_eq!(v["budget"]["lines"][1]["monthly_cents"], 10_000);
        assert_eq!(v["budget"]["payoff"]["payments"].as_array().unwrap().len(), 5);
        std::fs::write(store::file(&a.dir), "nope").unwrap();
        assert!(body(&a)["error"].as_str().unwrap().contains("has a mistake"));
        let _ = std::fs::remove_dir_all(&a.dir);
    }
}
