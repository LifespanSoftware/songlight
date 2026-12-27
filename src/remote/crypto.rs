//! Pairing and encryption between a phone and this PC.
//!
//! Pairing is SPAKE2 in the 2048-bit group of RFC 3526 (group 14). Both sides mix
//! the short code into a key exchange, so someone listening on the network learns
//! nothing they could use to work the code out, and a wrong guess costs a try.
//! Afterwards both keep a random-looking 32-byte key, and every connection uses it
//! with AES-256-GCM. android/src/com/lifespansoftware/songlight/Crypto.java is the
//! other half; the two must change together.
use aes_gcm::{aead::Aead, Aes256Gcm, KeyInit};
use hmac::{Hmac, Mac};
use num_bigint::BigUint;
use sha2::{Digest, Sha256};

const P: &str = "FFFFFFFFFFFFFFFFC90FDAA22168C234C4C6628B80DC1CD129024E088A67CC74020BBEA63B139B22514A08798E3404DDEF9519B3CD3A431B302B0A6DF25F14374FE1356D6D51C245E485B576625E7EC6F44C42E9A637ED6B0BFF5CB6F406B7EDEE386BFB5A899FA5AE9F24117C4B1FE649286651ECE45B3DC2007CB8A163BF0598DA48361C55D39A69163FA8FD24CF5F83655D23DCA3AD961C62F356208552BB9ED529077096966D670C354E4ABC9804F1746C08CA18217C32905E462E36CE3BE39E772C180E86039B2783A2EC07A28FB5C55DF06F4C52C9DE2BCBF6955817183995497CEA956AE515D2261898FA051015728E5A8AACAA68FFFFFFFFFFFFFFFF";
const SIZE: usize = 256;
pub type Key = [u8; 32];

pub fn random<const N: usize>() -> [u8; N] {
    let mut b = [0; N];
    getrandom::fill(&mut b).expect("Windows could not make random numbers");
    b
}

pub fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

pub fn unhex(s: &str) -> Option<Vec<u8>> {
    if s.len() % 2 != 0 || !s.is_ascii() {
        return None;
    }
    (0..s.len()).step_by(2).map(|i| u8::from_str_radix(&s[i..i + 2], 16).ok()).collect()
}

pub fn hmac(key: &[u8], parts: &[&[u8]]) -> Key {
    let mut m = <Hmac<Sha256> as Mac>::new_from_slice(key).expect("any length works");
    parts.iter().for_each(|p| m.update(p));
    m.finalize().into_bytes().into()
}

/// Compares without giving away how much matched.
pub fn same(a: &[u8], b: &[u8]) -> bool {
    a.len() == b.len() && a.iter().zip(b).fold(0, |d, (x, y)| d | (x ^ y)) == 0
}

struct Group {
    p: BigUint,
    q: BigUint,
    m: BigUint,
    n: BigUint,
}

impl Group {
    fn new() -> Self {
        let p = BigUint::parse_bytes(P.as_bytes(), 16).unwrap();
        let q = &p >> 1;
        // Nobody knows how these two relate to the generator, because they come from a hash.
        let point = |label: &str| (wide(label.as_bytes()) % &p).modpow(&2u8.into(), &p);
        let (m, n) = (point("SongLight pairing M"), point("SongLight pairing N"));
        Group { p, q, m, n }
    }
}

/// 2304 bits from a hash.
fn wide(input: &[u8]) -> BigUint {
    let bytes: Vec<u8> = (0..9u8).flat_map(|i| Sha256::new().chain_update([i]).chain_update(input).finalize()).collect();
    BigUint::from_bytes_be(&bytes)
}

fn fixed(n: &BigUint) -> Vec<u8> {
    let b = n.to_bytes_be();
    [vec![0; SIZE - b.len()], b].concat()
}

/// Secrets both sides reach only if they used the same code.
pub struct Paired {
    phone_proof: Key,
    root: Key,
}

impl Paired {
    pub fn phone_is_right(&self, proof: &[u8]) -> bool {
        same(&self.phone_proof, proof)
    }
    pub fn pc_proof(&self, pc_id: &str, name: &str) -> Key {
        hmac(&self.root, &[b"pc", pc_id.as_bytes(), name.as_bytes()])
    }
    pub fn key(&self) -> Key {
        hmac(&self.root, &[b"key"])
    }
}

fn secret_of(code: &str, g: &Group) -> BigUint {
    wide(format!("SongLight code {code}").as_bytes()) % &g.q
}

fn finish(phone_id: &str, x: &BigUint, y: &BigUint, k: &BigUint, w: &BigUint) -> Paired {
    let mut h = Sha256::new();
    for part in [b"SL1".to_vec(), phone_id.as_bytes().to_vec(), fixed(x), fixed(y), fixed(k), fixed(w)] {
        h.update((part.len() as u32).to_be_bytes());
        h.update(&part);
    }
    let root: Key = h.finalize().into();
    Paired { phone_proof: hmac(&root, &[b"phone"]), root }
}

