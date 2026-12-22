//! Pairing v2: CPace (a balanced PAKE) over ristretto255.
//!
//! Both sides derive a generator `G` from the password (the 6-digit code or the QR secret), the session id
//! (`nonce_p || nonce_c`) and both ids, then do a Diffie-Hellman exchange on that generator. Someone who does not know
//! the password gets a key that matches nobody's, and every value on the wire (`Y = y*G` with a random `y`) is a random
//! point whatever the password is. So a recorded exchange cannot be used to test passwords offline: an attacker in the
//! middle can test exactly one guess per run (and the PC allows three failed runs per code).
//!
//! The order of checks: the PC sends its point first, the phone answers with its point and a MAC of the transcript
//! (only correct when both used the same password), the PC checks it in constant time, stores the phone, voids the
//! code and answers with its own MAC, which the phone checks before it stores anything.
use curve25519_dalek::{
    ristretto::{CompressedRistretto, RistrettoPoint},
    scalar::Scalar,
    traits::Identity,
};
use hkdf::Hkdf;
use sha2::{Digest, Sha256, Sha512};

use crate::{check_proof, hex, proof, random, unhex, Hello};

/// Domain separation for the generator.
pub const DSI: &[u8] = b"OxideCPace1";

/// Length-prefixed (u32, big endian), so no two different field lists give the same bytes.
fn lp(out: &mut Vec<u8>, b: &[u8]) {
    out.extend_from_slice(&(b.len() as u32).to_be_bytes());
    out.extend_from_slice(b);
}

/// `G = from_uniform_bytes(SHA512(DSI || lp(pw) || lp(sid) || lp(pc_id) || lp(phone_id)))`
pub fn generator(pw: &[u8], sid: &[u8], pc_id: &str, phone_id: &str) -> RistrettoPoint {
    let mut m = Vec::with_capacity(128);
    m.extend_from_slice(DSI);
    lp(&mut m, pw);
    lp(&mut m, sid);
    lp(&mut m, pc_id.as_bytes());
    lp(&mut m, phone_id.as_bytes());
    let h: [u8; 64] = Sha512::digest(&m).into();
    RistrettoPoint::from_uniform_bytes(&h)
}

/// One side's secret scalar and its public point `Y = y*G`.
pub struct Ephemeral {
    y: Scalar,
    pub public: [u8; 32],
}

impl Ephemeral {
    pub fn new(g: &RistrettoPoint) -> Self {
        loop {
            let y = Scalar::from_bytes_mod_order_wide(&random::<64>());
            if y != Scalar::ZERO {
                return Self::with_scalar(y, g);
            }
        }
    }

    fn with_scalar(y: Scalar, g: &RistrettoPoint) -> Self {
        Self { y, public: (y * g).compress().to_bytes() }
    }

    /// `K = y * peer`; None for a bad encoding, the identity point, or a result that is the identity.
    pub fn agree(&self, peer: &[u8; 32]) -> Option<[u8; 32]> {
        let p = CompressedRistretto(*peer).decompress()?;
        if p == RistrettoPoint::identity() {
            return None;
        }
        let k = self.y * p;
        if k == RistrettoPoint::identity() {
            return None;
        }
        Some(k.compress().to_bytes())
    }
}

/// Everything both sides said, in a fixed order.
pub struct Transcript<'a> {
    pub mode: &'a str,
    pub phone_id: &'a str,
    pub phone_name: &'a str,
    pub nonce_p: &'a [u8; 16],
    pub pc_id: &'a str,
    pub pc_name: &'a str,
    pub nonce_c: &'a [u8; 16],
    pub y_c: &'a [u8; 32],
    pub y_p: &'a [u8; 32],
}

impl Transcript<'_> {
    pub fn hash(&self) -> [u8; 32] {
        let mut m = Vec::with_capacity(256);
        m.extend_from_slice(b"OxideCPace1 transcript");
        for f in [
            self.mode.as_bytes(),
            self.phone_id.as_bytes(),
            self.phone_name.as_bytes(),
            &self.nonce_p[..],
            self.pc_id.as_bytes(),
            self.pc_name.as_bytes(),
            &self.nonce_c[..],
            &self.y_c[..],
            &self.y_p[..],
        ] {
            lp(&mut m, f);
        }
        Sha256::digest(&m).into()
    }
}

/// What a successful exchange gives: one confirmation key per side and the long-term key.
pub struct Keys {
    pub confirm_phone: [u8; 32],
    pub confirm_pc: [u8; 32],
    pub ltk: [u8; 32],
}

