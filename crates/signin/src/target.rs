//! Which sign-in an app uses. Each app fills in its own; the README of the app template says
//! how to set up each value in assay.

/// The assay client of one app.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SignInTarget {
    /// For people and the User-Agent: "RustBase".
    pub app_name: &'static str,
    /// The app's version, for the User-Agent.
    pub app_version: &'static str,
    /// The assay tenant that signs people in.
    pub issuer: &'static str,
    /// The app's public client in assay.
    pub client_id: &'static str,
    /// assay compares the redirect URI exactly, so the port is fixed (one per app).
    pub loopback_port: u16,
}

impl SignInTarget {
    pub fn redirect_uri(&self) -> String {
        format!("http://127.0.0.1:{}/callback", self.loopback_port)
    }

    pub fn user_agent(&self) -> String {
        format!("{}/{}", self.app_name, self.app_version)
    }
}

/// A made-up target for tests, here and in the crates that use this one.
pub const SAMPLE: SignInTarget = SignInTarget {
    app_name: "Sample",
    app_version: "1.0.0",
    issuer: "https://idp.example/tenant",
    client_id: "sample-client",
    loopback_port: 48999,
};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_redirect_uri_uses_the_fixed_port() {
        assert_eq!(SAMPLE.redirect_uri(), "http://127.0.0.1:48999/callback");
        assert_eq!(SAMPLE.user_agent(), "Sample/1.0.0");
    }
}
