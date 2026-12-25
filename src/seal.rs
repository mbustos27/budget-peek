//! The hosted copy: the budget is encrypted on this computer, so the host stores and serves only
//! ciphertext. PBKDF2-HMAC-SHA256 (600,000 rounds) over a random 100-bit key, then AES-256-GCM.
//! assets/hosted.js does the reverse with the browser's own Web Crypto.

use base64::{engine::general_purpose::STANDARD, Engine};
use ring::rand::{SecureRandom, SystemRandom};
use ring::{aead, pbkdf2};
use std::path::Path;

const ROUNDS: u32 = 600_000;
const AAD: &[u8] = b"budget-peek/1";
/// 32 letters and digits with no I, L, O or U, so a key can be read aloud and typed.
const ALPHABET: &[u8; 32] = b"0123456789ABCDEFGHJKMNPQRSTVWXYZ";

fn random<const N: usize>() -> Result<[u8; N], String> {
    let mut b = [0u8; N];
    SystemRandom::new()
        .fill(&mut b)
        .map_err(|_| "Windows gave no random numbers.".to_string())?;
    Ok(b)
}

/// The key in seal.key in the data folder, made on first use. It never goes into the hosted files.
pub fn key(dir: &Path, new: bool) -> Result<String, String> {
    let p = dir.join("seal.key");
    let fail = |e: std::io::Error| format!("{} could not be used: {e}", p.display());
    if !new {
        match std::fs::read_to_string(&p) {
            Ok(k) if normal(&k).len() == 20 => return Ok(k.trim().to_string()),
            Ok(_) => return Err(format!("{} does not hold a key. `peek key --new` makes one.", p.display())),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => return Err(fail(e)),
        }
    }
    let k: String = random::<20>()?
        .iter()
        .enumerate()
        .flat_map(|(i, b)| {
            (i > 0 && i % 5 == 0)
                .then_some('-')
                .into_iter()
                .chain([ALPHABET[(b & 31) as usize] as char])
        })
        .collect();
    std::fs::create_dir_all(dir).map_err(fail)?;
    std::fs::write(&p, format!("{k}\n")).map_err(fail)?;
    Ok(k)
}

/// The key as it is hashed: capitals and digits only.
fn normal(k: &str) -> String {
    k.chars()
        .filter(char::is_ascii_alphanumeric)
        .map(|c| c.to_ascii_uppercase())
        .collect()
}

fn derive(key: &str, salt: &[u8]) -> Result<aead::LessSafeKey, String> {
    let mut k = [0u8; 32];
    pbkdf2::derive(
        pbkdf2::PBKDF2_HMAC_SHA256,
        ROUNDS.try_into().expect("not zero"),
        salt,
        normal(key).as_bytes(),
        &mut k,
    );
    let k = aead::UnboundKey::new(&aead::AES_256_GCM, &k).map_err(|_| "The key could not be used.".to_string())?;
    Ok(aead::LessSafeKey::new(k))
}

/// JSON with the salt, nonce and ciphertext. Both are new every time.
pub fn seal(key: &str, plain: &[u8]) -> Result<String, String> {
    seal_as(key, plain, AAD)
}

/// `aad` says what the text is, so one kind is never taken for another.
pub(crate) fn seal_as(key: &str, plain: &[u8], aad: &[u8]) -> Result<String, String> {
    let (salt, iv) = (random::<16>()?, random::<12>()?);
    let failed = |_| "The budget could not be encrypted.".to_string();
    let sealing = derive(key, &salt)?;
    let mut data = plain.to_vec();
    sealing
        .seal_in_place_append_tag(aead::Nonce::assume_unique_for_key(iv), aead::Aad::from(aad), &mut data)
        .map_err(failed)?;
    Ok(serde_json::json!({ "v": 1, "salt": STANDARD.encode(salt), "iv": STANDARD.encode(iv), "data": STANDARD.encode(data) }).to_string())
}

/// Opens what the page sealed. Making a key from a salt is slow on purpose, so the last one is kept.
pub struct Opener {
    key: String,
    last: Option<(Vec<u8>, aead::LessSafeKey)>,
}

impl Opener {
    pub fn new(key: String) -> Self {
        Opener { key, last: None }
    }

    pub fn open(&mut self, text: &str, aad: &[u8]) -> Result<Vec<u8>, String> {
        let bad = || "It does not open with this key.".to_string();
        let v: serde_json::Value = serde_json::from_str(text).map_err(|_| bad())?;
        let part = |n: &str| v[n].as_str().and_then(|s| STANDARD.decode(s).ok()).ok_or_else(bad);
        let (salt, iv, mut data) = (part("salt")?, part("iv")?, part("data")?);
        if v["v"] != 1 {
            return Err(bad());
        }
        let nonce = aead::Nonce::try_assume_unique_for_key(&iv).map_err(|_| bad())?;
        let key = match self.last.take().filter(|(s, _)| *s == salt) {
            Some((_, k)) => k,
            None => derive(&self.key, &salt)?,
        };
        let out = key
            .open_in_place(nonce, aead::Aad::from(aad), &mut data)
            .map(|x| x.to_vec())
            .map_err(|_| bad());
        self.last = Some((salt, key));
        out
    }
}