pub fn keys(k: &[u8; 32], transcript: &[u8; 32]) -> Keys {
    let hk = Hkdf::<Sha256>::new(Some(transcript), k);
    let mut out = Keys { confirm_phone: [0; 32], confirm_pc: [0; 32], ltk: [0; 32] };
    let _ = hk.expand(b"oxide-remote cpace confirm phone", &mut out.confirm_phone);
    let _ = hk.expand(b"oxide-remote cpace confirm pc", &mut out.confirm_pc);
    let _ = hk.expand(b"oxide-remote long-term key", &mut out.ltk);
    out
}

fn arr<const N: usize>(h: &str) -> Option<[u8; N]> {
    unhex(h).and_then(|v| v.try_into().ok())
}

// ---------------------------------------------------------------- the PC's side

/// The PC after it sent its challenge, waiting for the phone's proof.
pub struct PcPending {
    eph: Ephemeral,
    mode: String,
    phone_id: String,
    phone_name: String,
    nonce_p: [u8; 16],
    pc_id: String,
    pc_name: String,
    nonce_c: [u8; 16],
}

impl PcPending {
    /// Answer a `PairHello2`. `nonce_p` must be 16 bytes (hex); `pw` is the code or the QR secret, chosen by `mode`.
    pub fn start(pw: &[u8], phone_id: &str, phone_name: &str, nonce_p: &str, mode: &str, pc_id: &str, pc_name: &str) -> Option<(Self, Hello)> {
        let nonce_p: [u8; 16] = arr(nonce_p)?;
        Some(Self::start_with(pw, phone_id, phone_name, nonce_p, mode, pc_id, pc_name, random::<16>(), None))
    }

    #[allow(clippy::too_many_arguments)]
    fn start_with(pw: &[u8], phone_id: &str, phone_name: &str, nonce_p: [u8; 16], mode: &str, pc_id: &str, pc_name: &str, nonce_c: [u8; 16], y: Option<Scalar>) -> (Self, Hello) {
        let sid = [&nonce_p[..], &nonce_c[..]].concat();
        let g = generator(pw, &sid, pc_id, phone_id);
        let eph = match y {
            Some(y) => Ephemeral::with_scalar(y, &g),
            None => Ephemeral::new(&g),
        };
        let challenge = Hello::PairChallenge2 { pc_id: pc_id.into(), pc_name: pc_name.into(), nonce: hex(&nonce_c), y: hex(&eph.public) };
        let me = Self { eph, mode: mode.into(), phone_id: phone_id.into(), phone_name: phone_name.into(), nonce_p, pc_id: pc_id.into(), pc_name: pc_name.into(), nonce_c };
        (me, challenge)
    }

    /// Check the phone's `PairProof2`. On success: the long-term key and the PC's MAC for `PairOk2`. A wrong password,
    /// a bad point or a bad MAC all give the same `Err(())`: nothing that depends on the password leaves the PC.
    pub fn finish(self, y_p: &str, mac: &str) -> Result<([u8; 32], String), ()> {
        let y_p: [u8; 32] = arr(y_p).ok_or(())?;
        let k = self.eph.agree(&y_p).ok_or(())?;
        let t = Transcript {
            mode: &self.mode,
            phone_id: &self.phone_id,
            phone_name: &self.phone_name,
            nonce_p: &self.nonce_p,
            pc_id: &self.pc_id,
            pc_name: &self.pc_name,
            nonce_c: &self.nonce_c,
            y_c: &self.eph.public,
            y_p: &y_p,
        }
        .hash();
        let ks = keys(&k, &t);
        // HMAC verification is constant time
        if !check_proof(&ks.confirm_phone, "phone", mac) {
            return Err(());
        }
        Ok((ks.ltk, proof(&ks.confirm_pc, "pc")))
    }
}

// ---------------------------------------------------------------- the phone's side

/// The phone after it sent its proof, waiting for the PC's.
pub struct PhonePending {
    confirm_pc: [u8; 32],
    ltk: [u8; 32],
}

impl PhonePending {
    /// Answer a `PairChallenge2` (fields as received). Errors are for a person to read.
    #[allow(clippy::too_many_arguments)]
    pub fn answer(pw: &[u8], phone_id: &str, phone_name: &str, nonce_p: &[u8; 16], mode: &str, pc_id: &str, pc_name: &str, nonce_c: &str, y_c: &str) -> Result<(Self, Hello), String> {
        let nonce_c: [u8; 16] = arr(nonce_c).ok_or("The PC sent a broken answer.")?;
        let y_c: [u8; 32] = arr(y_c).ok_or("The PC sent a broken answer.")?;
        Self::answer_with(pw, phone_id, phone_name, nonce_p, mode, pc_id, pc_name, &nonce_c, &y_c, None)
    }

