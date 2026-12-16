//! Passwords, random tokens, captcha, 2FA (TOTP) and persistent rate limiting.

use argon2::password_hash::{rand_core::OsRng, PasswordHash, PasswordHasher, PasswordVerifier, SaltString};
use argon2::Argon2;
use base64::Engine;
use hmac::{Hmac, Mac};
use rand::seq::SliceRandom;
use rand::Rng;
use sha2::{Digest, Sha256};
use sqlx::PgPool;
use subtle::ConstantTimeEq;

/// Argon2id hashing runs on the blocking pool so it never stalls the async runtime.
pub async fn hash_password(password: String) -> anyhow::Result<String> {
    tokio::task::spawn_blocking(move || {
        let salt = SaltString::generate(&mut OsRng);
        Argon2::default()
            .hash_password(password.as_bytes(), &salt)
            .map(|h| h.to_string())
            .map_err(|e| anyhow::anyhow!("hash failed: {e}"))
    })
    .await?
}

/// Verifies against `hash`; with no hash, still burns comparable time to avoid user enumeration.
pub async fn verify_password(password: String, hash: Option<String>) -> bool {
    static DUMMY: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    tokio::task::spawn_blocking(move || {
        let dummy = DUMMY.get_or_init(|| {
            let salt = SaltString::generate(&mut OsRng);
            Argon2::default().hash_password(b"dummy-password", &salt).map(|h| h.to_string()).unwrap_or_default()
        });
        let h = hash.as_deref().unwrap_or(dummy);
        // Accounts migrated from Supabase Auth keep their bcrypt hash until the next sign-in.
        let ok = if h.starts_with("$2") {
            bcrypt::verify(password.as_bytes(), h).unwrap_or(false)
        } else {
            PasswordHash::new(h).map(|p| Argon2::default().verify_password(password.as_bytes(), &p).is_ok()).unwrap_or(false)
        };
        ok && hash.is_some()
    })
    .await
    .unwrap_or(false)
}

pub fn needs_rehash(hash: &str) -> bool {
    !hash.starts_with("$argon2id$")
}

pub fn random_bytes(n: usize) -> Vec<u8> {
    let mut buf = vec![0u8; n];
    rand::thread_rng().fill(&mut buf[..]);
    buf
}

pub fn random_hex(bytes: usize) -> String {
    hex::encode(random_bytes(bytes))
}

pub fn sha256_hex(s: &str) -> String {
    hex::encode(Sha256::digest(s.as_bytes()))
}

pub fn ct_eq(a: &str, b: &str) -> bool {
    // Hash first so lengths never leak.
    let (x, y) = (Sha256::digest(a.as_bytes()), Sha256::digest(b.as_bytes()));
    x.ct_eq(&y).into()
}

fn hmac_b64(secret: &str, msg: &str) -> String {
    let mut mac = Hmac::<Sha256>::new_from_slice(secret.as_bytes()).expect("hmac key");
    mac.update(msg.as_bytes());
    base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(mac.finalize().into_bytes())
}

/// Signed, expiring token `payload.exp.mac` (used for the 2FA pending-login cookie).
pub fn sign_token(secret: &str, payload: &str, ttl_secs: i64) -> String {
    let exp = chrono::Utc::now().timestamp() + ttl_secs;
    let body = format!("{payload}.{exp}");
    format!("{body}.{}", hmac_b64(secret, &body))
}

pub fn verify_token(secret: &str, token: &str) -> Option<String> {
    let (body, mac) = token.rsplit_once('.')?;
    if !ct_eq(&hmac_b64(secret, body), mac) {
        return None;
    }
    let (payload, exp) = body.rsplit_once('.')?;
    (exp.parse::<i64>().ok()? >= chrono::Utc::now().timestamp()).then(|| payload.to_string())
}

