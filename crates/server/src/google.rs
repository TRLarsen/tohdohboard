//! Reading Google Calendar with a service account.
//!
//! A service account is a robot account with its own key. A person shares a
//! calendar with its email address, so there is no sign-in that can expire. See
//! <https://developers.google.com/identity/protocols/oauth2/service-account>.

use std::path::PathBuf;

use anyhow::{Context, Result, anyhow, bail};
use aws_lc_rs::rand::SystemRandom;
use aws_lc_rs::signature::{RSA_PKCS1_SHA256, RsaKeyPair};
use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use chrono::{DateTime, SecondsFormat, TimeDelta, Utc};
use reqwest::{Client, StatusCode, Url};
use rustls_pki_types::PrivatePkcs8KeyDer;
use rustls_pki_types::pem::PemObject;
use serde::{Deserialize, Deserializer};
use serde_json::{Value, json};
use tohdohboard_types::CalendarEvent;
use tokio::sync::Mutex;

use crate::blocks::Span;
use crate::config::GoogleConfig;

/// The access asked for: reading events, nothing else.
const SCOPE: &str = "https://www.googleapis.com/auth/calendar.events.readonly";

/// The parts of the reply that are used. Google leaves out the rest, such as
/// descriptions and the addresses of other guests.
const FIELDS: &str = "nextPageToken,items(id,status,eventType,summary,recurringEventId,start,end,attendees(self,responseStatus))";

/// More pages than any real period has. Keeps a wrong answer from going on forever.
const MAX_PAGES: usize = 40;

/// A connection to Google Calendar.
#[derive(Debug)]
pub struct Google {
    key_file: PathBuf,
    api_url: String,
    /// Or why there is none, such as missing CA certificates.
    client: Result<Client, String>,
    token: Mutex<Option<Token>>,
}

struct Token {
    text: String,
    use_until: DateTime<Utc>,
}

/// Keeps the token out of logs.
impl std::fmt::Debug for Token {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Token")
    }
}

/// The parts of the key file that are needed.
#[derive(Deserialize)]
struct Key {
    client_email: String,
    private_key: String,
    token_uri: String,
}

