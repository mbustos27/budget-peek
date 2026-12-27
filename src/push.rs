//! The phone alert: a notification with no numbers in it, sent from this computer straight to the phone
//! maker's push service (RFC 8030, signed as in RFC 8292). The phone shows an address; it is added here by hand.
//! Nothing is sent until a phone has been added. With the phone's keys, which its page leaves with the sorting
//! changes, an alert carries its own words, encrypted so that only that phone can read them (RFC 8291). Without
//! them it is empty, and the phone shows the fixed words in sw.js.

use crate::store;
use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};
use chrono::NaiveDate;
use ring::aead;
use ring::agreement::{agree_ephemeral, EphemeralPrivateKey, UnparsedPublicKey, ECDH_P256};
use ring::hkdf;
use ring::rand::{SecureRandom, SystemRandom};
use ring::signature::{EcdsaKeyPair, KeyPair, ECDSA_P256_SHA256_FIXED_SIGNING};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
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
    /// Each phone's keys, by its address.
    #[serde(default)]
    keys: BTreeMap<String, PhoneKeys>,
    /// The phones that also get what other programs send with `peek alerts tell`.
    #[serde(default)]
    tools: Vec<String>,
}

/// What a browser gives with its address, base64 as it writes them.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PhoneKeys {
    p256dh: String,
    auth: String,
}

/// A phone's keys on their way from its page.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Phone {
    address: String,
    p256dh: String,
    auth: String,
}

/// The words of one alert. Alerts with the same tag replace each other on the phone.
#[derive(Debug, Clone, PartialEq, Serialize)]
struct Words {
    title: String,
    body: String,
    tag: String,
}

