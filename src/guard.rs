//! Locks the settings, so nobody changes the lights by accident. It isn't meant to stop
//! someone determined: whoever can sign in to this PC can also delete SongLight's settings.
use hmac::{Hmac, Mac};
use serde::{Deserialize, Serialize};
use sha2::Sha256;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

#[derive(Clone, PartialEq, Debug, Default, Serialize, Deserialize)]
pub enum Lock {
    #[default]
    Off,
    /// The PIN itself is never kept, only a mixed-up form to compare with.
    Pin { salt: [u8; 16], mixed: [u8; 32] },
    Hello,
}

pub fn valid_pin(pin: &str) -> bool {
    (4..=8).contains(&pin.len()) && pin.bytes().all(|b| b.is_ascii_digit())
}

/// PBKDF2, slow on purpose so PINs can't be tried quickly.
fn mix(pin: &str, salt: &[u8]) -> [u8; 32] {
    let key = Hmac::<Sha256>::new_from_slice(pin.as_bytes()).expect("any length works");
    let step = |data: &[&[u8]]| -> [u8; 32] {
        let mut m = key.clone();
        data.iter().for_each(|d| m.update(d));
        m.finalize().into_bytes().into()
    };
    let mut u = step(&[salt, &1u32.to_be_bytes()]);
    let mut out = u;
    for _ in 1..100_000 {
        u = step(&[&u]);
        out.iter_mut().zip(u).for_each(|(o, b)| *o ^= b);
    }
    out
}

impl Lock {
    pub fn pin(pin: &str) -> Lock {
        let mut salt = [0; 16];
        getrandom::fill(&mut salt).expect("Windows can always make random numbers");
        Lock::Pin { salt, mixed: mix(pin, &salt) }
    }
    pub fn opens(&self, pin: &str) -> bool {
        matches!(self, Lock::Pin { salt, mixed } if valid_pin(pin) && mix(pin, salt) == *mixed)
    }
}

/// How long the settings stay open after leaving them.
const STAY: Duration = Duration::from_secs(300);
const TRIES: u32 = 5;
const WAIT: Duration = Duration::from_secs(30);

/// Whether the settings are open right now.
#[derive(Default)]
pub struct Door {
    seen: Option<Instant>,
    wrong: u32,
    wait: Option<Instant>,
}

impl Door {
    pub fn is_open(&self, lock: &Lock, now: Instant) -> bool {
        *lock == Lock::Off || self.seen.is_some_and(|t| now.duration_since(t) < STAY)
    }
    /// Call while the settings are on screen.
    pub fn keep_open(&mut self, now: Instant) {
        (self.seen, self.wrong) = (Some(now), 0);
    }
    pub fn close(&mut self) {
        self.seen = None;
    }
    /// Seconds before another PIN can be tried.
    pub fn waiting(&self, now: Instant) -> u64 {
        self.wait.map_or(0, |t| t.saturating_duration_since(now).as_secs_f32().ceil() as u64)
    }
    pub fn try_pin(&mut self, lock: &Lock, pin: &str, now: Instant) -> bool {
        if self.waiting(now) > 0 {
            return false;
        }
        if lock.opens(pin) {
            self.keep_open(now);
            return true;
        }
        self.wrong += 1;
        if self.wrong >= TRIES {
            (self.wrong, self.wait) = (0, Some(now + WAIT));
        }
        false
    }
}

/// What Windows Hello said.
#[derive(Clone, PartialEq, Debug)]
pub enum Answer {
    Yes,
    /// Why not. Empty if the person changed their mind.
    No(String),
    /// This PC has no Windows Hello, or it was taken off.
    Missing,
}

#[derive(Default, Clone, PartialEq, Debug)]
pub enum Hello {
    #[default]
    Idle,
    Asking,
    Done(Answer),
}

