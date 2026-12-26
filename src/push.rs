//! The phone alert: a notification with no numbers in it, sent from this computer straight to the phone
//! maker's push service (RFC 8030, signed as in RFC 8292). The phone shows an address; it is added here by hand,
//! so the hosted page never has to send it anywhere. Nothing is sent until a phone has been added.

use crate::store;
use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};
use chrono::NaiveDate;
use ring::rand::SystemRandom;
use ring::signature::{EcdsaKeyPair, KeyPair, ECDSA_P256_SHA256_FIXED_SIGNING};
use serde::{Deserialize, Serialize};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

/// The push services browsers use. An address anywhere else is refused.
const HOSTS: [&str; 4] = [
    "push.apple.com",
    "fcm.googleapis.com",
    "push.services.mozilla.com",
    "notify.windows.com",
];
/// A phone that is off gets it within half a day, or not at all.
const KEEP_SECONDS: u32 = 43_200;

#[derive(Debug, Default, Clone, PartialEq, Serialize, Deserialize)]
pub struct Alerts {
    /// The signing key, PKCS#8, base64. Made by `peek alerts on`.
    key: String,
    #[serde(default)]
    pub phones: Vec<String>,
    /// The payday the last alert was about, so each shortfall is told once.
    #[serde(default)]
    told: Option<NaiveDate>,
    /// The due date of the last bill that was told about.
    #[serde(default)]
    told_bill: Option<NaiveDate>,
    /// The day of the last higher subscription charge that was told about.
    #[serde(default)]
    told_raise: Option<NaiveDate>,
}

/// What there is to tell.
#[derive(Debug, Default, Clone, Copy)]
pub struct News {
    /// The payday the money does not reach.
    pub short: Option<NaiveDate>,
    /// The date of a bill due by tomorrow.
    pub due: Option<NaiveDate>,
    /// The day a subscription charged more than the month before.
    pub raise: Option<NaiveDate>,
}

fn file(dir: &Path) -> PathBuf {
    dir.join("alerts.json")
}

pub fn load(dir: &Path) -> Result<Option<Alerts>, String> {
    store::read_json(&file(dir))
}

fn pair(a: &Alerts) -> Result<EcdsaKeyPair, String> {
    let bad = || "alerts.json does not hold a key. `peek alerts off`, then `peek alerts on`, makes a new one.".to_string();
    let raw = URL_SAFE_NO_PAD.decode(&a.key).map_err(|_| bad())?;
    EcdsaKeyPair::from_pkcs8(&ECDSA_P256_SHA256_FIXED_SIGNING, &raw, &SystemRandom::new()).map_err(|_| bad())
}

/// The public half, which the page hands to the browser. None while alerts are off.
pub fn public_key(dir: &Path) -> Result<Option<String>, String> {
    let Some(a) = load(dir)? else { return Ok(None) };
    Ok(Some(URL_SAFE_NO_PAD.encode(pair(&a)?.public_key().as_ref())))
}

/// False when they were on already; the phones and the key stay.
pub fn on(dir: &Path) -> Result<bool, String> {
    if load(dir)?.is_some() {
        return Ok(false);
    }
    let raw = EcdsaKeyPair::generate_pkcs8(&ECDSA_P256_SHA256_FIXED_SIGNING, &SystemRandom::new())
        .map_err(|_| "The key could not be made.".to_string())?;
    let key = URL_SAFE_NO_PAD.encode(raw.as_ref());
    store::write_json(&file(dir), &Alerts { key, ..Default::default() })?;
    Ok(true)
}

pub fn off(dir: &Path) -> Result<bool, String> {
    match std::fs::remove_file(file(dir)) {
        Ok(()) => Ok(true),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(false),
        Err(e) => Err(format!("{} could not be removed: {e}", file(dir).display())),
    }
}

/// The scheme and host, for a push service's address that is safe to hand to curl.
fn origin(address: &str) -> Option<&str> {
    let rest = address.strip_prefix("https://")?;
    let host = rest.split('/').next()?;
    let known = HOSTS
        .iter()
        .any(|h| host == *h || host.strip_suffix(h).is_some_and(|x| x.ends_with('.')));
    let plain = address.len() < 2_000 && address.chars().all(|c| c.is_ascii_alphanumeric() || "-._~:/?=&%+".contains(c));
    (known && plain && rest.len() > host.len() + 1).then(|| &address[..8 + host.len()])
}

/// False when that phone was there already.
pub fn add(dir: &Path, address: &str) -> Result<bool, String> {
    let address = address.trim();
    let mut a = load(dir)?.ok_or(OFF)?;
    origin(address)
        .ok_or("That is not a phone's alert address. It starts with https:// and comes from the page's \"Phone alert\" button.")?;
    if a.phones.iter().any(|p| p == address) {
        return Ok(false);
    }
    a.phones.push(address.to_string());
    store::write_json(&file(dir), &a)?;
    Ok(true)
}