const ICON_180: &[u8] = include_bytes!("../assets/icon-180.png");
const ICON_512: &[u8] = include_bytes!("../assets/icon-512.png");

/// Add to Home Screen. The manifest and icons sit behind the sign-in too, so the manifest is asked
/// for with cookies, and the iPhone icon is also in the page itself.
const INSTALL: &str = r##"<meta name="apple-mobile-web-app-capable" content="yes">
<meta name="mobile-web-app-capable" content="yes">
<meta name="apple-mobile-web-app-title" content="Budget">
<meta name="theme-color" content="#fffafa" media="(prefers-color-scheme: light)">
<meta name="theme-color" content="#2a1217" media="(prefers-color-scheme: dark)">
<link rel="manifest" href="/manifest.webmanifest" crossorigin="use-credentials">
<link rel="apple-touch-icon" sizes="180x180" href="/icon-180.png">
"##;

/// The page for the hosted copy: the same one, with the unlock script and no server to close.
fn page() -> String {
    let icon = format!("data:image/png;base64,{}", STANDARD.encode(ICON_180));
    include_str!("../assets/index.html")
        .replace(
            "<title>budget-peek</title>",
            &format!("<title>Budget</title>\n{INSTALL}<link rel=\"apple-touch-icon\" sizes=\"180x180\" href=\"{icon}\">"),
        )
        .replace(
            "<script src=\"/base.js\" defer></script>",
            "<script src=\"/hosted.js\" defer></script>\n<script src=\"/base.js\" defer></script>",
        )
        .replace("Reading the budget…", "")
        .replace(
            "This page only shows the numbers. The <code>peek</code> command changes them, and the page follows within 20 seconds.",
            "Read-only. Decrypted in this browser only.",
        )
        .replace("class=\"quiet\">Close the budget<", "class=\"quiet\" hidden>Lock<")
}

/// The hosted copy's files, without the budget: the sign-in script, and what it serves from `files/`.
pub fn files() -> Vec<(&'static str, Vec<u8>)> {
    vec![
        ("worker.js", include_bytes!("../assets/worker.js").to_vec()),
        ("files/index.html", page().into_bytes()),
        ("files/app.css", include_bytes!("../assets/app.css").to_vec()),
        ("files/base.js", include_bytes!("../assets/base.js").to_vec()),
        ("files/top.js", include_bytes!("../assets/top.js").to_vec()),
        ("files/spend.js", include_bytes!("../assets/spend.js").to_vec()),
        ("files/list.js", include_bytes!("../assets/list.js").to_vec()),
        ("files/trip.js", include_bytes!("../assets/trip.js").to_vec()),
        ("files/app.js", include_bytes!("../assets/app.js").to_vec()),
        ("files/sw.js", include_bytes!("../assets/sw.js").to_vec()),
        ("files/hosted.js", include_bytes!("../assets/hosted.js").to_vec()),
        (
            "files/manifest.webmanifest",
            include_bytes!("../assets/manifest.webmanifest").to_vec(),
        ),
        ("files/icon-180.png", ICON_180.to_vec()),
        ("files/icon-512.png", ICON_512.to_vec()),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hosted_page_has_the_unlock_script_first_and_nothing_from_the_local_window() {
        let p = page();
        assert!(p.find("/hosted.js").unwrap() < p.find("/base.js").unwrap());
        assert!(p.contains("hidden>Lock<") && p.contains("Decrypted in this browser only."));
        assert!(!p.contains("20 seconds") && !p.contains("Reading the budget"));
    }

    #[test]
    fn key_is_kept_until_a_new_one_is_asked_for() {
        let d = std::env::temp_dir().join(format!("budget-peek-seal-{}", std::process::id()));
        let k = key(&d, false).unwrap();
        assert_eq!((k.len(), normal(&k).len()), (23, 20));
        assert_eq!(key(&d, false).unwrap(), k);
        assert_ne!(key(&d, true).unwrap(), k);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn sealed_text_hides_the_numbers_and_never_repeats() {
        let a = seal("AAAAA-BBBBB-CCCCC-DDDDD", b"rent 12345").unwrap();
        assert!(!a.contains("rent") && !a.contains("12345"));
        assert_ne!(a, seal("AAAAA-BBBBB-CCCCC-DDDDD", b"rent 12345").unwrap());
    }
}