/// Human-friendly generated password (no ambiguous characters).
pub fn generate_password() -> String {
    const CHARS: &[u8] = b"ABCDEFGHJKLMNPQRSTUVWXYZabcdefghijkmnpqrstuvwxyz23456789#@!";
    let mut rng = rand::thread_rng();
    loop {
        let p: String = (0..14).map(|_| CHARS[rng.gen_range(0..CHARS.len())] as char).collect();
        // Always satisfies the password rule (upper, lower, digit).
        if crate::util::password_problem(&p).is_none() {
            return p;
        }
    }
}

const CODE_CHARS: &[u8] = b"ABCDEFGHJKLMNPQRSTUVWXYZ23456789";

pub fn epass_code() -> String {
    let mut rng = rand::thread_rng();
    format!("EP-{}", (0..8).map(|_| CODE_CHARS[rng.gen_range(0..CODE_CHARS.len())] as char).collect::<String>())
}

pub fn valid_email(e: &str) -> bool {
    let e = e.trim();
    let Some((local, domain)) = e.split_once('@') else { return false };
    !local.is_empty()
        && e.len() <= 255
        && domain.contains('.')
        && !domain.starts_with('.')
        && !domain.ends_with('.')
        && !e.chars().any(|c| c.is_whitespace())
        && !domain.contains('@')
}

// ───────────── Persistent rate limiter (survives restarts, shared by every instance) ─────────────

/// Records one attempt for `key`; returns `false` when it exceeded `max` within `window_secs`.
pub async fn rate_limit(db: &PgPool, key: &str, max: i32, window_secs: i64) -> bool {
    let hits: Result<i32, _> = sqlx::query_scalar(
        "INSERT INTO rate_limits (key, hits, window_start) VALUES ($1, 1, now())
         ON CONFLICT (key) DO UPDATE SET
           hits = CASE WHEN rate_limits.window_start < now() - make_interval(secs => $2) THEN 1 ELSE rate_limits.hits + 1 END,
           window_start = CASE WHEN rate_limits.window_start < now() - make_interval(secs => $2) THEN now() ELSE rate_limits.window_start END
         RETURNING hits",
    )
    .bind(key)
    .bind(window_secs as f64)
    .fetch_one(db)
    .await;
    match hits {
        Ok(h) => h <= max,
        Err(e) => {
            tracing::error!(error = %e, "rate limiter unavailable; allowing request");
            true
        }
    }
}

pub async fn rate_reset(db: &PgPool, key: &str) {
    let _ = sqlx::query("DELETE FROM rate_limits WHERE key = $1").bind(key).execute(db).await;
}

// ───────────── Captcha: characters drawn as jittered SVG paths, single-use, server-verified ─────────────

pub const CAPTCHA_COOKIE: &str = "wc_captcha";
const CAPTCHA_TTL_SECS: i64 = 600;

type Stroke = &'static [(f32, f32)];

