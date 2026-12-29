//! OAuth sign-in for remote MCP servers, kept fresh for every agent.
use crate::model::now_millis;
use crate::texts::{to_model, to_user};
use anyhow::{Context, Result, bail};
use base64::prelude::{BASE64_URL_SAFE_NO_PAD, Engine as _};
use reqwest::{Client, Url};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    fs::{self, File},
    io::{Read, Write},
    os::unix::fs::OpenOptionsExt,
    path::Path,
    time::Duration,
};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::{TcpListener, TcpStream},
};

const WAIT: Duration = Duration::from_secs(300);
const EARLY: u64 = 60_000;
const DONE: &str =
    "HTTP/1.1 200 OK\r\ncontent-type: text/html; charset=utf-8\r\nconnection: close\r\n\r\n";
const WRONG: &str = "HTTP/1.1 404 Not Found\r\nconnection: close\r\n\r\n";

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Login {
    pub access: String,
    pub refresh: Option<String>,
    pub client: String,
    pub secret: Option<String>,
    pub expires_at: u64,
    pub token_url: Option<String>,
}

impl Login {
    pub fn works(&self) -> bool {
        self.fresh() || (self.refresh.is_some() && self.token_url.is_some())
    }

    fn fresh(&self) -> bool {
        self.expires_at > now_millis() + EARLY
    }

    fn update(&mut self, reply: &Value) -> Result<()> {
        self.access = reply["access_token"]
            .as_str()
            .context(to_user::INCOMPLETE_SIGN_IN)?
            .into();
        if let Some(refresh) = reply["refresh_token"].as_str() {
            self.refresh = Some(refresh.into());
        }
        let seconds = reply["expires_in"].as_u64().unwrap_or(3600);
        self.expires_at = now_millis() + seconds * 1000;
        Ok(())
    }
}

pub fn all(root: &Path) -> BTreeMap<String, Login> {
    let data = fs::read(root.join("girisler.json")).unwrap_or_default();
    serde_json::from_slice(&data).unwrap_or_default()
}

/// Agents run side by side, so only one of them may use up a refresh token.
async fn lock(root: &Path) -> Result<File> {
    let file = File::create(root.join("girisler.lock"))?;
    tokio::task::spawn_blocking(move || file.lock().map(|()| file))
        .await?
        .map_err(Into::into)
}

fn save(root: &Path, name: &str, login: Login) -> Result<()> {
    let mut logins = all(root);
    logins.insert(name.into(), login);
    let draft = root.join("girisler.json.yeni");
    let _ = fs::remove_file(&draft);
    let mut file = File::options()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&draft)?;
    file.write_all(&serde_json::to_vec_pretty(&logins)?)?;
    fs::rename(draft, root.join("girisler.json"))?;
    Ok(())
}

/// A working token, or `None` when the server was never signed in to.
pub async fn token(root: &Path, name: &str) -> Result<Option<String>> {
    match all(root).remove(name) {
        None => return Ok(None),
        Some(login) if login.fresh() => return Ok(Some(login.access)),
        Some(_) => {}
    }
    let _lock = lock(root).await?;
    let mut login = all(root).remove(name).context(to_model::SIGN_IN_AGAIN)?;
    if login.fresh() {
        return Ok(Some(login.access));
    }
    let (Some(refresh), Some(url)) = (&login.refresh, &login.token_url) else {
        bail!(to_model::SIGN_IN_AGAIN);
    };
    let mut fields = vec![
        ("grant_type", "refresh_token"),
        ("refresh_token", refresh.as_str()),
        ("client_id", login.client.as_str()),
    ];
    if let Some(secret) = &login.secret {
        fields.push(("client_secret", secret));
    }
    let reply = post_form(&client()?, url, &fields)
        .await
        .context(to_model::SIGN_IN_AGAIN)?;
    login.update(&reply)?;
    let access = login.access.clone();
    save(root, name, login)?;
    Ok(Some(access))
}