    #[allow(clippy::too_many_arguments)]
    fn answer_with(pw: &[u8], phone_id: &str, phone_name: &str, nonce_p: &[u8; 16], mode: &str, pc_id: &str, pc_name: &str, nonce_c: &[u8; 16], y_c: &[u8; 32], y: Option<Scalar>) -> Result<(Self, Hello), String> {
        let sid = [&nonce_p[..], &nonce_c[..]].concat();
        let g = generator(pw, &sid, pc_id, phone_id);
        let eph = match y {
            Some(y) => Ephemeral::with_scalar(y, &g),
            None => Ephemeral::new(&g),
        };
        let k = eph.agree(y_c).ok_or("The PC sent a broken answer.")?;
        let t = Transcript { mode, phone_id, phone_name, nonce_p, pc_id, pc_name, nonce_c, y_c, y_p: &eph.public }.hash();
        let ks = keys(&k, &t);
        let msg = Hello::PairProof2 { y: hex(&eph.public), mac: proof(&ks.confirm_phone, "phone") };
        Ok((Self { confirm_pc: ks.confirm_pc, ltk: ks.ltk }, msg))
    }

    /// The PC's MAC from `PairOk2`: the long-term key only when it is right.
    pub fn finish(self, mac: &str) -> Option<[u8; 32]> {
        check_proof(&self.confirm_pc, "pc", mac).then_some(self.ltk)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PC: (&str, &str) = ("pc0123456789abcd", "Desk");
    const PHONE: (&str, &str) = ("ph0123456789abcd", "Pixel");

    fn run(pc_pw: &str, phone_pw: &str) -> (Result<([u8; 32], String), ()>, PhonePending) {
        let nonce_p = random::<16>();
        let (pc, ch) = PcPending::start(pc_pw.as_bytes(), PHONE.0, PHONE.1, &hex(&nonce_p), "code", PC.0, PC.1).unwrap();
        let Hello::PairChallenge2 { pc_id, pc_name, nonce, y } = ch else { panic!() };
        let (ph, pr) = PhonePending::answer(phone_pw.as_bytes(), PHONE.0, PHONE.1, &nonce_p, "code", &pc_id, &pc_name, &nonce, &y).unwrap();
        let Hello::PairProof2 { y, mac } = pr else { panic!() };
        (pc.finish(&y, &mac), ph)
    }

    #[test]
    fn correct_code_pairs() {
        let (pc, ph) = run("123456", "123456");
        let (ltk, mac) = pc.expect("the PC accepts the right code");
        assert_eq!(ph.finish(&mac), Some(ltk));
    }

    #[test]
    fn wrong_code_fails() {
        let (pc, _) = run("123456", "123457");
        assert!(pc.is_err());
    }

    #[test]
    fn identity_and_bad_points_are_refused() {
        let g = generator(b"123456", b"sid", PC.0, PHONE.0);
        let e = Ephemeral::new(&g);
        assert!(e.agree(&RistrettoPoint::identity().compress().to_bytes()).is_none());
        assert!(e.agree(&[0xff; 32]).is_none(), "not a valid encoding");
        // the PC refuses an identity point as the phone's share
        let nonce_p = random::<16>();
        let (pc, _) = PcPending::start(b"123456", PHONE.0, PHONE.1, &hex(&nonce_p), "code", PC.0, PC.1).unwrap();
        assert!(pc.finish(&hex(&[0u8; 32]), &hex(&[0u8; 32])).is_err());
        // and the phone refuses it as the PC's
        assert!(PhonePending::answer(b"123456", PHONE.0, PHONE.1, &nonce_p, "code", PC.0, PC.1, &hex(&random::<16>()), &hex(&[0u8; 32])).is_err());
    }

    #[test]
    fn tampered_transcript_fails() {
        let nonce_p = random::<16>();
        let (pc, ch) = PcPending::start(b"123456", PHONE.0, PHONE.1, &hex(&nonce_p), "code", PC.0, PC.1).unwrap();
        let Hello::PairChallenge2 { pc_id, nonce, y, .. } = ch else { panic!() };
        // someone in the middle changed the PC's name on the way
        let (_, pr) = PhonePending::answer(b"123456", PHONE.0, PHONE.1, &nonce_p, "code", &pc_id, "Evil", &nonce, &y).unwrap();
        let Hello::PairProof2 { y, mac } = pr else { panic!() };
        assert!(pc.finish(&y, &mac).is_err());
        // a different mode (qr vs code) is a different transcript too
        let (pc, ch) = PcPending::start(b"123456", PHONE.0, PHONE.1, &hex(&nonce_p), "qr", PC.0, PC.1).unwrap();
        let Hello::PairChallenge2 { pc_id, pc_name, nonce, y } = ch else { panic!() };
        let (_, pr) = PhonePending::answer(b"123456", PHONE.0, PHONE.1, &nonce_p, "code", &pc_id, &pc_name, &nonce, &y).unwrap();
        let Hello::PairProof2 { y, mac } = pr else { panic!() };
        assert!(pc.finish(&y, &mac).is_err());
    }

    #[test]
    fn two_sessions_give_different_keys() {
        let (a, _) = run("123456", "123456");
        let (b, _) = run("123456", "123456");
        assert_ne!(a.unwrap().0, b.unwrap().0);
    }

    /// An attacker who pretends to be the PC to the phone (a spoofed discovery answer) commits to one guess with its
    /// challenge. The phone's proof then lets it check that one guess only: no other code matches it offline.
    #[test]
    fn a_fake_pc_learns_one_guess_only() {
        let real = "424242";
        let nonce_p = random::<16>();
        let nonce_c = random::<16>();
        let y_attacker = Scalar::from_bytes_mod_order_wide(&random::<64>());
        // the attacker's challenge is built for its guess "000000"
        let (_, ch) = PcPending::start_with(b"000000", PHONE.0, PHONE.1, nonce_p, "code", PC.0, PC.1, nonce_c, Some(y_attacker));
        let Hello::PairChallenge2 { pc_id, pc_name, nonce, y: y_c } = ch else { panic!() };
        let (_, pr) = PhonePending::answer(real.as_bytes(), PHONE.0, PHONE.1, &nonce_p, "code", &pc_id, &pc_name, &nonce, &y_c).unwrap();
        let Hello::PairProof2 { y: y_p, mac } = pr else { panic!() };
        let y_p: [u8; 32] = arr(&y_p).unwrap();
        let y_c: [u8; 32] = arr(&y_c).unwrap();
        // offline: try many codes, including the real one, with everything the attacker knows
        let mut matches = 0;
        for guess in (0..300u32).map(|n| format!("{:06}", n * 3331 % 1_000_000)).chain([real.to_string()]) {
            let sid = [&nonce_p[..], &nonce_c[..]].concat();
            let g = generator(guess.as_bytes(), &sid, PC.0, PHONE.0);
            // the attacker can only use its own scalar; for any code but its committed guess that gives a wrong K
            let e = Ephemeral::with_scalar(y_attacker, &g);
            let Some(k) = e.agree(&y_p) else { continue };
            let t = Transcript { mode: "code", phone_id: PHONE.0, phone_name: PHONE.1, nonce_p: &nonce_p, pc_id: PC.0, pc_name: PC.1, nonce_c: &nonce_c, y_c: &y_c, y_p: &y_p }.hash();
            if check_proof(&keys(&k, &t).confirm_phone, "phone", &mac) {
                matches += 1;
            }
        }
        assert_eq!(matches, 0, "the phone's proof must not confirm any code the challenge was not built for");
    }

    /// An attacker who pretends to be the phone gets nothing from the PC that depends on the code before a correct
    /// proof: the challenge is a random point (the same code gives a different one every time) and a wrong proof gets
    /// the same `Err(())` whatever was wrong.
    #[test]
    fn the_pc_reveals_nothing_before_the_proof() {
        let nonce_p = random::<16>();
        let (_, a) = PcPending::start(b"123456", PHONE.0, PHONE.1, &hex(&nonce_p), "code", PC.0, PC.1).unwrap();
        let (_, b) = PcPending::start(b"123456", PHONE.0, PHONE.1, &hex(&nonce_p), "code", PC.0, PC.1).unwrap();
        let (Hello::PairChallenge2 { y: ya, .. }, Hello::PairChallenge2 { y: yb, .. }) = (a, b) else { panic!() };
        assert_ne!(ya, yb, "the challenge point is masked by a fresh random scalar");
        // the same scalar on two codes' generators: without the scalar the two points cannot be linked to a code; with
        // it (which only the PC has) they differ, so the point alone is a random group element
        let y = Scalar::from_bytes_mod_order_wide(&random::<64>());
        let n = random::<16>();
        let (pc, c1) = PcPending::start_with(b"111111", PHONE.0, PHONE.1, nonce_p, "code", PC.0, PC.1, n, Some(y));
        let (_, c2) = PcPending::start_with(b"222222", PHONE.0, PHONE.1, nonce_p, "code", PC.0, PC.1, n, Some(y));
        assert_ne!(c1, c2);
        // a wrong proof: no data comes back, only Err(())
        let Hello::PairChallenge2 { pc_id, pc_name, nonce, y: yc } = c1 else { panic!() };
        let (_, pr) = PhonePending::answer(b"999999", PHONE.0, PHONE.1, &nonce_p, "code", &pc_id, &pc_name, &nonce, &yc).unwrap();
        let Hello::PairProof2 { y, mac } = pr else { panic!() };
        assert_eq!(pc.finish(&y, &mac), Err(()));
    }
}