/// Simple stroke font on a 4×6 grid (no text in the SVG for bots to read).
fn glyph(c: char) -> &'static [Stroke] {
    match c {
        'A' => &[&[(0., 6.), (2., 0.), (4., 6.)], &[(1., 3.5), (3., 3.5)]],
        'B' => &[&[(0., 0.), (0., 6.), (3., 6.), (4., 5.), (4., 4.), (3., 3.), (0., 3.)], &[(0., 0.), (3., 0.), (4., 1.), (4., 2.), (3., 3.)]],
        'C' => &[&[(4., 1.), (3., 0.), (1., 0.), (0., 1.), (0., 5.), (1., 6.), (3., 6.), (4., 5.)]],
        'D' => &[&[(0., 0.), (0., 6.), (2.5, 6.), (4., 4.5), (4., 1.5), (2.5, 0.), (0., 0.)]],
        'E' => &[&[(4., 0.), (0., 0.), (0., 6.), (4., 6.)], &[(0., 3.), (3., 3.)]],
        'F' => &[&[(4., 0.), (0., 0.), (0., 6.)], &[(0., 3.), (3., 3.)]],
        'G' => &[&[(4., 1.), (3., 0.), (1., 0.), (0., 1.), (0., 5.), (1., 6.), (3., 6.), (4., 5.), (4., 3.5), (2.5, 3.5)]],
        'H' => &[&[(0., 0.), (0., 6.)], &[(4., 0.), (4., 6.)], &[(0., 3.), (4., 3.)]],
        'J' => &[&[(4., 0.), (4., 5.), (3., 6.), (1., 6.), (0., 5.)]],
        'K' => &[&[(0., 0.), (0., 6.)], &[(4., 0.), (0., 3.5)], &[(1.3, 2.6), (4., 6.)]],
        'L' => &[&[(0., 0.), (0., 6.), (4., 6.)]],
        'M' => &[&[(0., 6.), (0., 0.), (2., 3.), (4., 0.), (4., 6.)]],
        'N' => &[&[(0., 6.), (0., 0.), (4., 6.), (4., 0.)]],
        'P' => &[&[(0., 6.), (0., 0.), (3., 0.), (4., 1.), (4., 2.), (3., 3.), (0., 3.)]],
        'Q' => &[&[(1., 0.), (3., 0.), (4., 1.), (4., 5.), (3., 6.), (1., 6.), (0., 5.), (0., 1.), (1., 0.)], &[(2.5, 4.5), (4.2, 6.3)]],
        'R' => &[&[(0., 6.), (0., 0.), (3., 0.), (4., 1.), (4., 2.), (3., 3.), (0., 3.)], &[(2., 3.), (4., 6.)]],
        'S' => &[&[(4., 1.), (3., 0.), (1., 0.), (0., 1.), (0., 2.), (1., 3.), (3., 3.), (4., 4.), (4., 5.), (3., 6.), (1., 6.), (0., 5.)]],
        'T' => &[&[(0., 0.), (4., 0.)], &[(2., 0.), (2., 6.)]],
        'U' => &[&[(0., 0.), (0., 5.), (1., 6.), (3., 6.), (4., 5.), (4., 0.)]],
        'V' => &[&[(0., 0.), (2., 6.), (4., 0.)]],
        'W' => &[&[(0., 0.), (1., 6.), (2., 3.), (3., 6.), (4., 0.)]],
        'X' => &[&[(0., 0.), (4., 6.)], &[(4., 0.), (0., 6.)]],
        'Y' => &[&[(0., 0.), (2., 3.), (4., 0.)], &[(2., 3.), (2., 6.)]],
        'Z' => &[&[(0., 0.), (4., 0.), (0., 6.), (4., 6.)]],
        '2' => &[&[(0., 1.), (1., 0.), (3., 0.), (4., 1.), (4., 2.), (0., 6.), (4., 6.)]],
        '3' => &[&[(0., 1.), (1., 0.), (3., 0.), (4., 1.), (4., 2.), (3., 3.), (1.5, 3.)], &[(3., 3.), (4., 4.), (4., 5.), (3., 6.), (1., 6.), (0., 5.)]],
        '4' => &[&[(3., 6.), (3., 0.), (0., 4.), (4., 4.)]],
        '5' => &[&[(4., 0.), (0., 0.), (0., 3.), (3., 3.), (4., 4.), (4., 5.), (3., 6.), (1., 6.), (0., 5.)]],
        '6' => &[&[(4., 1.), (3., 0.), (1., 0.), (0., 1.), (0., 5.), (1., 6.), (3., 6.), (4., 5.), (4., 4.), (3., 3.), (0., 3.)]],
        '7' => &[&[(0., 0.), (4., 0.), (1.5, 6.)]],
        '8' => &[&[(1., 3.), (0., 2.), (0., 1.), (1., 0.), (3., 0.), (4., 1.), (4., 2.), (3., 3.), (1., 3.), (0., 4.), (0., 5.), (1., 6.), (3., 6.), (4., 5.), (4., 4.), (3., 3.)]],
        _ => &[&[(4., 3.), (1., 3.), (0., 2.), (0., 1.), (1., 0.), (3., 0.), (4., 1.), (4., 5.), (3., 6.), (1., 6.), (0., 5.)]], // '9'
    }
}

