use argon2::{Algorithm, Argon2, Params, Version};
use chacha20poly1305::{aead::{Aead, KeyInit}, XChaCha20Poly1305, XNonce};
use rand::{rngs::OsRng, Rng, RngCore};
use rusqlite::{params, Connection};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use totp_rs::TOTP;
use zeroize::{Zeroize, ZeroizeOnDrop, Zeroizing};

pub type Res<T> = Result<T, String>;
pub fn s<E: std::fmt::Display>(e: E) -> String { e.to_string() }

#[derive(Serialize, Deserialize, Clone, Default, Zeroize, ZeroizeOnDrop)]
pub struct Entry {
    pub title: String, pub user: String, pub pass: String, pub url: String,
    pub note: String, pub otp: String, pub codes: String, pub fav: bool,
}

#[derive(Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub lock_secs: u64, pub lock_on_min: bool, pub clip_secs: u64, pub dark: bool,
    pub len: usize, pub upper: bool, pub digits: bool, pub symbols: bool,
}
impl Default for Settings {
    fn default() -> Self {
        Self { lock_secs: 300, lock_on_min: true, clip_secs: 20, dark: true,
               len: 20, upper: true, digits: true, symbols: true }
    }
}

#[derive(Serialize, Deserialize, Default)]
#[serde(default)]
pub struct Data { pub entries: Vec<Entry>, pub settings: Settings }

pub struct Vault { pub path: PathBuf, key: Zeroizing<[u8; 32]>, salt: [u8; 16], pub data: Data }

fn derive(pw: &str, salt: &[u8]) -> Res<Zeroizing<[u8; 32]>> {
    let p = Params::new(65536, 3, 1, Some(32)).map_err(s)?;
    let mut key = Zeroizing::new([0u8; 32]);
    Argon2::new(Algorithm::Argon2id, Version::V0x13, p)
        .hash_password_into(pw.as_bytes(), salt, &mut key[..]).map_err(s)?;
    Ok(key)
}

fn read(path: &Path) -> Res<(Vec<u8>, Vec<u8>, Vec<u8>)> {
    if !path.is_file() { return Err("Dosya bulunamadı".into()); }
    let c = Connection::open(path).map_err(s)?;
    c.query_row("SELECT salt, nonce, blob FROM vault WHERE id=1", [],
        |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
        .map_err(|_| "Geçerli bir kasa dosyası değil".to_string())
}

fn same_file(a: &Path, b: &Path) -> bool {
    matches!((a.canonicalize(), b.canonicalize()), (Ok(x), Ok(y)) if x == y)
}

impl Vault {
    pub fn create(path: PathBuf, pw: &str) -> Res<Self> {
        if path.exists() { return Err("Dosya zaten var".into()); }
        if let Some(d) = path.parent() { std::fs::create_dir_all(d).map_err(s)?; }
        let mut salt = [0u8; 16];
        OsRng.fill_bytes(&mut salt);
        let v = Self { key: derive(pw, &salt)?, path, salt, data: Data::default() };
        v.save()?;
        Ok(v)
    }

    pub fn open(path: PathBuf, pw: &str) -> Res<Self> {
        let (salt, nonce, blob) = read(&path)?;
        let salt: [u8; 16] = salt.try_into().map_err(|_| "Bozuk kasa".to_string())?;
        if nonce.len() != 24 { return Err("Bozuk kasa".into()); }
        let key = derive(pw, &salt)?;
        let plain = Zeroizing::new(XChaCha20Poly1305::new((&*key).into())
            .decrypt(XNonce::from_slice(&nonce), blob.as_slice())
            .map_err(|_| "Parola yanlış veya dosya değiştirilmiş".to_string())?);
        let data = serde_json::from_slice(&plain).map_err(s)?;
        Ok(Self { path, key, salt, data })
    }

    pub fn save(&self) -> Res<()> {
        let mut nonce = [0u8; 24];
        OsRng.fill_bytes(&mut nonce);
        let plain = Zeroizing::new(serde_json::to_vec(&self.data).map_err(s)?);
        let blob = XChaCha20Poly1305::new((&*self.key).into())
            .encrypt(XNonce::from_slice(&nonce), plain.as_slice())
            .map_err(|_| "Şifreleme hatası".to_string())?;
        let c = Connection::open(&self.path).map_err(s)?;
        c.execute("CREATE TABLE IF NOT EXISTS vault(id INTEGER PRIMARY KEY, salt BLOB, nonce BLOB, blob BLOB)", []).map_err(s)?;
        c.execute("INSERT OR REPLACE INTO vault VALUES(1, ?1, ?2, ?3)",
            params![&self.salt[..], &nonce[..], blob]).map_err(s)?;
        Ok(())
    }

    pub fn backup(&self, dst: &Path) -> Res<()> {
        if same_file(&self.path, dst) { return Err("Aktif kasanın üzerine yedek alınamaz".into()); }
        std::fs::copy(&self.path, dst).map(|_| ()).map_err(s)
    }

    pub fn restore(&self, src: &Path) -> Res<()> {
        read(src)?;
        let old = self.path.with_extension("onceki");
        if same_file(src, &self.path) || same_file(src, &old) { return Err("Başka bir yedek dosyası seçin".into()); }
        std::fs::copy(&self.path, &old).map_err(s)?;
        std::fs::copy(src, &self.path).map(|_| ()).map_err(s)
    }
}

pub fn parse_otp(v: &str) -> Res<TOTP> {
    let v = v.trim();
    let url = if v.starts_with("otpauth://") { v.to_string() } else {
        format!("otpauth://totp/x?secret={}", v.replace([' ', '-', '='], "").to_uppercase())
    };
    let t = TOTP::from_url_unchecked(url).map_err(s)?;
    if t.step == 0 || !(6..=8).contains(&t.digits) || t.secret.is_empty() {
        return Err("Geçersiz 2FA ayarı".into());
    }
    Ok(t)
}

pub fn qr(w: usize, h: usize, rgba: &[u8]) -> Res<String> {
    let mut img = rqrr::PreparedImage::prepare_from_greyscale(w, h, |x, y| {
        let i = (y * w + x) * 4;
        ((rgba[i] as u32 * 30 + rgba[i + 1] as u32 * 59 + rgba[i + 2] as u32 * 11) / 100) as u8
    });
    img.detect_grids().iter().filter_map(|g| g.decode().ok()).map(|(_, text)| text)
        .find(|t| t.starts_with("otpauth://totp/"))
        .ok_or_else(|| "2FA QR kodu bulunamadı".into())
}

pub fn generate(st: &Settings) -> String {
    let mut set = String::from("abcdefghijklmnopqrstuvwxyz");
    if st.upper { set.push_str("ABCDEFGHIJKLMNOPQRSTUVWXYZ"); }
    if st.digits { set.push_str("0123456789"); }
    if st.symbols { set.push_str("!@#$%^&*()-_=+[]{};:,.?"); }
    (0..st.len).map(|_| set.as_bytes()[OsRng.gen_range(0..set.len())] as char).collect()
}
