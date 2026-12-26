//! Gmail and Outlook sign-in: OAuth 2 with PKCE through the browser and a
//! loopback redirect, then access tokens from the stored refresh token.
//! The client ids are the build's (or the environment's); without one the
//! provider is not offered. Google's token endpoint also takes the Desktop
//! client's secret, which is public for installed apps.

use std::collections::HashMap;
use std::io::Read as _;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, LazyLock, Mutex};
use std::time::{Duration, Instant};

use oauth2::basic::BasicClient;
use oauth2::url::Url;
use oauth2::{
    AuthUrl, AuthorizationCode, ClientId, ClientSecret, CsrfToken, PkceCodeChallenge, RedirectUrl,
    RefreshToken, Scope, TokenResponse, TokenUrl,
};

use crate::store::{Account, Server};

pub struct Provider {
    pub id: &'static str,
    client_env: &'static str,
    client_default: Option<&'static str>,
    /// The environment key and build default; Microsoft has none.
    secret: Option<(&'static str, Option<&'static str>)>,
    auth: &'static str,
    token: &'static str,
    userinfo: &'static str,
    scopes: &'static [&'static str],
    /// Where the browser returns to, before and after the port: Microsoft
    /// takes any port on `localhost`, by that name and without a path.
    redirect: (&'static str, &'static str),
    /// The scopes for mail alone, and for who it is, where one token cannot
    /// be for both.
    apart: Option<(&'static [&'static str], &'static str)>,
    imap: (&'static str, u16, u8),
    smtp: (&'static str, u16, u8),
}

const PROVIDERS: [Provider; 2] = [
    Provider {
        id: "gmail",
        client_env: "MARATHON_OAUTH_GOOGLE_CLIENT_ID",
        client_default: option_env!("MARATHON_DEFAULT_GOOGLE_CLIENT_ID"),
        secret: Some((
            "MARATHON_OAUTH_GOOGLE_CLIENT_SECRET",
            option_env!("MARATHON_DEFAULT_GOOGLE_CLIENT_SECRET"),
        )),
        auth: "https://accounts.google.com/o/oauth2/v2/auth",
        token: "https://oauth2.googleapis.com/token",
        userinfo: "https://www.googleapis.com/oauth2/v3/userinfo",
        scopes: &[
            "https://mail.google.com/",
            "https://www.googleapis.com/auth/userinfo.email",
        ],
        redirect: ("http://127.0.0.1", "/cb"),
        apart: None,
        imap: ("imap.gmail.com", 993, 1),
        smtp: ("smtp.gmail.com", 465, 1),
    },
    Provider {
        id: "outlook",
        client_env: "MARATHON_OAUTH_MICROSOFT_CLIENT_ID",
        client_default: option_env!("MARATHON_DEFAULT_MICROSOFT_CLIENT_ID"),
        secret: None,
        auth: "https://login.microsoftonline.com/common/oauth2/v2.0/authorize",
        token: "https://login.microsoftonline.com/common/oauth2/v2.0/token",
        userinfo: "https://graph.microsoft.com/v1.0/me",
        scopes: &[
            "offline_access",
            "https://outlook.office.com/IMAP.AccessAsUser.All",
            "https://outlook.office.com/SMTP.Send",
            "User.Read",
        ],
        redirect: ("http://localhost", ""),
        apart: Some((
            &[
                "offline_access",
                "https://outlook.office.com/IMAP.AccessAsUser.All",
                "https://outlook.office.com/SMTP.Send",
            ],
            "User.Read",
        )),
        imap: ("outlook.office365.com", 993, 1),
        smtp: ("smtp.office365.com", 587, 2),
    },
];

pub fn provider(name: &str) -> Option<&'static Provider> {
    let id = match name.to_ascii_lowercase().as_str() {
        "gmail" | "google" => "gmail",
        "outlook" | "microsoft" => "outlook",
        _ => return None,
    };
    PROVIDERS.iter().find(|p| p.id == id)
}

fn env(key: &str) -> Option<String> {
    std::env::var(key).ok()
}

fn setting(
    env: impl Fn(&str) -> Option<String>,
    key: &str,
    default: Option<&str>,
) -> Option<String> {
    env(key)
        .filter(|v| !v.is_empty())
        .or_else(|| default.filter(|v| !v.is_empty()).map(str::to_owned))
}

impl Provider {
    fn client(&self, env: impl Fn(&str) -> Option<String>) -> Option<BasicClient> {
        let client = BasicClient::new(ClientId::new(setting(
            &env,
            self.client_env,
            self.client_default,
        )?));
        Some(
            match self
                .secret
                .and_then(|(key, default)| setting(&env, key, default))
            {
                Some(secret) => client.set_client_secret(ClientSecret::new(secret)),
                None => client,
            },
        )
    }
}