fn captcha_mac(secret: &str, code: &str, exp: i64, nonce: &str) -> String {
    hmac_b64(secret, &format!("captcha|{}|{exp}|{nonce}", code.to_ascii_uppercase()))
}

/// Returns `(svg, cookie_token, code)`; the code is only used by tests.
pub fn new_captcha(secret: &str) -> (String, String, String) {
    let mut rng = rand::thread_rng();
    let code: String = (0..6).map(|_| CODE_CHARS[rng.gen_range(0..CODE_CHARS.len())] as char).collect();
    let exp = chrono::Utc::now().timestamp() + CAPTCHA_TTL_SECS;
    let nonce = random_hex(12);
    let token = format!("{exp}.{nonce}.{}", captcha_mac(secret, &code, exp, &nonce));

    let mut parts: Vec<String> = Vec::new();
    for (i, ch) in code.chars().enumerate() {
        let scale: f32 = rng.gen_range(4.6..5.6);
        let angle: f32 = rng.gen_range(-0.32..0.32);
        let (ox, oy) = (16.0 + i as f32 * 29.0 + rng.gen_range(-2.0..2.0), 12.0 + rng.gen_range(-3.0..3.0));
        let color = if i % 2 == 0 { "#1f6fb2" } else { "#253858" };
        let mut d = String::new();
        for stroke in glyph(ch) {
            for (j, (x, y)) in stroke.iter().enumerate() {
                let (jx, jy) = (x + rng.gen_range(-0.22..0.22), y + rng.gen_range(-0.22..0.22));
                let (cx, cy) = (jx - 2.0, jy - 3.0);
                let (rx, ry) = (cx * angle.cos() - cy * angle.sin(), cx * angle.sin() + cy * angle.cos());
                let (px, py) = (ox + (rx + 2.0) * scale, oy + (ry + 3.0) * scale);
                d.push_str(&format!("{}{px:.1} {py:.1} ", if j == 0 { "M" } else { "L" }));
            }
        }
        parts.push(format!(
            r#"<path d="{}" fill="none" stroke="{color}" stroke-width="{:.1}" stroke-linecap="round" stroke-linejoin="round"/>"#,
            d.trim_end(),
            rng.gen_range(2.3..3.0)
        ));
    }
    for _ in 0..5 {
        parts.push(format!(
            r#"<path d="M{} {} Q{} {} {} {}" fill="none" stroke="rgb(120,170,190)" stroke-opacity="{:.2}" stroke-width="{:.1}"/>"#,
            rng.gen_range(0..40), rng.gen_range(5..55), rng.gen_range(60..140), rng.gen_range(0..60), rng.gen_range(160..200), rng.gen_range(5..55),
            rng.gen_range(0.35..0.6), rng.gen_range(1.0..2.2)
        ));
    }
    for _ in 0..40 {
        parts.push(format!(r#"<circle cx="{}" cy="{}" r="1" fill="rgb(90,120,160)" fill-opacity="0.35"/>"#, rng.gen_range(0..200), rng.gen_range(0..56)));
    }
    parts.shuffle(&mut rng);
    let svg = format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="200" height="56" viewBox="0 0 200 56"><rect width="200" height="56" rx="10" fill="#eef4fb"/>{}</svg>"##,
        parts.join("")
    );
    (svg, token, code)
}

/// Signature/expiry check only (pure; unit-tested).
pub fn captcha_signature_ok(secret: &str, token: &str, answer: &str) -> Option<(String, i64)> {
    let mut it = token.splitn(3, '.');
    let (exp, nonce, mac) = (it.next()?, it.next()?, it.next()?);
    let exp: i64 = exp.parse().ok()?;
    let answer = answer.trim();
    if exp < chrono::Utc::now().timestamp() || answer.len() != 6 || !ct_eq(&captcha_mac(secret, answer, exp, nonce), mac) {
        return None;
    }
    Some((nonce.to_string(), exp))
}

/// Verifies the answer and burns the nonce so a solved captcha cannot be replayed.
pub async fn verify_captcha(db: &PgPool, secret: &str, token: Option<&str>, answer: &str, disabled: bool) -> bool {
    if disabled {
        return true;
    }
    let Some((nonce, exp)) = token.and_then(|t| captcha_signature_ok(secret, t, answer)) else { return false };
    let res = sqlx::query("INSERT INTO captcha_nonces (nonce, expires_at) VALUES ($1, to_timestamp($2)) ON CONFLICT DO NOTHING")
        .bind(&nonce)
        .bind(exp as f64)
        .execute(db)
        .await;
    matches!(res, Ok(r) if r.rows_affected() == 1)
}

// ───────────── TOTP (RFC 6238, SHA-1, 30 s, 6 digits) ─────────────

const B32: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZ234567";

pub fn base32_encode(data: &[u8]) -> String {
    let mut out = String::new();
    let (mut buffer, mut bits) = (0u32, 0u32);
    for &b in data {
        buffer = (buffer << 8) | b as u32;
        bits += 8;
        while bits >= 5 {
            out.push(B32[((buffer >> (bits - 5)) & 31) as usize] as char);
            bits -= 5;
        }
    }
    if bits > 0 {
        out.push(B32[((buffer << (5 - bits)) & 31) as usize] as char);
    }
    out
}

pub fn base32_decode(s: &str) -> Option<Vec<u8>> {
    let mut out = Vec::new();
    let (mut buffer, mut bits) = (0u32, 0u32);
    for c in s.chars().filter(|c| !c.is_whitespace() && *c != '=') {
        let v = B32.iter().position(|&b| b as char == c.to_ascii_uppercase())? as u32;
        buffer = (buffer << 5) | v;
        bits += 5;
        if bits >= 8 {
            out.push((buffer >> (bits - 8)) as u8);
            bits -= 8;
        }
    }
    Some(out)
}

pub fn new_totp_secret() -> String {
    base32_encode(&random_bytes(20))
}

pub fn hotp(secret: &[u8], counter: u64) -> u32 {
    let mut mac = Hmac::<sha1::Sha1>::new_from_slice(secret).expect("hmac key");
    mac.update(&counter.to_be_bytes());
    let h = mac.finalize().into_bytes();
    let off = (h[19] & 0x0f) as usize;
    let bin = ((h[off] as u32 & 0x7f) << 24) | ((h[off + 1] as u32) << 16) | ((h[off + 2] as u32) << 8) | h[off + 3] as u32;
    bin % 1_000_000
}

pub fn totp_step_now() -> u64 {
    (chrono::Utc::now().timestamp() / 30) as u64
}

/// Returns the matched time step (±1 step clock drift) so callers can reject reuse.
pub fn totp_check(secret_b32: &str, code: &str, now_step: u64) -> Option<u64> {
    let code = code.trim().replace(' ', "");
    if code.len() != 6 || !code.chars().all(|c| c.is_ascii_digit()) {
        return None;
    }
    let want: u32 = code.parse().ok()?;
    let secret = base32_decode(secret_b32)?;
    [now_step.saturating_sub(1), now_step, now_step + 1].into_iter().find(|s| hotp(&secret, *s) == want)
}

pub fn otpauth_uri(secret: &str, email: &str) -> String {
    let enc = |s: &str| s.bytes().map(|b| if b.is_ascii_alphanumeric() || b"-._~@".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") }).collect::<String>();
    format!("otpauth://totp/{}:{}?secret={secret}&issuer={}&algorithm=SHA1&digits=6&period=30", enc("Wise Zone"), enc(email), enc("Wise Zone"))
}

pub fn qr_svg(data: &str) -> String {
    match qrcode::QrCode::new(data.as_bytes()) {
        Ok(code) => code.render::<qrcode::render::svg::Color>().min_dimensions(200, 200).quiet_zone(true).build(),
        Err(_) => String::new(),
    }
}

/// Eight one-time recovery codes like `k7mq-2xpa`.
pub fn recovery_codes() -> Vec<String> {
    const CH: &[u8] = b"abcdefghjkmnpqrstuvwxyz23456789";
    let mut rng = rand::thread_rng();
    (0..8)
        .map(|_| {
            let s: String = (0..8).map(|_| CH[rng.gen_range(0..CH.len())] as char).collect();
            format!("{}-{}", &s[..4], &s[4..])
        })
        .collect()
}

pub fn normalize_recovery(code: &str) -> String {
    let c: String = code.trim().to_lowercase().chars().filter(|c| c.is_ascii_alphanumeric()).collect();
    if c.len() == 8 { format!("{}-{}", &c[..4], &c[4..]) } else { c }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn password_roundtrip() {
        let h = hash_password("correct horse".into()).await.unwrap();
        assert!(verify_password("correct horse".into(), Some(h.clone())).await);
        assert!(!verify_password("wrong".into(), Some(h)).await);
        assert!(!verify_password("anything".into(), None).await);
    }

    #[tokio::test]
    async fn legacy_bcrypt_accepted() {
        let h = bcrypt::hash("legacy-pass", 4).unwrap();
        assert!(verify_password("legacy-pass".into(), Some(h.clone())).await);
        assert!(!verify_password("nope".into(), Some(h.clone())).await);
        assert!(needs_rehash(&h));
    }

    #[test]
    fn captcha_has_no_readable_text_and_verifies() {
        let secret = "x".repeat(40);
        let (svg, token, code) = new_captcha(&secret);
        assert!(svg.starts_with("<svg") && !svg.contains("<text"));
        assert!(!svg.contains(&code));
        assert!(captcha_signature_ok(&secret, &token, &code).is_some());
        assert!(captcha_signature_ok(&secret, &token, &code.to_lowercase()).is_some());
        assert!(captcha_signature_ok(&secret, &token, "WRONG1").is_none());
        assert!(captcha_signature_ok(&"y".repeat(40), &token, &code).is_none());
    }

    #[test]
    fn signed_tokens() {
        let s = "k".repeat(40);
        let t = sign_token(&s, "abc|1", 60);
        assert_eq!(verify_token(&s, &t).as_deref(), Some("abc|1"));
        assert!(verify_token(&s, &t.replace("abc", "abd")).is_none());
        assert!(verify_token(&s, &sign_token(&s, "x", -5)).is_none());
    }

    #[test]
    fn totp_rfc6238_vector() {
        // RFC 6238 SHA-1 test secret "12345678901234567890", T = 59 s → 94287082 (8 digits) → 287082.
        let secret = b"12345678901234567890";
        assert_eq!(hotp(secret, 59 / 30), 287082);
        let b32 = base32_encode(secret);
        assert_eq!(b32, "GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQ");
        assert_eq!(base32_decode(&b32).unwrap(), secret);
        assert_eq!(totp_check(&b32, "287082", 1), Some(1));
        assert_eq!(totp_check(&b32, "287082", 3), None);
    }

    #[test]
    fn recovery_codes_shape() {
        let c = recovery_codes();
        assert_eq!(c.len(), 8);
        assert_eq!(normalize_recovery(&c[0].to_uppercase().replace('-', " ")), c[0]);
    }

    #[test]
    fn emails() {
        assert!(valid_email("a@b.co"));
        assert!(!valid_email("a@b"));
        assert!(!valid_email("a b@c.com"));
    }
}