/// Asks Windows to check who is there. The answer turns up in `to`.
pub fn ask_hello(to: &Arc<Mutex<Hello>>, why: &str) {
    if std::mem::replace(&mut *crate::lock(to), Hello::Asking) == Hello::Asking {
        return;
    }
    #[cfg(not(windows))]
    {
        let _ = why;
        *crate::lock(to) = Hello::Done(Answer::Missing);
    }
    #[cfg(windows)]
    {
        use windows::core::{factory, HSTRING};
        use windows::Security::Credentials::UI::*;
        use windows::Win32::Foundation::HWND;
        use windows::Win32::System::Com::{CoInitializeEx, COINIT_MULTITHREADED};
        use windows::Win32::System::WinRT::IUserConsentVerifierInterop;
        use windows::Win32::UI::WindowsAndMessaging::GetForegroundWindow;
        let (to, why) = (to.clone(), HSTRING::from(why));
        // Kept as a number, because window handles can't be sent between threads.
        let owner = unsafe { GetForegroundWindow() }.0 as isize;
        std::thread::spawn(move || {
            let ask = || -> windows::core::Result<Answer> {
                unsafe {
                    let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
                }
                let ready = UserConsentVerifier::CheckAvailabilityAsync()?.join()?;
                if ready == UserConsentVerifierAvailability::DeviceNotPresent || ready == UserConsentVerifierAvailability::NotConfiguredForUser {
                    return Ok(Answer::Missing);
                }
                let verifier = factory::<UserConsentVerifier, IUserConsentVerifierInterop>()?;
                let asked: windows_future::IAsyncOperation<UserConsentVerificationResult> =
                    unsafe { verifier.RequestVerificationForWindowAsync(HWND(owner as *mut _), &why)? };
                Ok(match asked.join()? {
                    UserConsentVerificationResult::Verified => Answer::Yes,
                    UserConsentVerificationResult::Canceled => Answer::No(String::new()),
                    UserConsentVerificationResult::RetriesExhausted => Answer::No("Too many tries. Wait a moment and try again".into()),
                    UserConsentVerificationResult::DisabledByPolicy => Answer::No("Windows Hello is turned off for this PC".into()),
                    _ => Answer::No("Windows Hello is busy. Try again".into()),
                })
            };
            let answer = ask().unwrap_or_else(|e| Answer::No(format!("Windows Hello didn't answer ({})", crate::why(&e))));
            *crate::lock(&to) = Hello::Done(answer);
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mixing_matches_the_published_example() {
        // PBKDF2-HMAC-SHA256 of "1234" and "salt", 100,000 rounds, from Python's hashlib.
        let hex: String = mix("1234", b"salt").iter().map(|b| format!("{b:02x}")).collect();
        assert_eq!(hex, "75ff064daa1fe105ae6e533281eb461ce4524c04a6e707aad1f0d342c5c72377");
    }

    #[test]
    fn only_the_right_pin_opens_it() {
        let l = Lock::pin("4821");
        assert!(l.opens("4821") && !l.opens("4822") && !l.opens("") && !Lock::Hello.opens("4821"));
        assert_ne!(l, Lock::pin("4821"), "the same PIN never looks the same twice");
        assert!(!serde_json::to_string(&l).unwrap().contains("4821"));
        assert!(valid_pin("12345678") && !valid_pin("123") && !valid_pin("12a4") && !valid_pin("123456789"));
    }

    #[test]
    fn guessing_is_slow_and_it_locks_itself_again() {
        let (l, now) = (Lock::pin("4821"), Instant::now());
        let mut d = Door::default();
        assert!(d.is_open(&Lock::Off, now) && !d.is_open(&l, now));
        for _ in 0..5 {
            assert!(!d.try_pin(&l, "0000", now));
        }
        assert_eq!(d.waiting(now), 30);
        assert!(!d.try_pin(&l, "4821", now), "even the right one has to wait");
        let later = now + Duration::from_secs(31);
        assert!(d.try_pin(&l, "4821", later) && d.is_open(&l, later));
        assert!(d.is_open(&l, later + Duration::from_secs(299)));
        assert!(!d.is_open(&l, later + Duration::from_secs(301)));
        d.keep_open(later);
        d.close();
        assert!(!d.is_open(&l, later));
    }
}