/// The providers this build can sign in to.
pub fn configured() -> Vec<String> {
    PROVIDERS
        .iter()
        .filter(|p| p.client(env).is_some())
        .map(|p| p.id.to_owned())
        .collect()
}

fn http(request: oauth2::HttpRequest) -> Result<oauth2::HttpResponse, ureq::Error> {
    let agent = ureq::Agent::config_builder()
        .http_status_as_error(false)
        .build()
        .new_agent();
    let (parts, mut body) = agent.run(request)?.into_parts();
    Ok(oauth2::HttpResponse::from_parts(parts, body.read_to_vec()?))
}

fn err(e: impl std::fmt::Display) -> String {
    e.to_string()
}

static TOKENS: LazyLock<Mutex<HashMap<i64, (String, Instant)>>> = LazyLock::new(Mutex::default);

fn scopes(names: &[&str]) -> Vec<Scope> {
    names.iter().map(|s| Scope::new((*s).to_owned())).collect()
}

/// A fresh access token from the refresh token, kept until it expires; and
/// the refresh token to use from now on, when that is another. Microsoft's
/// last 90 days, and each use gives a new one.
pub async fn access_token(
    provider: &str,
    account: i64,
    refresh: &str,
) -> Result<(String, Option<String>), String> {
    if let Some((token, until)) = TOKENS
        .lock()
        .unwrap_or_else(|_| std::process::abort())
        .get(&account)
    {
        if *until > Instant::now() {
            return Ok((token.clone(), None));
        }
    }
    let p = self::provider(provider).ok_or("unknown provider")?;
    let client = p.client(env).ok_or("oauth_not_configured")?;
    let refresh = refresh.to_owned();
    let (token, lasts, renewed) = blocking::unblock(move || {
        let client = client.set_token_uri(TokenUrl::new(p.token.to_owned()).map_err(err)?);
        let reply = client
            .exchange_refresh_token(&RefreshToken::new(refresh.clone()))
            .add_scopes(p.apart.map_or_default(|(mail, _)| scopes(mail)))
            .request(&http)
            .map_err(err)?;
        let renewed = reply.refresh_token().map(|t| t.secret().clone());
        Ok::<_, String>((
            reply.access_token().secret().clone(),
            reply.expires_in().unwrap_or(Duration::from_mins(30)),
            renewed.filter(|t| *t != refresh),
        ))
    })
    .await?;
    let until = Instant::now() + lasts.saturating_sub(Duration::from_secs(120));
    TOKENS
        .lock()
        .unwrap_or_else(|_| std::process::abort())
        .insert(account, (token.clone(), until));
    Ok((token, renewed))
}

pub struct SignIn {
    pub account: Account,
    pub refresh: String,
}

/// The browser flow: `url` gets the page to open; the redirect comes back
/// to a loopback listener. `cancelled` stops the wait.
pub fn sign_in(
    p: &'static Provider,
    url: impl FnOnce(String),
    cancelled: &Arc<AtomicBool>,
) -> Result<SignIn, (&'static str, String)> {
    let client = p.client(env).ok_or_else(|| {
        (
            "oauth_not_configured",
            format!("{} sign-in is not set up in this build", p.id),
        )
    })?;
    let server = tiny_http::Server::http("127.0.0.1:0").map_err(|e| ("server", e.to_string()))?;
    let port = server.server_addr().to_ip().map_or(0, |a| a.port());
    let redirect = format!("{}:{port}{}", p.redirect.0, p.redirect.1);
    let fail = |e: String| ("server", e);
    let client = client
        .set_auth_uri(AuthUrl::new(p.auth.to_owned()).map_err(|e| fail(e.to_string()))?)
        .set_token_uri(TokenUrl::new(p.token.to_owned()).map_err(|e| fail(e.to_string()))?)
        .set_redirect_uri(RedirectUrl::new(redirect).map_err(|e| fail(e.to_string()))?);
    let (challenge, verifier) = PkceCodeChallenge::new_random_sha256();
    let mut ask = client
        .authorize_url(CsrfToken::new_random)
        .set_pkce_challenge(challenge);
    ask = ask.add_scopes(scopes(p.scopes));
    if p.id == "gmail" {
        ask = ask
            .add_extra_param("access_type", "offline")
            .add_extra_param("prompt", "consent");
    }
    let (auth_url, csrf) = ask.url();
    url(auth_url.to_string());
    let request = loop {
        if cancelled.load(Ordering::Relaxed) {
            return Err(("cancelled", "Sign-in cancelled".into()));
        }
        if let Ok(Some(r)) = server.recv_timeout(Duration::from_millis(500)) {
            break r;
        }
    };
    let query: HashMap<String, String> = Url::parse(&format!("http://localhost{}", request.url()))
        .map_or_default(|u| u.query_pairs().into_owned().collect());
    request
        .respond(tiny_http::Response::from_string(
            "Marathon Mail is signed in. You can close this page.",
        ))
        .ok();
    if query.get("state") != Some(csrf.secret()) {
        return Err((
            "server",
            "The sign-in answer did not match its request".into(),
        ));
    }
    let code = query
        .get("code")
        .ok_or_else(|| ("cancelled", "Sign-in was not allowed".to_owned()))?;
    let mut exchange = client
        .exchange_code(AuthorizationCode::new(code.clone()))
        .set_pkce_verifier(verifier);
    if let Some((mail, _)) = p.apart {
        exchange = exchange.add_extra_param("scope", mail.join(" "));
    }
    let reply = exchange
        .request(&http)
        .map_err(|e| ("server", e.to_string()))?;
    let refresh = reply
        .refresh_token()
        .ok_or_else(|| ("server", "The provider gave no refresh token".to_owned()))?
        .secret()
        .clone();
    let who = match p.apart {
        Some((_, who)) => client
            .exchange_refresh_token(&RefreshToken::new(refresh.clone()))
            .add_scope(Scope::new(who.to_owned()))
            .request(&http)
            .map_err(|e| ("server", e.to_string()))?,
        None => reply,
    };
    let address = email(p, who.access_token().secret()).ok_or_else(|| {
        (
            "server",
            "The provider did not say whose mail it is".to_owned(),
        )
    })?;
    let server = |(host, port, security): (&str, u16, u8)| Server {
        host: host.to_owned(),
        port,
        security,
    };
    let account = Account {
        id: 0,
        name: address.clone(),
        address: address.clone(),
        username: address,
        imap: server(p.imap),
        smtp: server(p.smtp),
        provider: p.id.to_owned(),
    };
    Ok(SignIn { account, refresh })
}