/// Opens the server's own sign-in page and waits for the browser to come back.
pub async fn sign_in(
    root: &Path,
    name: &str,
    server: &str,
    open: impl FnOnce(&str) -> Result<()>,
) -> Result<()> {
    let client = client()?;
    let server_url = Url::parse(server)?;
    let resource = metadata(&client, &server_url, "oauth-protected-resource").await;
    let resource = resource.unwrap_or_default();
    let issuer = match resource["authorization_servers"][0].as_str() {
        Some(issuer) => Url::parse(issuer)?,
        None => server_url.join("/")?,
    };
    let about = match metadata(&client, &issuer, "oauth-authorization-server").await {
        Some(about) => about,
        None => metadata(&client, &issuer, "openid-configuration")
            .await
            .context(to_user::NO_SIGN_IN_PAGE)?,
    };
    let field = |name: &str| {
        about[name]
            .as_str()
            .with_context(|| to_user::no_connection_named(name))
    };
    let token_url = field("token_endpoint")?;

    let listener = TcpListener::bind("127.0.0.1:0").await?;
    let back = format!(
        "http://127.0.0.1:{}/callback",
        listener.local_addr()?.port()
    );
    let registered: Value = client
        .post(field("registration_endpoint").context(to_user::NO_NEW_PROGRAMS)?)
        .json(&json!({
            "client_name": "masa",
            "redirect_uris": [back],
            "grant_types": ["authorization_code", "refresh_token"],
            "response_types": ["code"],
            "token_endpoint_auth_method": "none",
        }))
        .send()
        .await?
        .error_for_status()
        .context(to_user::MASA_REFUSED)?
        .json()
        .await?;
    let mut login = Login {
        client: registered["client_id"]
            .as_str()
            .context(to_user::NO_CLIENT_ID)?
            .into(),
        secret: registered["client_secret"].as_str().map(Into::into),
        token_url: Some(token_url.into()),
        ..Default::default()
    };

    let (verifier, state) = (random()?, random()?);
    let mut page = Url::parse(field("authorization_endpoint")?)?;
    page.query_pairs_mut().extend_pairs([
        ("response_type", "code"),
        ("client_id", &login.client),
        ("redirect_uri", &back),
        ("code_challenge", &base64url(&Sha256::digest(&verifier))),
        ("code_challenge_method", "S256"),
        ("state", &state),
        ("resource", server),
    ]);
    if let Some(scopes) = resource["scopes_supported"].as_array() {
        let scopes: Vec<_> = scopes.iter().filter_map(Value::as_str).collect();
        page.query_pairs_mut()
            .append_pair("scope", &scopes.join(" "));
    }
    open(page.as_str())?;
    let code = tokio::time::timeout(WAIT, wait_for_code(&listener, &state))
        .await
        .context(to_user::SIGN_IN_TOO_LONG)??;

    let mut fields = vec![
        ("grant_type", "authorization_code"),
        ("code", code.as_str()),
        ("redirect_uri", back.as_str()),
        ("client_id", login.client.as_str()),
        ("code_verifier", verifier.as_str()),
        ("resource", server),
    ];
    if let Some(secret) = &login.secret {
        fields.push(("client_secret", secret));
    }
    let reply = post_form(&client, token_url, &fields).await?;
    login.update(&reply)?;
    let _lock = lock(root).await?;
    save(root, name, login)
}

fn client() -> Result<Client> {
    let client = Client::builder().user_agent(crate::mcp::NAME);
    Ok(client.timeout(Duration::from_secs(30)).build()?)
}

/// Well-known documents live at the root, with the original path behind them if there is one.
async fn metadata(client: &Client, about: &Url, kind: &str) -> Option<Value> {
    let path = about.path().trim_end_matches('/');
    for path in [path, ""] {
        let url = about.join(&format!("/.well-known/{kind}{path}")).ok()?;
        if let Ok(reply) = client.get(url).send().await
            && reply.status().is_success()
            && let Ok(value) = reply.json().await
        {
            return Some(value);
        }
    }
    None
}

async fn post_form(client: &Client, url: &str, fields: &[(&str, &str)]) -> Result<Value> {
    let mut form = Url::parse("http://form")?;
    form.query_pairs_mut().extend_pairs(fields);
    let reply = client
        .post(url)
        .header("content-type", "application/x-www-form-urlencoded")
        .header("accept", "application/json")
        .body(form.query().unwrap_or_default().to_string())
        .send()
        .await?;
    if !reply.status().is_success() {
        bail!(to_user::sign_in_refused(reply.status().as_u16()));
    }
    Ok(reply.json().await?)
}

/// A browser may open connections it says nothing on, so none of them holds up the others.
async fn wait_for_code(listener: &TcpListener, state: &str) -> Result<String> {
    let mut visits = tokio::task::JoinSet::new();
    loop {
        tokio::select! {
            visit = listener.accept() => {
                visits.spawn(read_code(visit?.0, state.to_string()));
            }
            Some(Ok(Some(code))) = visits.join_next() => return code,
        }
    }
}

