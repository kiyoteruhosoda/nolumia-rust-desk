//! Sign in to assay from a desktop app (RFC 8252). Shows the sign-in page in the default browser and
//! receives the returned code on a fixed loopback port. It is a public client, so it is protected by PKCE.
//! From RustEdit's and ArcFolder's own copies, with the client taken from the app's [`SignInTarget`].

use std::io::{BufRead, BufReader, Write};
use std::net::TcpListener;
use std::time::{Duration, Instant};

use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use serde::Deserialize;
use sha2::{Digest, Sha256};

use crate::target::SignInTarget;

const SCOPES: &str = "openid profile email offline_access";
/// How long the browser has to come back.
const SIGN_IN_TIMEOUT: Duration = Duration::from_secs(300);

fn agent(target: &SignInTarget) -> ureq::Agent {
    ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(30)))
        .user_agent(target.user_agent())
        .build()
        .into()
}

#[derive(Deserialize)]
struct Discovery {
    authorization_endpoint: String,
    token_endpoint: String,
}

fn discover(target: &SignInTarget) -> Result<Discovery, String> {
    let url = format!("{}/.well-known/openid-configuration", target.issuer);
    let body = agent(target)
        .get(&url)
        .call()
        .map_err(|e| {
            format!(
                "{} {e}",
                crate::tr(
                    "ログインの窓口に届きません:",
                    "Could not reach the sign-in service:"
                )
            )
        })?
        .body_mut()
        .read_to_string()
        .map_err(|e| e.to_string())?;
    serde_json::from_str(&body).map_err(|e| {
        format!(
            "{} {e}",
            crate::tr(
                "ログインの窓口の返事が読めません:",
                "Unexpected sign-in service reply:"
            )
        )
    })
}

/// What a token request returns.
#[derive(Deserialize, Debug, Clone)]
pub struct Tokens {
    pub access_token: String,
    #[serde(default)]
    pub refresh_token: Option<String>,
    #[serde(default)]
    pub expires_in: Option<u64>,
}

fn post_token(
    target: &SignInTarget,
    endpoint: &str,
    form: &[(&str, &str)],
) -> Result<Tokens, String> {
    let mut response = agent(target)
        .post(endpoint)
        .send_form(form.iter().copied())
        .map_err(|e| match e {
            ureq::Error::StatusCode(400 | 401) => crate::tr(
                "ログインの期限が切れました。もう一度ログインしてください。",
                "The sign-in has expired. Sign in again.",
            ),
            e => format!(
                "{} {e}",
                crate::tr(
                    "ログインの窓口に届きません:",
                    "Could not reach the sign-in service:"
                )
            ),
        })?;
    let body = response
        .body_mut()
        .read_to_string()
        .map_err(|e| e.to_string())?;
    serde_json::from_str(&body).map_err(|e| {
        format!(
            "{} {e}",
            crate::tr(
                "ログインの窓口の返事が読めません:",
                "Unexpected sign-in service reply:"
            )
        )
    })
}

/// A fresh access token from a refresh token. The reply may carry a new
/// refresh token (rotation), which then replaces the old one.
pub fn refresh(target: &SignInTarget, refresh_token: &str) -> Result<Tokens, String> {
    let discovery = discover(target)?;
    post_token(
        target,
        &discovery.token_endpoint,
        &[
            ("grant_type", "refresh_token"),
            ("refresh_token", refresh_token),
            ("client_id", target.client_id),
        ],
    )
}

fn random_token() -> Result<String, String> {
    let mut bytes = [0u8; 32];
    getrandom::fill(&mut bytes).map_err(|e| {
        format!(
            "{} {e}",
            crate::tr("乱数を作れません:", "Could not get random bytes:")
        )
    })?;
    Ok(URL_SAFE_NO_PAD.encode(bytes))
}

/// The PKCE challenge (S256) for a verifier.
pub fn challenge(verifier: &str) -> String {
    URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes()))
}

/// The random values of one sign-in.
pub struct Secrets<'a> {
    pub state: &'a str,
    pub nonce: &'a str,
    pub verifier: &'a str,
}

