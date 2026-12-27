//! A single in-memory authorization tied to one verified connection. Device
//! IDs and account identities are not remote desktop grants.
use std::time::{Duration, Instant};

pub const WINDOW: Duration = Duration::from_secs(15 * 60);

#[derive(Default)]
pub struct Lease {
    until: Option<Instant>,
    auto: Option<u32>,
}

impl Lease {
    pub fn armed(&self) -> bool {
        self.until.is_some()
    }

    pub fn arm(&mut self, now: Instant) -> bool {
        // Another enable while armed cannot silently extend the window.
        if self.armed() {
            return false;
        }
        self.until = Some(now + WINDOW);
        true
    }

    pub fn remaining(&self, now: Instant) -> u16 {
        self.until
            .and_then(|until| until.checked_duration_since(now))
            .map_or(0, |left| {
                (left.as_secs() + u64::from(left.subsec_nanos() > 0)) as u16
            })
    }

    pub fn active(&self, id: u32) -> bool {
        self.auto == Some(id)
    }

    pub fn approve_view(&mut self, id: u32, side: &str, now: Instant) -> bool {
        if self.auto.is_some() || side != "view" || self.remaining(now) == 0 {
            return false;
        }
        self.auto = Some(id);
        true
    }

    pub fn clear(&mut self) -> Option<u32> {
        self.until = None;
        self.auto.take()
    }
}

pub fn environment_allowed() -> bool {
    // The unattended worker may never attach to/try to open another desktop.
    // Synthetic tests deliberately never query Windows or real keyboard state.
    #[cfg(not(test))]
    {
        !crate::input::local_escape()
            && normal_process_token()
            && crate::screen::require_desktop().is_ok()
    }
    #[cfg(test)]
    {
        true
    }
}

#[cfg(not(test))]
fn normal_process_token() -> bool {
    use std::{mem::size_of, ptr::null_mut, sync::OnceLock};
    use windows_sys::Win32::{
        Foundation::CloseHandle,
        Security::{GetTokenInformation, TokenElevation, TOKEN_ELEVATION, TOKEN_QUERY},
        System::Threading::{GetCurrentProcess, OpenProcessToken},
    };

    // This is the user's process token, not the remote user's identity or
    // thread impersonation. A manually elevated Linkloom must not opt in.
    static NORMAL: OnceLock<bool> = OnceLock::new();
    *NORMAL.get_or_init(|| unsafe {
        let mut token = null_mut();
        if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) == 0 || token.is_null() {
            return false;
        }
        let mut elevation = TOKEN_ELEVATION { TokenIsElevated: 0 };
        let mut length = 0;
        let query_ok = GetTokenInformation(
            token,
            TokenElevation,
            (&mut elevation as *mut TOKEN_ELEVATION).cast(),
            size_of::<TOKEN_ELEVATION>() as u32,
            &mut length,
        ) != 0;
        CloseHandle(token);
        query_ok
            && length as usize == size_of::<TOKEN_ELEVATION>()
            && elevation.TokenIsElevated == 0
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn approval_is_view_only_single_use_and_cannot_extend() {
        let mut lease = Lease::default();
        let start = Instant::now();
        assert!(!lease.approve_view(1, "view", start));
        assert!(lease.arm(start));
        assert_eq!(lease.remaining(start), 900);
        let later = start + WINDOW - Duration::from_millis(1);
        assert!(!lease.arm(later));
        assert_eq!(lease.remaining(later), 1);
        for side in ["right", "edge-left", "mobile", "phone", ""] {
            assert!(!lease.approve_view(1, side, later));
        }
        assert!(!lease.approve_view(1, "view", start + WINDOW));
        assert!(lease.approve_view(1, "view", later));
        assert!(lease.active(1));
        assert!(!lease.active(3));
        assert!(!lease.approve_view(3, "view", later));
        assert_eq!(lease.clear(), Some(1));
        assert!(!lease.active(1));
        assert_eq!(lease.remaining(later), 0);
        assert_eq!(lease.clear(), None);
    }
}