fn email(p: &Provider, access: &str) -> Option<String> {
    let mut reply = ureq::get(p.userinfo)
        .header("Authorization", &format!("Bearer {access}"))
        .call()
        .ok()?;
    let mut body = String::new();
    reply
        .body_mut()
        .as_reader()
        .read_to_string(&mut body)
        .ok()?;
    let json: serde_json::Value = serde_json::from_str(&body).ok()?;
    ["email", "mail", "userPrincipalName"]
        .iter()
        .find_map(|k| json[k].as_str().map(str::to_owned))
}

#[cfg(test)]
#[allow(clippy::unwrap_used, reason = "tests")]
mod tests {
    use super::*;

    fn token_request(p: &Provider, env: impl Fn(&str) -> Option<String>) -> oauth2::HttpRequest {
        let client = p
            .client(env)
            .unwrap()
            .set_token_uri(TokenUrl::new(p.token.to_owned()).unwrap());
        let captured = Mutex::new(None);
        let send = |r: oauth2::HttpRequest| {
            *captured.lock().unwrap() = Some(r);
            Err::<oauth2::HttpResponse, _>(std::io::Error::other("offline"))
        };
        assert!(client
            .exchange_refresh_token(&RefreshToken::new("r".into()))
            .request(&send)
            .is_err());
        captured.into_inner().unwrap().unwrap()
    }

    fn sends_secret(r: &oauth2::HttpRequest) -> bool {
        r.headers().contains_key("authorization")
            || String::from_utf8_lossy(r.body()).contains("client_secret")
    }

    #[test]
    fn a_client_id_in_the_environment_offers_the_provider() {
        for p in &PROVIDERS {
            if p.client_default.is_none() {
                assert!(p.client(|_| None).is_none());
                assert!(p.client(|_| Some(String::new())).is_none());
            }
            let on = |k: &str| (k == p.client_env).then(|| "id".to_owned());
            assert_eq!(p.client(on).unwrap().client_id().as_str(), "id");
        }
    }

    /// Microsoft takes any port on `localhost` by that name and without a path,
    /// and gives one token for mail and another for who it is.
    #[test]
    fn microsoft_is_asked_as_it_wants() {
        let outlook = provider("outlook").unwrap();
        assert_eq!(outlook.redirect, ("http://localhost", ""));
        let (mail, who) = outlook.apart.unwrap();
        assert!(!mail.contains(&who));
        assert!(mail
            .iter()
            .chain([&who])
            .all(|s| outlook.scopes.contains(s)));
        assert!(provider("gmail").unwrap().apart.is_none());
    }

    #[test]
    fn only_google_gets_a_secret() {
        let all = |k: &str| Some(format!("{k}-value"));
        let gmail = provider("gmail").unwrap();
        assert!(sends_secret(&token_request(gmail, all)));
        let outlook = provider("outlook").unwrap();
        assert!(!sends_secret(&token_request(outlook, all)));
        if gmail.secret.and_then(|(_, d)| d).is_none() {
            let id_only = |k: &str| (k == gmail.client_env).then(|| "id".to_owned());
            assert!(!sends_secret(&token_request(gmail, id_only)));
        }
    }
}