pub fn authorization_url(
    target: &SignInTarget,
    endpoint: &str,
    secrets: &Secrets<'_>,
) -> Result<String, String> {
    // The endpoint comes from the sign-in service's discovery document, so it is checked, not trusted.
    let mut url = url::Url::parse(endpoint).map_err(|e| {
        format!(
            "{} {e}",
            crate::tr(
                "ログイン先の URL が正しくありません:",
                "The sign-in service gave an invalid URL:"
            )
        )
    })?;
    url.query_pairs_mut()
        .append_pair("response_type", "code")
        .append_pair("client_id", target.client_id)
        .append_pair("redirect_uri", &target.redirect_uri())
        .append_pair("scope", SCOPES)
        .append_pair("state", secrets.state)
        .append_pair("nonce", secrets.nonce)
        .append_pair("code_challenge", &challenge(secrets.verifier))
        .append_pair("code_challenge_method", "S256");
    Ok(url.into())
}

/// What came back to the loopback listener.
#[derive(Debug, PartialEq, Eq)]
pub enum Callback {
    Code(String),
    /// The sign-in service said no (`error=` in the query).
    Refused(String),
    /// Not the callback (a favicon request and the like).
    Other,
}

/// Reads `GET /callback?code=…&state=… HTTP/1.1`. A code whose state does
/// not match is refused: someone else started that sign-in.
pub fn parse_callback(request_line: &str, expected_state: &str) -> Callback {
    let Some(target) = request_line.split_whitespace().nth(1) else {
        return Callback::Other;
    };
    let Ok(url) = url::Url::parse(&format!("http://127.0.0.1{target}")) else {
        return Callback::Other;
    };
    if url.path() != "/callback" {
        return Callback::Other;
    }
    let get = |name: &str| {
        url.query_pairs()
            .find(|(k, _)| k == name)
            .map(|(_, v)| v.into_owned())
    };
    if get("state").as_deref() != Some(expected_state) {
        return Callback::Refused(crate::tr(
            "ログインの照合が合いません。もう一度試してください。",
            "The sign-in did not match. Try again.",
        ));
    }
    if let Some(error) = get("error") {
        return Callback::Refused(match get("error_description") {
            Some(text) => format!(
                "{} {text}",
                crate::tr("ログインが断られました:", "Sign-in refused:")
            ),
            None => format!(
                "{} {error}",
                crate::tr("ログインが断られました:", "Sign-in refused:")
            ),
        });
    }
    match get("code") {
        Some(code) if !code.is_empty() => Callback::Code(code),
        _ => Callback::Refused(crate::tr(
            "ログインの戻りに code がありません。",
            "The sign-in came back without a code.",
        )),
    }
}

/// The page the browser shows after signing in, in the app's language.
pub(crate) fn page(app_name: &str, done: bool, english: bool) -> String {
    let (title, text) = match (done, english) {
        (true, true) => ("Signed in", "You can close this tab."),
        (true, false) => ("ログインしました", "このタブは閉じて構いません。"),
        (false, true) => ("Sign-in failed", "The app's status bar shows the reason."),
        (false, false) => (
            "ログインできませんでした",
            "アプリのステータスバーに理由が出ています。",
        ),
    };
    let lang = if english { "en" } else { "ja" };
    format!(
        "<!doctype html><html lang={lang}><meta charset=utf-8><title>{app_name}</title>\
<body style=\"font-family:system-ui,sans-serif;margin:3em\"><h1>{title}</h1><p>{text}</p>"
    )
}

fn reply(stream: &mut std::net::TcpStream, page: &str) {
    let _ = write!(
        stream,
        "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\nCache-Control: no-store\r\n\r\n{page}",
        page.len()
    );
}

fn port_in_use(port: u16, e: &std::io::Error) -> String {
    let why = if crate::english() {
        format!("Port {port} is in use, so the browser cannot hand the sign-in back:")
    } else {
        format!("番号 {port} がほかで使われていて、ブラウザからログインを受け取れません:")
    };
    format!("{why} {e}")
}