pub const OFF: &str = "Phone alerts are off. `peek alerts on` turns them on.";

/// The signed line that proves the message comes from the page the phone said yes to.
fn authorization(key: &EcdsaKeyPair, origin: &str, now: i64) -> Result<String, String> {
    let b64 = |s: String| URL_SAFE_NO_PAD.encode(s);
    // The push services want a contact address in the token; this one is nobody's.
    let claims = serde_json::json!({ "aud": origin, "exp": now + 12 * 3600, "sub": "https://example.com" });
    let body = format!("{}.{}", b64(r#"{"typ":"JWT","alg":"ES256"}"#.into()), b64(claims.to_string()));
    let sig = key
        .sign(&SystemRandom::new(), body.as_bytes())
        .map_err(|_| "The alert could not be signed.".to_string())?;
    Ok(format!(
        "vapid t={body}.{}, k={}",
        URL_SAFE_NO_PAD.encode(sig.as_ref()),
        URL_SAFE_NO_PAD.encode(key.public_key().as_ref())
    ))
}

/// The push service's answer code. curl reads the address and the signature from its input, not its command line.
fn post(address: &str, auth: &str) -> Result<u16, String> {
    let config = format!(
        "url = \"{address}\"\nrequest = \"POST\"\nheader = \"Authorization: {auth}\"\nheader = \"TTL: {KEEP_SECONDS}\"\nheader = \"Urgency: normal\"\nheader = \"Topic: budget\"\nheader = \"Content-Length: 0\"\n"
    );
    let mut c = Command::new("curl")
        .args([
            "-q",
            "-sS",
            "--proto",
            "=https",
            "--max-time",
            "20",
            "-o",
            if cfg!(windows) { "NUL" } else { "/dev/null" },
            "-w",
            "%{http_code}",
            "-K",
            "-",
        ])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("curl did not start: {e}"))?;
    c.stdin
        .take()
        .expect("piped")
        .write_all(config.as_bytes())
        .map_err(|e| e.to_string())?;
    let out = c.wait_with_output().map_err(|e| e.to_string())?;
    if !out.status.success() {
        return Err(format!(
            "The push service was not reached: {}",
            String::from_utf8_lossy(&out.stderr).trim()
        ));
    }
    String::from_utf8_lossy(&out.stdout)
        .trim()
        .parse()
        .map_err(|_| "curl gave no answer code.".to_string())
}

pub fn send(dir: &Path, news: News, test: bool) -> Result<String, String> {
    send_with(dir, news, test, post)
}

fn send_with(
    dir: &Path,
    News { short, due, raise }: News,
    test: bool,
    post: impl Fn(&str, &str) -> Result<u16, String>,
) -> Result<String, String> {
    let Some(mut a) = load(dir)? else { return Ok(OFF.into()) };
    if a.phones.is_empty() {
        return Ok("No phone has been added yet.".into());
    }
    if !test {
        // Covered again: the next shortfall is news, even before the same payday.
        if short.is_none() && a.told.take().is_some() {
            store::write_json(&file(dir), &a)?;
        }
        if due <= a.told_bill && raise <= a.told_raise && short == a.told {
            return Ok(if short.is_some() || due.is_some() || raise.is_some() {
                "Already told about this. No alert sent.".into()
            } else {
                "The bills before the next paycheck are covered, none is due by tomorrow, and no subscription went up. No alert sent."
                    .into()
            });
        }
    }
    let key = pair(&a)?;
    let (mut sent, mut gone, mut wrong) = (0, vec![], vec![]);
    for p in &a.phones {
        let Some(o) = origin(p) else {
            wrong.push("one address is not a push service".to_string());
            continue;
        };
        match authorization(&key, o, chrono::Utc::now().timestamp()).and_then(|x| post(p, &x)) {
            Ok(200..=202) => sent += 1,
            Ok(404 | 410) => gone.push(p.clone()),
            Ok(code) => wrong.push(format!("the push service answered {code}")),
            Err(e) => wrong.push(e),
        }
    }
    a.phones.retain(|p| !gone.contains(p));
    if !test && sent > 0 {
        a.told = short;
        a.told_bill = a.told_bill.max(due);
        a.told_raise = a.told_raise.max(raise);
    }
    store::write_json(&file(dir), &a)?;
    let mut said = format!("Alert sent to {sent} phone{}.", if sent == 1 { "" } else { "s" });
    if !gone.is_empty() {
        said += &format!(" {} no longer takes alerts and was taken off the list.", gone.len());
    }
    if wrong.is_empty() {
        Ok(said)
    } else {
        Err(format!("{said} Not sent to {}: {}.", wrong.len(), wrong.join("; ")))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ring::signature::{UnparsedPublicKey, ECDSA_P256_SHA256_FIXED};
    use std::cell::RefCell;

    const PHONE: &str = "https://web.push.apple.com/QAbc-1_x";
    fn home(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("budget-peek-push-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        d
    }

    #[test]
    fn only_a_push_service_can_be_added() {
        let d = home("add");
        assert_eq!(add(&d, PHONE), Err(OFF.into()));
        assert_eq!((on(&d), on(&d)), (Ok(true), Ok(false)));
        for bad in [
            "http://web.push.apple.com/a",
            "https://web.push.apple.com",
            "https://web.push.apple.com/",
            "https://push.apple.com.example.com/a",
            "https://evilpush.apple.com/a",
            "https://example.com/push.apple.com",
            "https://web.push.apple.com/a\"\nurl = \"https://example.com",
            "https://web.push.apple.com@example.com/a",
            "",
        ] {
            assert!(add(&d, bad).is_err(), "{bad}");
        }
        assert_eq!(add(&d, &format!(" {PHONE}\n")), Ok(true));
        assert_eq!(add(&d, PHONE), Ok(false));
        assert_eq!(load(&d).unwrap().unwrap().phones, [PHONE]);
        assert_eq!((off(&d), off(&d), public_key(&d)), (Ok(true), Ok(false), Ok(None)));
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn a_bill_is_told_once_beside_a_shortfall() {
        let d = home("bill");
        let day = |s: &str| Some(s.parse::<NaiveDate>().unwrap());
        on(&d).unwrap();
        add(&d, PHONE).unwrap();
        let tell = |n| send_with(&d, n, false, |_, _| Ok(201)).unwrap().starts_with("Alert sent");
        let go = |short, due| tell(News { short, due, raise: None });
        assert!(go(None, day("2027-01-06")), "the day before");
        assert!(!go(None, day("2027-01-06")), "the day itself");
        assert!(!go(None, None));
        assert!(go(day("2027-01-15"), day("2027-01-06")), "short is other news");
        assert!(!go(day("2027-01-15"), None));
        assert!(go(day("2027-01-15"), day("2027-01-10")), "the next bill");
        assert!(!go(None, day("2027-01-10")));
        let raise = |s: &str| {
            tell(News {
                raise: day(s),
                ..Default::default()
            })
        };
        assert!(raise("2027-01-09"), "a subscription went up");
        assert!(!raise("2027-01-09"));
        assert!(!go(None, day("2027-01-10")));
        assert!(raise("2027-01-12"), "another one did");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn one_alert_for_each_shortfall_signed_and_without_numbers() {
        let d = home("send");
        let day = |s: &str| Some(s.parse::<NaiveDate>().unwrap());
        let calls = RefCell::new(vec![]);
        let code = RefCell::new(201);
        let go = |short, test| {
            let news = News {
                short,
                ..Default::default()
            };
            send_with(&d, news, test, |a, h| {
                calls.borrow_mut().push((a.to_string(), h.to_string()));
                Ok(*code.borrow())
            })
        };
        assert_eq!(go(day("2027-01-08"), false), Ok(OFF.into()));
        on(&d).unwrap();
        assert!(go(day("2027-01-08"), false).unwrap().contains("No phone"));
        add(&d, PHONE).unwrap();
        assert!(go(None, false).unwrap().contains("covered"));
        *code.borrow_mut() = 500;
        assert!(go(day("2027-01-08"), false).unwrap_err().contains("500"));
        *code.borrow_mut() = 201;
        assert_eq!(
            go(day("2027-01-08"), false),
            Ok("Alert sent to 1 phone.".into()),
            "a failure is tried again"
        );
        assert!(go(day("2027-01-08"), false).unwrap().contains("Already"));
        assert!(go(None, false).unwrap().contains("covered"));
        assert!(go(day("2027-01-08"), false).unwrap().contains("sent to 1"), "short again");
        assert!(go(day("2027-01-15"), false).unwrap().contains("sent to 1"), "the next payday");
        assert!(go(None, true).unwrap().contains("sent to 1"), "a test goes out any time");
        assert_eq!(calls.borrow().len(), 5);
        let (_, auth) = calls.borrow()[0].clone();
        let (t, k) = auth.strip_prefix("vapid t=").unwrap().split_once(", k=").unwrap();
        assert_eq!(Some(k.to_string()), public_key(&d).unwrap());
        let (body, sig) = t.rsplit_once('.').unwrap();
        let un = |s: &str| URL_SAFE_NO_PAD.decode(s).unwrap();
        UnparsedPublicKey::new(&ECDSA_P256_SHA256_FIXED, un(k))
            .verify(body.as_bytes(), &un(sig))
            .unwrap();
        let claims: serde_json::Value = serde_json::from_slice(&un(body.split_once('.').unwrap().1)).unwrap();
        assert_eq!(claims["aud"], "https://web.push.apple.com");
        assert!(claims["exp"].as_i64().unwrap() < chrono::Utc::now().timestamp() + 86_400);
        *code.borrow_mut() = 410;
        assert!(go(day("2027-01-22"), false).unwrap().contains("taken off"));
        assert!(load(&d).unwrap().unwrap().phones.is_empty());
        let _ = std::fs::remove_dir_all(&d);
    }
}