/// One request to a push service.
struct Letter {
    address: String,
    auth: String,
    /// Empty when the phone's keys are not known.
    body: Vec<u8>,
    topic: String,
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

struct Len(usize);
impl hkdf::KeyType for Len {
    fn len(&self) -> usize {
        self.0
    }
}

fn point(k: &PhoneKeys) -> Option<(Vec<u8>, Vec<u8>)> {
    let p = URL_SAFE_NO_PAD.decode(&k.p256dh).ok()?;
    let a = URL_SAFE_NO_PAD.decode(&k.auth).ok()?;
    (p.len() == 65 && p[0] == 4 && a.len() == 16).then_some((p, a))
}

/// The words as only this phone can read them: RFC 8291, in one record.
fn encrypt(k: &PhoneKeys, plain: &[u8]) -> Result<Vec<u8>, String> {
    let bad = |_| "The alert could not be encrypted.".to_string();
    let (theirs, auth) = point(k).ok_or("The phone's keys are damaged.")?;
    let rng = SystemRandom::new();
    let mine = EphemeralPrivateKey::generate(&ECDH_P256, &rng).map_err(bad)?;
    let public = mine.compute_public_key().map_err(bad)?;
    let mut salt = [0u8; 16];
    rng.fill(&mut salt).map_err(bad)?;
    let expand = |prk: &hkdf::Prk, info: &[&[u8]], n: usize| -> Result<Vec<u8>, String> {
        let mut out = vec![0; n];
        prk.expand(info, Len(n)).and_then(|o| o.fill(&mut out)).map_err(bad)?;
        Ok(out)
    };
    let secret = agree_ephemeral(mine, &UnparsedPublicKey::new(&ECDH_P256, &theirs), |shared| {
        let prk = hkdf::Salt::new(hkdf::HKDF_SHA256, &auth).extract(shared);
        expand(&prk, &[b"WebPush: info\0", &theirs, public.as_ref()], 32)
    })
    .map_err(bad)??;
    let prk = hkdf::Salt::new(hkdf::HKDF_SHA256, &salt).extract(&secret);
    let key = expand(&prk, &[b"Content-Encoding: aes128gcm\0"], 16)?;
    let nonce = expand(&prk, &[b"Content-Encoding: nonce\0"], 12)?;
    let key = aead::LessSafeKey::new(aead::UnboundKey::new(&aead::AES_128_GCM, &key).map_err(bad)?);
    // One record, and the 2 that marks it as the last.
    let mut sealed = [plain, &[2]].concat();
    let nonce = aead::Nonce::try_assume_unique_for_key(&nonce).map_err(bad)?;
    key.seal_in_place_append_tag(nonce, aead::Aad::empty(), &mut sealed).map_err(bad)?;
    let mut out = salt.to_vec();
    out.extend(4096u32.to_be_bytes());
    out.push(65);
    out.extend(public.as_ref());
    out.extend(sealed);
    Ok(out)
}

/// The push service's answer code. curl reads the address and the signature from its input, not its command line.
fn post(l: &Letter) -> Result<u16, String> {
    let Letter { address, auth, topic, .. } = l;
    let mut config = format!(
        "url = \"{address}\"\nrequest = \"POST\"\nheader = \"Authorization: {auth}\"\nheader = \"TTL: {KEEP_SECONDS}\"\nheader = \"Urgency: normal\"\nheader = \"Topic: {topic}\"\n"
    );
    // The body is binary, so it goes by way of a file. It is encrypted already.
    let file = std::env::temp_dir().join(format!("peek-alert-{}", std::process::id()));
    if l.body.is_empty() {
        config += "header = \"Content-Length: 0\"\n";
    } else {
        std::fs::write(&file, &l.body).map_err(|e| format!("The alert could not be written: {e}"))?;
        config += &format!(
            "header = \"Content-Type: application/octet-stream\"\nheader = \"Content-Encoding: aes128gcm\"\ndata-binary = \"@{}\"\n",
            file.display().to_string().replace('\\', "/")
        );
    }
    let answer = curl(&config);
    if !l.body.is_empty() {
        let _ = std::fs::remove_file(&file);
    }
    answer
}

fn curl(config: &str) -> Result<u16, String> {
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
    post: impl Fn(&Letter) -> Result<u16, String>,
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
    let mut body = vec![];
    if test {
        body.push("A test from your computer.");
    }
    if !test && due > a.told_bill {
        body.push("A bill is due by tomorrow.");
    }
    if !test && short.is_some() && short != a.told {
        body.push("The bills before the next paycheck are more than what is in the account.");
    }
    if !test && raise > a.told_raise {
        body.push("A subscription costs more than last month.");
    }
    let words = Words {
        title: "Budget".into(),
        body: body.join(" "),
        tag: "budget".into(),
    };
    let phones = a.phones.clone();
    let (sent, said) = deliver(&mut a, &phones, &words, post)?;
    if !test && sent > 0 {
        a.told = short;
        a.told_bill = a.told_bill.max(due);
        a.told_raise = a.told_raise.max(raise);
    }
    store::write_json(&file(dir), &a)?;
    said
}

/// How many phones took it, and what to say about it. A phone that is gone is taken off the list.
#[allow(clippy::type_complexity)]
fn deliver(
    a: &mut Alerts,
    phones: &[String],
    words: &Words,
    post: impl Fn(&Letter) -> Result<u16, String>,
) -> Result<(usize, Result<String, String>), String> {
    let key = pair(a)?;
    let plain = serde_json::to_vec(words).map_err(|e| e.to_string())?;
    let (mut sent, mut gone, mut wrong) = (0, vec![], vec![]);
    for p in phones {
        let Some(o) = origin(p) else {
            wrong.push("one address is not a push service".to_string());
            continue;
        };
        let letter = || {
            Ok(Letter {
                address: p.clone(),
                auth: authorization(&key, o, chrono::Utc::now().timestamp())?,
                body: a.keys.get(p).map_or(Ok(vec![]), |k| encrypt(k, &plain))?,
                topic: words.tag.clone(),
            })
        };
        match letter().and_then(|l| post(&l)) {
            Ok(200..=202) => sent += 1,
            Ok(404 | 410) => gone.push(p.clone()),
            Ok(code) => wrong.push(format!("the push service answered {code}")),
            Err(e) => wrong.push(e),
        }
    }
    a.phones.retain(|p| !gone.contains(p));
    a.tools.retain(|p| !gone.contains(p));
    a.keys.retain(|p, _| !gone.contains(p));
    let mut said = format!("Alert sent to {sent} phone{}.", if sent == 1 { "" } else { "s" });
    if !gone.is_empty() {
        said += &format!(" {} no longer takes alerts and was taken off the list.", gone.len());
    }
    let said = if wrong.is_empty() {
        Ok(said)
    } else {
        Err(format!("{said} Not sent to {}: {}.", wrong.len(), wrong.join("; ")))
    };
    Ok((sent, said))
}

/// Lets every phone on the list now, or none, get what other programs send. A phone added later does not, until this is said again.
pub fn tools(dir: &Path, on: bool) -> Result<String, String> {
    let mut a = load(dir)?.ok_or(OFF)?;
    a.tools = if on { a.phones.clone() } else { vec![] };
    store::write_json(&file(dir), &a)?;
    let waits = a.tools.iter().filter(|p| !a.keys.contains_key(*p)).count();
    Ok(match a.tools.len() {
        0 if on => "No phone has been added yet.".into(),
        0 => "Alerts from other programs are off.".into(),
        n if waits == 0 => format!("Alerts from other programs go to {n} phone{}.", if n == 1 { "" } else { "s" }),
        _ => "Alerts from other programs are on. They start after the hosted page is opened once on the phone and the next update runs."
            .into(),
    })
}

/// An alert with another program's own words. Phones whose keys are not known are left out: they would show the budget's words.
pub fn tell(dir: &Path, title: &str, body: &str) -> Result<String, String> {
    tell_with(dir, title, body, post)
}

fn tell_with(dir: &Path, title: &str, body: &str, post: impl Fn(&Letter) -> Result<u16, String>) -> Result<String, String> {
    let line = |s: &str, n: usize| -> String {
        let s: String = s.chars().map(|c| if c.is_control() { ' ' } else { c }).collect();
        s.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(n).collect()
    };
    let (title, body) = (line(title, 60), line(body, 200));
    if title.is_empty() || body.is_empty() {
        return Err("An alert needs a title and words.".into());
    }
    let mut a = load(dir)?.ok_or(OFF)?;
    if a.tools.is_empty() {
        return Err("Alerts from other programs are off. `peek alerts tools on` turns them on.".into());
    }
    let phones: Vec<String> = a.tools.iter().filter(|p| a.keys.contains_key(*p)).cloned().collect();
    if phones.is_empty() {
        return Err("The phone is not ready: open the hosted page on it once, then run the daily update.".into());
    }
    // A push service takes at most 32 of these letters.
    let tag: String = title
        .to_lowercase()
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
        .take(32)
        .collect();
    let (sent, said) = deliver(&mut a, &phones, &Words { title, body, tag }, post)?;
    store::write_json(&file(dir), &a)?;
    match said {
        Ok(s) if sent == 0 => Err(s),
        // Some phone has it, so the caller has nothing to send again.
        Err(s) if sent > 0 => Ok(s),
        s => s,
    }
}

/// The ends of the addresses whose keys are here, so a page knows whether to leave its own.
pub fn known(dir: &Path) -> Result<Vec<String>, String> {
    Ok(load(dir)?.map_or(vec![], |a| a.keys.keys().map(|p| tail(p)).collect()))
}

fn tail(address: &str) -> String {
    let n = address.chars().count();
    address.chars().skip(n.saturating_sub(16)).collect()
}

/// Keeps a phone's keys. Only for a phone on the list: a page cannot add itself.
pub fn learn(dir: &Path, p: Phone) -> Result<(), String> {
    let mut a = load(dir)?.ok_or(OFF)?;
    if !a.phones.contains(&p.address) {
        return Err("a phone that is not on the list sent its alert keys. `peek alerts add` adds it.".into());
    }
    let keys = PhoneKeys {
        p256dh: p.p256dh,
        auth: p.auth,
    };
    point(&keys).ok_or("a phone's alert keys are damaged.")?;
    a.keys.insert(p.address, keys);
    store::write_json(&file(dir), &a)
}

/// Whether what other programs send reaches a phone.
pub fn tools_ready(dir: &Path) -> bool {
    matches!(load(dir), Ok(Some(a)) if a.tools.iter().any(|p| a.keys.contains_key(p)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use ring::signature::ECDSA_P256_SHA256_FIXED;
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
        let tell = |n| send_with(&d, n, false, |_| Ok(201)).unwrap().starts_with("Alert sent");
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
            send_with(&d, news, test, |l| {
                assert!(l.body.is_empty(), "no keys, so the phone's fixed words");
                calls.borrow_mut().push((l.address.clone(), l.auth.clone()));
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
        ring::signature::UnparsedPublicKey::new(&ECDSA_P256_SHA256_FIXED, un(k))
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

    /// A phone: its keys, and what reads one alert.
    fn phone() -> (PhoneKeys, impl FnOnce(&[u8]) -> serde_json::Value) {
        let mine = EphemeralPrivateKey::generate(&ECDH_P256, &SystemRandom::new()).unwrap();
        let public = mine.compute_public_key().unwrap();
        let auth = [7u8; 16];
        let keys = PhoneKeys {
            p256dh: URL_SAFE_NO_PAD.encode(public.as_ref()),
            auth: URL_SAFE_NO_PAD.encode(auth),
        };
        let read = move |body: &[u8]| {
            let (salt, theirs, sealed) = (&body[..16], &body[21..86], &body[86..]);
            let get = |prk: &hkdf::Prk, info: &[&[u8]], n| {
                let mut out = vec![0; n];
                prk.expand(info, Len(n)).unwrap().fill(&mut out).unwrap();
                out
            };
            let ikm = agree_ephemeral(mine, &UnparsedPublicKey::new(&ECDH_P256, theirs), |s| {
                let prk = hkdf::Salt::new(hkdf::HKDF_SHA256, &auth).extract(s);
                get(&prk, &[b"WebPush: info\0", public.as_ref(), theirs], 32)
            })
            .unwrap();
            let prk = hkdf::Salt::new(hkdf::HKDF_SHA256, salt).extract(&ikm);
            let key = get(&prk, &[b"Content-Encoding: aes128gcm\0"], 16);
            let nonce = get(&prk, &[b"Content-Encoding: nonce\0"], 12);
            let key = aead::LessSafeKey::new(aead::UnboundKey::new(&aead::AES_128_GCM, &key).unwrap());
            let mut text = sealed.to_vec();
            let nonce = aead::Nonce::try_assume_unique_for_key(&nonce).unwrap();
            let text = key.open_in_place(nonce, aead::Aad::empty(), &mut text).unwrap();
            serde_json::from_slice(text.strip_suffix(&[2]).unwrap()).unwrap()
        };
        (keys, read)
    }

    #[test]
    fn another_programs_alert_reaches_only_a_phone_that_was_let_in_and_can_read_it() {
        let d = home("tell");
        let got = RefCell::new(vec![]);
        let code = RefCell::new(201);
        let tell = |t: &str, b: &str| {
            tell_with(&d, t, b, |l| {
                got.borrow_mut().push((l.topic.clone(), l.body.clone()));
                Ok(*code.borrow())
            })
        };
        on(&d).unwrap();
        add(&d, PHONE).unwrap();
        let (keys, read) = phone();
        let from = |address: &str| Phone {
            address: address.into(),
            p256dh: keys.p256dh.clone(),
            auth: keys.auth.clone(),
        };
        assert!(learn(&d, from("https://web.push.apple.com/other"))
            .unwrap_err()
            .contains("not on the list"));
        assert!(tell("Shop Hub", "Due").unwrap_err().contains("are off"));
        assert!(tools(&d, true).unwrap().contains("opened once"));
        assert!(
            tell("Shop Hub", "Due").unwrap_err().contains("not ready"),
            "never the budget's words"
        );
        assert!(!tools_ready(&d) && got.borrow().is_empty());
        learn(&d, from(PHONE)).unwrap();
        assert!(tools_ready(&d));
        assert_eq!(known(&d).unwrap(), [tail(PHONE)]);
        assert_eq!(tell("Shop Hub", "A return\nis due"), Ok("Alert sent to 1 phone.".into()));
        let (topic, body) = got.borrow()[0].clone();
        assert_eq!(topic, "shop-hub");
        assert_eq!(
            read(&body),
            serde_json::json!({ "title": "Shop Hub", "body": "A return is due", "tag": "shop-hub" })
        );
        // A phone added later gets the budget's alerts only.
        add(&d, "https://web.push.apple.com/second").unwrap();
        tell("Shop Hub", "Due").unwrap();
        assert_eq!(got.borrow().len(), 2);
        *code.borrow_mut() = 500;
        assert!(tell("Shop Hub", "Due").is_err());
        assert!(tell(" ", "Due").is_err());
        *code.borrow_mut() = 410;
        assert!(tell("Shop Hub", "Due").is_err(), "nobody has it");
        let a = load(&d).unwrap().unwrap();
        assert!(a.keys.is_empty() && a.tools.is_empty() && a.phones.len() == 1);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn with_its_keys_the_budgets_alert_says_which_of_the_three_it_is() {
        let d = home("which");
        on(&d).unwrap();
        add(&d, PHONE).unwrap();
        let day = |s: &str| Some(s.parse::<NaiveDate>().unwrap());
        let say = |news, test| {
            let (keys, read) = phone();
            let PhoneKeys { p256dh, auth } = keys;
            let address = PHONE.into();
            learn(&d, Phone { address, p256dh, auth }).unwrap();
            let body = RefCell::new(vec![]);
            send_with(&d, news, test, |l| {
                *body.borrow_mut() = l.body.clone();
                Ok(201)
            })
            .unwrap();
            let v = read(&body.borrow());
            v["body"].as_str().unwrap().to_string()
        };
        let bill = News {
            due: day("2027-01-06"),
            ..Default::default()
        };
        assert_eq!(say(bill, false), "A bill is due by tomorrow.");
        let more = News {
            short: day("2027-01-08"),
            raise: day("2027-01-05"),
            ..bill
        };
        assert_eq!(
            say(more, false),
            "The bills before the next paycheck are more than what is in the account. A subscription costs more than last month.",
            "the bill was told already"
        );
        assert_eq!(say(more, true), "A test from your computer.");
        let _ = std::fs::remove_dir_all(&d);
    }
}