#[derive(Deserialize)]
struct TokenReply {
    access_token: String,
    expires_in: u32,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Page {
    #[serde(default)]
    items: Vec<Value>,
    next_page_token: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Item {
    id: String,
    #[serde(default, deserialize_with = "or_default")]
    status: String,
    #[serde(default, deserialize_with = "or_default")]
    event_type: String,
    #[serde(default, deserialize_with = "or_default")]
    summary: String,
    recurring_event_id: Option<String>,
    start: Option<When>,
    end: Option<When>,
    #[serde(default, deserialize_with = "or_default")]
    attendees: Vec<Attendee>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Attendee {
    /// Whether this is the calendar that was read.
    #[serde(default, rename = "self", deserialize_with = "or_default")]
    is_self: bool,
    #[serde(default, deserialize_with = "or_default")]
    response_status: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct When {
    date: Option<String>,
    date_time: Option<String>,
}

/// Reads `null` like a value that was left out.
fn or_default<'de, D: Deserializer<'de>, T: Deserialize<'de> + Default>(value: D) -> Result<T, D::Error> {
    Ok(Option::deserialize(value)?.unwrap_or_default())
}

impl Google {
    /// Prepares the connection. A problem with the key or the connection
    /// is reported when events are read, so it doesn't keep the board from
    /// starting.
    pub fn new(config: &GoogleConfig) -> Self {
        Self {
            key_file: config.key_file.clone(),
            api_url: config.api_url.clone(),
            client: Client::builder().build().map_err(|e| format!("{:#}", anyhow!(e))),
            token: Mutex::default(),
        }
    }

    /// The events of one calendar that are at least partly in `span`, earliest
    /// first. Recurring events are returned as their single repeats.
    ///
    /// # Errors
    ///
    /// Fails if the key can't be used, Google can't be reached or it refuses
    /// the request. The top-level message is meant for the user.
    pub async fn events(&self, calendar_id: &str, span: &Span) -> Result<Vec<CalendarEvent>> {
        let mut url = Url::parse(&self.api_url).context("The address of the API is wrong.")?;
        url.path_segments_mut()
            .map_err(|()| anyhow!("The address of the API is wrong."))?
            .extend(["calendars", calendar_id, "events"]);
        let time = |t: &DateTime<_>| t.with_timezone(&Utc).to_rfc3339_opts(SecondsFormat::Secs, true);
        url.query_pairs_mut()
            .append_pair("singleEvents", "true")
            .append_pair("orderBy", "startTime")
            .append_pair("maxResults", "2500")
            .append_pair("fields", FIELDS)
            .append_pair("timeMin", &time(&span.start))
            .append_pair("timeMax", &time(&span.end));

        let mut events = Vec::new();
        let mut next: Option<String> = None;
        for _ in 0..MAX_PAGES {
            let mut url = url.clone();
            if let Some(token) = &next {
                url.query_pairs_mut().append_pair("pageToken", token);
            }
            let page = self.page(url).await?;
            events.extend(page.items.into_iter().filter_map(|item| {
                // One odd entry shouldn't hide the others.
                let item = serde_json::from_value(item)
                    .inspect_err(|e| eprintln!("error: skipped an event in {calendar_id}: {e}"));
                to_event(item.ok()?, calendar_id)
            }));
            next = page.next_page_token;
            if next.is_none() {
                return Ok(events);
            }
        }
        bail!("Google's answer has too many pages.")
    }

    fn client(&self) -> Result<&Client> {
        self.client.as_ref().map_err(|e| {
            anyhow!(e.clone()).context("The server can't make secure connections. Check that its CA certificates are installed.")
        })
    }

    async fn page(&self, url: Url) -> Result<Page> {
        let token = self.token().await?;
        let mut reply = self.client()?.get(url.clone()).bearer_auth(&token).send().await.context(UNREACHABLE)?;
        if reply.status() == StatusCode::UNAUTHORIZED {
            // The token can end early, so try once more with a new one.
            self.token.lock().await.take_if(|kept| kept.text == token);
            let token = self.token().await?;
            reply = self.client()?.get(url).bearer_auth(token).send().await.context(UNREACHABLE)?;
        }
        let status = reply.status();
        if status.is_success() {
            return reply.json().await.context("Google sent an answer that TohdohBoard doesn't understand.");
        }
        let text = reply.text().await.unwrap_or_default();
        let error = anyhow!("{status}: {text}");
        Err(match status {
            // Google also answers 404 if the calendar exists but isn't shared.
            StatusCode::NOT_FOUND => {
                let email = self.read_key().await?.client_email;
                error.context(format!("Check its ID, and that it is shared with {email}."))
            }
            StatusCode::FORBIDDEN if text.contains("accessNotConfigured") => {
                error.context("Turn on the Google Calendar API in the service account's Google Cloud project.")
            }
            _ => error.context(format!("Google answered with an error ({status}).")),
        })
    }

    /// A token for the API: the last one while it is valid, else a new one.
    async fn token(&self) -> Result<String> {
        let mut kept = self.token.lock().await;
        if let Some(token) = kept.as_ref().filter(|t| t.use_until > Utc::now()) {
            return Ok(token.text.clone());
        }
        let key = self.read_key().await?;
        let assertion = sign(&key, Utc::now()).context(BAD_KEY)?;
        // Nothing in these values needs URL encoding except the colons.
        let body = format!(
            "grant_type=urn%3Aietf%3Aparams%3Aoauth%3Agrant-type%3Ajwt-bearer&assertion={assertion}"
        );
        let reply = self
            .client()?
            .post(&key.token_uri)
            .header("content-type", "application/x-www-form-urlencoded")
            .body(body)
            .send()
            .await
            .context(UNREACHABLE)?;
        let status = reply.status();
        if !status.is_success() {
            let text = reply.text().await.unwrap_or_default();
            return Err(anyhow!("{status}: {text}").context(
                "Google didn't accept the service account's key. It may have been deleted, or the server's clock may be wrong.",
            ));
        }
        let reply: TokenReply = reply.json().await.context("Google sent no access token.")?;
        let valid = TimeDelta::seconds(reply.expires_in.saturating_sub(60).into());
        *kept = Some(Token {
            text: reply.access_token.clone(),
            use_until: Utc::now() + valid,
        });
        Ok(reply.access_token)
    }

    async fn read_key(&self) -> Result<Key> {
        let text = tokio::fs::read_to_string(&self.key_file)
            .await
            .with_context(|| self.key_file.display().to_string())
            .context("The service account's key file can't be read.")?;
        // The error itself is left out, because it can quote the file.
        serde_json::from_str(&text).map_err(|_| anyhow!(BAD_KEY))
    }
}

/// The message for when there is no answer.
pub const UNREACHABLE: &str = "Google can't be reached.";
const BAD_KEY: &str = "The service account's key file isn't a valid JSON key.";

/// The signed statement that is exchanged for a token.
fn sign(key: &Key, now: DateTime<Utc>) -> Result<String> {
    let der = PrivatePkcs8KeyDer::from_pem_slice(key.private_key.as_bytes())
        .map_err(|e| anyhow!("private_key: {e}"))?;
    let pair = RsaKeyPair::from_pkcs8(der.secret_pkcs8_der()).map_err(|e| anyhow!("private_key: {e}"))?;
    let encode = |value: Value| URL_SAFE_NO_PAD.encode(value.to_string());
    let claims = json!({
        "iss": key.client_email,
        "scope": SCOPE,
        "aud": key.token_uri,
        "iat": now.timestamp(),
        "exp": now.timestamp() + 3600,
    });
    let text = format!("{}.{}", encode(json!({ "alg": "RS256", "typ": "JWT" })), encode(claims));
    let mut signature = vec![0; pair.public_modulus_len()];
    if pair.sign(&RSA_PKCS1_SHA256, &SystemRandom::new(), text.as_bytes(), &mut signature).is_err() {
        bail!("signing failed");
    }
    Ok(format!("{text}.{}", URL_SAFE_NO_PAD.encode(signature)))
}

/// `None` for entries that don't take time: cancelled events, declined
/// invitations, and where someone works that day.
fn to_event(item: Item, calendar_id: &str) -> Option<CalendarEvent> {
    let is_declined = item.attendees.iter().any(|a| a.is_self && a.response_status == "declined");
    if item.status == "cancelled" || item.event_type == "workingLocation" || is_declined {
        return None;
    }
    let (start, end) = (item.start?, item.end?);
    let (all_day, start, end) = match (start.date_time, end.date_time) {
        (Some(start), Some(end)) => (false, start, end),
        _ => (true, start.date?, end.date?),
    };
    Some(CalendarEvent {
        id: item.id,
        calendar_id: calendar_id.to_owned(),
        series_id: item.recurring_event_id,
        title: item.summary,
        all_day,
        start,
        end,
        context_ids: Vec::new(),
    })
}