/// None when the visit was not the return from the sign in.
async fn read_code(mut stream: TcpStream, state: String) -> Option<Result<String>> {
    let mut data = vec![0; 8192];
    let mut length = 0;
    while length < data.len() && !data[..length].windows(2).any(|w| w == b"\r\n") {
        match stream.read(&mut data[length..]).await {
            Ok(0) | Err(_) => break,
            Ok(read) => length += read,
        }
    }
    let request = String::from_utf8_lossy(&data[..length]).into_owned();
    let target = request.split_whitespace().nth(1).unwrap_or_default();
    let url = Url::parse(&format!("http://127.0.0.1{target}")).ok();
    let query: BTreeMap<String, String> = url
        .filter(|url| url.path() == "/callback")
        .map(|url| url.query_pairs().into_owned().collect())
        .unwrap_or_default();
    if query.get("state") != Some(&state) {
        let _ = stream.write_all(WRONG.as_bytes()).await;
        return None;
    }
    let done = format!("{DONE}<h2>{}</h2>", to_user::SIGNED_IN_PAGE);
    let _ = stream.write_all(done.as_bytes()).await;
    let code = query.get("code").cloned();
    Some(code.context(to_user::SIGN_IN_NOT_APPROVED))
}

fn random() -> Result<String> {
    let mut bytes = [0; 32];
    File::open("/dev/urandom")?.read_exact(&mut bytes)?;
    Ok(base64url(&bytes))
}

fn base64url(bytes: &[u8]) -> String {
    BASE64_URL_SAFE_NO_PAD.encode(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn challenge_matches_the_published_example() {
        let verifier = "dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk";
        assert_eq!(
            base64url(&Sha256::digest(verifier)),
            "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM"
        );
    }

    /// Discovery, registration, the browser's return, then a refresh: all against a local server.
    #[tokio::test]
    async fn signs_in_and_keeps_the_token_fresh() {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let origin = format!("http://{}", listener.local_addr().unwrap());
        let base = origin.clone();
        tokio::spawn(async move {
            loop {
                let (mut stream, _) = listener.accept().await.unwrap();
                let mut data = vec![0; 8192];
                let mut request = String::new();
                loop {
                    let read = stream.read(&mut data).await.unwrap();
                    request.push_str(&String::from_utf8_lossy(&data[..read]));
                    let Some((head, body)) = request.split_once("\r\n\r\n") else {
                        continue;
                    };
                    let length = head.to_lowercase();
                    let length = length.split("content-length: ").nth(1);
                    let length = length.and_then(|l| l.lines().next()?.parse().ok());
                    if body.len() >= length.unwrap_or(0) {
                        break;
                    }
                }
                let path = request.split_whitespace().nth(1).unwrap();
                let body = match path {
                    "/.well-known/oauth-authorization-server" => json!({
                        "authorization_endpoint": format!("{base}/giris"),
                        "token_endpoint": format!("{base}/token"),
                        "registration_endpoint": format!("{base}/kayit"),
                    }),
                    "/kayit" => json!({ "client_id": "c1" }),
                    "/token" if request.contains("grant_type=refresh_token") => {
                        assert!(request.contains("refresh_token=r1"));
                        json!({ "access_token": "a2", "expires_in": 3600 })
                    }
                    "/token" => {
                        assert!(request.contains("code=k1") && request.contains("code_verifier="));
                        json!({ "access_token": "a1", "refresh_token": "r1", "expires_in": 1 })
                    }
                    _ => Value::Null,
                };
                let status = if body.is_null() {
                    "404 Not Found"
                } else {
                    "200 OK"
                };
                let reply = format!(
                    "HTTP/1.1 {status}\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}",
                    body.to_string().len()
                );
                stream.write_all(reply.as_bytes()).await.unwrap();
            }
        });
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(token(dir.path(), "jira").await.unwrap(), None);
        let browser = |page: &str| {
            let page = Url::parse(page)?;
            let query: BTreeMap<_, _> = page.query_pairs().into_owned().collect();
            let back = query["redirect_uri"].clone();
            let good = format!("{back}?code=k1&state={}", query["state"]);
            tokio::spawn(async move {
                let address = Url::parse(&back).unwrap().port().unwrap();
                let _silent = TcpStream::connect(("127.0.0.1", address)).await.unwrap();
                let forged = format!("{back}?code=kotu&state=baska");
                assert_eq!(reqwest::get(forged).await.unwrap().status(), 404);
                reqwest::get(good).await.unwrap();
            });
            Ok(())
        };
        let server = format!("{origin}/mcp");
        sign_in(dir.path(), "jira", &server, browser).await.unwrap();
        let fresh = token(dir.path(), "jira").await.unwrap();
        assert_eq!(fresh.as_deref(), Some("a2"));
        let again = token(dir.path(), "jira").await.unwrap();
        assert_eq!(again.as_deref(), Some("a2"));
    }
}