fn acceptable(n: &BigUint, g: &Group) -> bool {
    *n > 1u8.into() && *n < &g.p - 1u8
}

/// The PC's half: takes the phone's message, gives the reply and the shared secrets.
pub fn answer(code: &str, phone_id: &str, x: &[u8]) -> Option<(Vec<u8>, Paired)> {
    let g = Group::new();
    let x = BigUint::from_bytes_be(x);
    if !acceptable(&x, &g) {
        return None;
    }
    let w = secret_of(code, &g);
    let secret = BigUint::from_bytes_be(&random::<32>());
    let y = BigUint::from(2u8).modpow(&secret, &g.p) * g.n.modpow(&w, &g.p) % &g.p;
    let k = (&x * g.m.modpow(&(&g.q - &w), &g.p) % &g.p).modpow(&(secret * 2u8), &g.p);
    Some((fixed(&y), finish(phone_id, &x, &y, &k, &w)))
}

/// The phone's half, used by the tests.
#[cfg(test)]
pub struct Asking {
    code: String,
    secret: BigUint,
    pub x: Vec<u8>,
}

#[cfg(test)]
impl Asking {
    pub fn new(code: &str) -> Self {
        let g = Group::new();
        let secret = BigUint::from_bytes_be(&random::<32>());
        let x = BigUint::from(2u8).modpow(&secret, &g.p) * g.m.modpow(&secret_of(code, &g), &g.p) % &g.p;
        Asking { code: code.into(), secret, x: fixed(&x) }
    }
    pub fn finish(&self, phone_id: &str, y: &[u8]) -> Paired {
        let g = Group::new();
        let (w, y) = (secret_of(&self.code, &g), BigUint::from_bytes_be(y));
        let k = (&y * g.n.modpow(&(&g.q - &w), &g.p) % &g.p).modpow(&(&self.secret * 2u8), &g.p);
        finish(phone_id, &BigUint::from_bytes_be(&self.x), &y, &k, &w)
    }
}

#[cfg(test)]
impl Paired {
    pub fn proof(&self) -> Key {
        self.phone_proof
    }
}

/// One direction of a connection. Each message uses the next number, so nothing can
/// be repeated, dropped or reordered without being noticed.
pub struct Channel {
    cipher: Aes256Gcm,
    count: u64,
}

impl Channel {
    fn new(key: Key) -> Self {
        Channel { cipher: Aes256Gcm::new(&key.into()), count: 0 }
    }
    fn nonce(&mut self) -> [u8; 12] {
        let mut n = [0; 12];
        n[4..].copy_from_slice(&self.count.to_be_bytes());
        self.count += 1;
        n
    }
    pub fn seal(&mut self, text: &[u8]) -> Vec<u8> {
        let n = self.nonce();
        self.cipher.encrypt(&n.into(), text).expect("messages are small")
    }
    pub fn open(&mut self, data: &[u8]) -> Option<Vec<u8>> {
        let n = self.nonce();
        self.cipher.decrypt(&n.into(), data).ok()
    }
}

/// Fresh keys for one connection: (phone to PC, PC to phone).
pub fn channels(key: &Key, phone_nonce: &[u8], pc_nonce: &[u8]) -> (Channel, Channel) {
    let base = hmac(key, &[b"SL1 session", phone_nonce, pc_nonce]);
    (Channel::new(hmac(&base, &[b"phone to pc"])), Channel::new(hmac(&base, &[b"pc to phone"])))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_right_code_pairs_and_a_wrong_one_does_not() {
        let ask = Asking::new("123456");
        let (y, pc) = answer("123456", "ab", &ask.x).unwrap();
        let phone = ask.finish("ab", &y);
        assert!(pc.phone_is_right(&phone.proof()));
        assert_eq!((pc.key(), pc.pc_proof("id", "PC")), (phone.key(), phone.pc_proof("id", "PC")));

        let (y, pc) = answer("123457", "ab", &ask.x).unwrap();
        let phone = ask.finish("ab", &y);
        assert!(!pc.phone_is_right(&phone.proof()));
        assert_ne!(pc.key(), phone.key());
    }

    #[test]
    fn degenerate_values_are_refused() {
        let p = unhex(&P.to_lowercase()).unwrap();
        let mut minus_one = p.clone();
        *minus_one.last_mut().unwrap() -= 1;
        for bad in [vec![0; 256], vec![1], minus_one, p, vec![0xFF; 256]] {
            assert!(answer("123456", "ab", &bad).is_none());
        }
    }

    #[test]
    fn channels_reject_changes_and_repeats() {
        let key = [7; 32];
        let (mut a, _) = channels(&key, b"n1", b"n2");
        let (mut b, _) = channels(&key, b"n1", b"n2");
        let one = a.seal(b"one");
        let mut two = a.seal(b"two");
        assert_eq!(b.open(&one).unwrap(), b"one");
        assert!(b.open(&one).is_none());
        two[0] ^= 1;
        assert!(b.open(&two).is_none());
    }
}