/// The whole sign-in, blocking: open the browser, wait for the code, trade it
/// for tokens. Run it off the UI thread.
pub fn sign_in(target: &SignInTarget) -> Result<Tokens, String> {
    let discovery = discover(target)?;
    let port = target.loopback_port;
    let listener = TcpListener::bind(("127.0.0.1", port)).map_err(|e| port_in_use(port, &e))?;
    listener.set_nonblocking(true).map_err(|e| e.to_string())?;
    let state = random_token()?;
    let nonce = random_token()?;
    let verifier = random_token()?;
    let secrets = Secrets {
        state: &state,
        nonce: &nonce,
        verifier: &verifier,
    };
    let url = authorization_url(target, &discovery.authorization_endpoint, &secrets)?;
    webbrowser::open(&url).map_err(|e| {
        format!(
            "{} {e}",
            crate::tr("ブラウザを開けません:", "Could not open the browser:")
        )
    })?;

    let started = Instant::now();
    let code = loop {
        if started.elapsed() > SIGN_IN_TIMEOUT {
            return Err(crate::tr(
                "ログインが時間切れになりました。もう一度試してください。",
                "The sign-in took too long. Try again.",
            ));
        }
        let mut stream = match listener.accept() {
            Ok((stream, _)) => stream,
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                std::thread::sleep(Duration::from_millis(100));
                continue;
            }
            Err(e) => return Err(e.to_string()),
        };
        let _ = stream.set_nonblocking(false);
        let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
        let mut line = String::new();
        let _ = BufReader::new(&stream).read_line(&mut line);
        match parse_callback(&line, &state) {
            Callback::Code(code) => {
                reply(&mut stream, &page(target.app_name, true, crate::english()));
                break code;
            }
            Callback::Refused(why) => {
                reply(&mut stream, &page(target.app_name, false, crate::english()));
                return Err(why);
            }
            Callback::Other => {
                let _ = write!(
                    stream,
                    "HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
                );
            }
        }
    };
    let redirect_uri = target.redirect_uri();
    post_token(
        target,
        &discovery.token_endpoint,
        &[
            ("grant_type", "authorization_code"),
            ("code", &code),
            ("redirect_uri", &redirect_uri),
            ("client_id", target.client_id),
            ("code_verifier", &verifier),
        ],
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_challenge_is_rfc_7636_s256() {
        // RFC 7636, appendix B.
        assert_eq!(
            challenge("dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk"),
            "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM"
        );
    }

    #[test]
    fn the_authorization_url_carries_pkce_state_and_nonce() {
        let secrets = Secrets {
            state: "s1",
            nonce: "n1",
            verifier: "v1",
        };
        let target = crate::target::SAMPLE;
        let url = authorization_url(&target, "https://idp.example/authorize", &secrets).unwrap();
        let url = url::Url::parse(&url).unwrap();
        let q: std::collections::HashMap<_, _> = url.query_pairs().into_owned().collect();
        assert_eq!(q["client_id"], target.client_id);
        assert_eq!(q["redirect_uri"], target.redirect_uri());
        assert_eq!(q["state"], "s1");
        assert_eq!(q["nonce"], "n1");
        assert_eq!(q["code_challenge_method"], "S256");
        assert_eq!(q["code_challenge"], challenge("v1"));
        assert!(q["scope"].split(' ').any(|s| s == "offline_access"));
    }

    #[test]
    fn the_callback_gives_the_code_only_for_our_state() {
        assert_eq!(
            parse_callback("GET /callback?code=abc%2B1&state=s1 HTTP/1.1", "s1"),
            Callback::Code("abc+1".into())
        );
        assert!(matches!(
            parse_callback("GET /callback?code=abc&state=other HTTP/1.1", "s1"),
            Callback::Refused(_)
        ));
        assert!(matches!(
            parse_callback("GET /callback?error=access_denied&state=s1 HTTP/1.1", "s1"),
            Callback::Refused(_)
        ));
        assert_eq!(
            parse_callback("GET /favicon.ico HTTP/1.1", "s1"),
            Callback::Other
        );
        assert_eq!(parse_callback("", "s1"), Callback::Other);
    }

    #[test]
    fn token_replies_parse_with_or_without_a_refresh_token() {
        let t: Tokens = serde_json::from_str(
            r#"{"access_token":"a","refresh_token":"r","expires_in":300,"token_type":"Bearer"}"#,
        )
        .unwrap();
        assert_eq!(t.refresh_token.as_deref(), Some("r"));
        let t: Tokens = serde_json::from_str(r#"{"access_token":"a"}"#).unwrap();
        assert!(t.refresh_token.is_none());
    }
}
