//! **galata-markets, as the control room reads and switches it.**
//!
//! Everything shown comes from galata-markets, and every control is one
//! request to it. The app keeps no state of its own about an algo.
//!
//! **The token goes only in the `Authorization` header, only to the saved
//! address.** No error carries the token or a URL.
//!
//! **A write is sent once.** One that gets no answer is reported as
//! [`MarketsError::Unanswered`], which means it may or may not have gone
//! through; nothing here sends it again.

use std::collections::BTreeMap;
use std::time::Duration;

use reqwest::header::AUTHORIZATION;
use reqwest::{Method, StatusCode, redirect};
use serde::Deserialize;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};

use crate::address::Address;

/// How often the Algos section reads while it is shown.
pub const EVERY: Duration = Duration::from_secs(3);

/// Why galata-markets could not be read, or a write was not made.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum MarketsError {
    /// A read got no answer.
    #[error("galata-markets did not answer.")]
    Unreachable,
    /// A write got no answer: it may or may not have gone through.
    #[error("galata-markets did not answer. The change may or may not have gone through.")]
    Unanswered,
    #[error("galata-markets refused the token.")]
    TokenRefused,
    #[error("galata-markets does not grant this token that.")]
    NotGranted,
    /// galata-markets refused, and said why.
    #[error("{0}")]
    Refused(String),
    #[error("galata-markets has nothing by that name.")]
    NotFound,
    #[error("galata-markets cannot do that now.")]
    Unavailable,
    #[error("galata-markets answered unexpectedly ({status}).")]
    Unexpected { status: u16 },
}

/// A runner's last order, by its client id and its answer.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct LastOrder {
    #[serde(default)]
    pub client_order_id: Option<String>,
    #[serde(default)]
    pub status: Option<String>,
}

/// A runner's last failure.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct LastFailure {
    #[serde(default)]
    pub at_micros: Option<i64>,
    #[serde(default)]
    pub what: Option<String>,
}

/// One start of an algo's service.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Start {
    pub at_micros: i64,
    #[serde(default)]
    pub outcome: Option<String>,
}

/// How an algo's runner stands, as galata-markets serves it.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Status {
    /// `fresh`, `stale` or `never`.
    pub freshness: String,
    /// `yes`, `no` or `unknown`.
    pub follows: String,
    #[serde(default)]
    pub written_at_micros: Option<i64>,
    #[serde(default)]
    pub run: Option<String>,
    #[serde(default)]
    pub phase: Option<String>,
    #[serde(default)]
    pub enabled: Option<bool>,
    /// `None` from a runner built before pauses.
    #[serde(default)]
    pub paused: Option<bool>,
    #[serde(default)]
    pub last_market_micros: Option<i64>,
    #[serde(default)]
    pub last_order: Option<LastOrder>,
    #[serde(default)]
    pub last_failure: Option<LastFailure>,
    #[serde(default)]
    pub starts: Vec<Start>,
    /// Its params (`add-algo-params`); `None` from a galata-markets that
    /// serves none yet.
    #[serde(default)]
    pub params: Option<crate::tuning::ParamsStatus>,
}

/// One algo: its record, and its runner's status beside it.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Algo {
    pub name: String,
    pub strategy: String,
    pub venue: String,
    pub alias: String,
    pub enabled: bool,
    #[serde(default)]
    pub paused: bool,
    #[serde(default)]
    pub changed_by: String,
    #[serde(default)]
    pub changed_at: i64,
    /// The instruments it may trade, each with its asset class where stated.
    #[serde(default)]
    pub scope: Vec<crate::tuning::ScopeEntry>,
    /// Its limits; `None` where the record states none.
    #[serde(default)]
    pub limits: Option<crate::tuning::Limits>,
    /// The values set for its params, by name.
    #[serde(default)]
    pub params: serde_json::Map<String, Value>,
    /// `None` from a galata-markets that serves no status yet.
    #[serde(default)]
    pub status: Option<Status>,
}

impl Algo {
    /// `<venue>/<alias>`.
    pub fn account(&self) -> String {
        format!("{}/{}", self.venue, self.alias)
    }

    /// Whether it trades a paper account.
    pub fn on_paper(&self) -> bool {
        self.venue == "paper"
    }
}

#[derive(Deserialize)]
struct AlgoList {
    algos: Vec<Algo>,
}

/// A strategy's PnL over one period. Amounts are decimal text, as served;
/// `None` is a figure galata-markets could not state.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
pub struct Figures {
    #[serde(default)]
    pub realised: Option<String>,
    #[serde(default)]
    pub unrealised: Option<String>,
    #[serde(default)]
    pub fees: Option<String>,
    #[serde(default)]
    pub funding: Option<String>,
    #[serde(default)]
    pub total: Option<String>,
    /// A mark older than a minute: no unrealised PnL or total is stated.
    #[serde(default)]
    pub stale: bool,
}

/// A strategy's figures for one period of its account.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PeriodFigures {
    /// The paper epoch; `None` for a real account.
    pub epoch: Option<u32>,
    /// Whether `total` counts unrealised PnL: only over the whole epoch.
    pub total_includes_unrealised: bool,
    /// `None` where the strategy has traded nothing in the epoch.
    pub figures: Option<Figures>,
}

#[derive(Deserialize)]
struct StrategyRow {
    strategy: String,
    #[serde(flatten)]
    figures: Figures,
}

#[derive(Deserialize)]
struct StrategyList {
    #[serde(default)]
    epoch: Option<u32>,
    #[serde(default)]
    total_includes_unrealised: bool,
    #[serde(default)]
    strategies: Vec<StrategyRow>,
}

/// One instrument a strategy holds or has traded, as of now.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Holding {
    pub ticker: String,
    #[serde(default)]
    pub size: Option<String>,
    #[serde(default)]
    pub entry: Option<String>,
    #[serde(default)]
    pub mark: Option<String>,
    #[serde(default)]
    pub unrealised: Option<String>,
}

#[derive(Deserialize)]
struct Holdings {
    #[serde(default)]
    instruments: Vec<Holding>,
}

/// One fill attributed to a strategy.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Fill {
    #[serde(default)]
    pub at_micros: Option<i64>,
    #[serde(default)]
    pub ticker: Option<String>,
    #[serde(default)]
    pub side: Option<String>,
    #[serde(default)]
    pub size: Option<String>,
    #[serde(default)]
    pub price: Option<String>,
    #[serde(default)]
    pub fee: Option<String>,
    #[serde(default)]
    pub closed_pnl: Option<String>,
    #[serde(default)]
    pub order_id: Option<String>,
}

#[derive(Deserialize)]
struct Fills {
    #[serde(default)]
    rows: Vec<Fill>,
}

/// One period's counts. A logged count is `None` where galata-markets holds
/// no complete record of the period: unknown, never zero.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
pub struct Counts {
    #[serde(default)]
    pub from_micros: Option<i64>,
    #[serde(default)]
    pub fills: Option<u64>,
    #[serde(default)]
    pub orders_placed: Option<u64>,
    #[serde(default)]
    pub orders_refused: Option<u64>,
    /// Whatever the algo declares, by the name it gave.
    #[serde(default)]
    pub counters: BTreeMap<String, Option<u64>>,
    /// When counting began, where the period starts before it.
    #[serde(default)]
    pub counted_from_micros: Option<i64>,
}

/// An algo's counts, by period: `24h`, `7d`, `30d` and `epoch`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
pub struct Activity {
    #[serde(default)]
    pub epoch: Option<u32>,
    #[serde(default)]
    pub periods: BTreeMap<String, Counts>,
}

/// One kept change of an algo's record.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Change {
    pub action: String,
    #[serde(default)]
    pub by: String,
    #[serde(default)]
    pub at: i64,
    /// On a disable or a pause: how many orders it cancelled.
    #[serde(default)]
    pub cancelled: Option<u64>,
}

#[derive(Deserialize)]
struct Changes {
    #[serde(default)]
    changes: Vec<Change>,
}

/// What a switch answered.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
pub struct Switched {
    /// `false` where the algo already stood that way.
    #[serde(default = "yes")]
    pub changed: bool,
    /// Orders cancelled by a disable or a pause.
    #[serde(default)]
    pub cancelled: Option<u64>,
    /// Cancels the broker did not store: orders that may still rest.
    #[serde(default)]
    pub unacknowledged: Vec<String>,
}

fn yes() -> bool {
    true
}

/// What a change of params answered.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
pub struct ParamsChanged {
    /// `false` where they already stood so.
    #[serde(default = "yes")]
    pub changed: bool,
    /// The values set after it.
    #[serde(default)]
    pub params: serde_json::Map<String, Value>,
}

/// What a change of limits answered.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
pub struct LimitsChanged {
    /// `false` where they already stood so.
    #[serde(default = "yes")]
    pub changed: bool,
    /// Resting orders the lower limits now refuse, cancelled.
    #[serde(default)]
    pub cancelled: Option<u64>,
    /// Cancels the broker did not store: orders that may still rest.
    #[serde(default)]
    pub unacknowledged: Vec<String>,
}

/// What a reset answered.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Reset {
    /// The epoch the account is now in.
    pub epoch: u32,
}

/// A switch of an algo's record.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Switch {
    Enable,
    Disable,
    Pause,
    Resume,
}

impl Switch {
    /// The route's last segment.
    pub fn verb(self) -> &'static str {
        match self {
            Switch::Enable => "enable",
            Switch::Disable => "disable",
            Switch::Pause => "pause",
            Switch::Resume => "resume",
        }
    }
}

/// The periods the section shows, as galata-markets names them, with the
/// name its activity gives each.
pub const PERIODS: [(&str, &str, &str); 4] = [
    ("24h", "24h", "24 hours"),
    ("7d", "7d", "1 week"),
    ("30d", "30d", "1 month"),
    ("all", "epoch", "All time"),
];

/// galata-markets at one address, with one token.
#[derive(Clone)]
pub struct Client {
    http: reqwest::Client,
    url: Address,
    token: String,
}

impl std::fmt::Debug for Client {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        // Never the token.
        f.debug_struct("Client").field("url", &self.url).finish()
    }
}

impl Client {
    pub fn new(url: Address, token: impl Into<String>) -> Self {
        let _ = rustls::crypto::aws_lc_rs::default_provider().install_default();
        let http = reqwest::Client::builder()
            .connect_timeout(Duration::from_secs(3))
            .timeout(Duration::from_secs(10))
            .redirect(redirect::Policy::none())
            .user_agent(concat!("galata-controlroom/", env!("CARGO_PKG_VERSION")))
            .build()
            .expect("the HTTP client builds with static settings");
        Self {
            http,
            url,
            token: token.into().trim().to_string(),
        }
    }

    async fn ask<T: DeserializeOwned>(
        &self,
        method: Method,
        path: &str,
        body: Option<Value>,
    ) -> Result<T, MarketsError> {
        let write = method != Method::GET;
        let mut request = self
            .http
            .request(method, self.url.route(path))
            .header(AUTHORIZATION, format!("Bearer {}", self.token));
        if let Some(body) = body {
            request = request.json(&body);
        }
        // The library's error names the URL; it is dropped here.
        let answer = request.send().await.map_err(|_| {
            if write {
                MarketsError::Unanswered
            } else {
                MarketsError::Unreachable
            }
        })?;
        let status = answer.status();
        if status.is_success() {
            return answer.json().await.map_err(|_| MarketsError::Unexpected {
                status: status.as_u16(),
            });
        }
        let said = answer
            .json::<Value>()
            .await
            .ok()
            .and_then(|v| v["error"].as_str().map(str::to_string));
        Err(match status {
            StatusCode::UNAUTHORIZED => MarketsError::TokenRefused,
            // A refusal with a reason is the reason: "algo a1 is disabled".
            StatusCode::FORBIDDEN
            | StatusCode::CONFLICT
            | StatusCode::UNPROCESSABLE_ENTITY
            | StatusCode::BAD_REQUEST => match said {
                Some(why) => MarketsError::Refused(why),
                None if status == StatusCode::FORBIDDEN => MarketsError::NotGranted,
                None => MarketsError::Unexpected {
                    status: status.as_u16(),
                },
            },
            StatusCode::NOT_FOUND => MarketsError::NotFound,
            StatusCode::SERVICE_UNAVAILABLE => MarketsError::Unavailable,
            other => MarketsError::Unexpected {
                status: other.as_u16(),
            },
        })
    }

    async fn get<T: DeserializeOwned>(&self, path: &str) -> Result<T, MarketsError> {
        self.ask(Method::GET, path, None).await
    }

    /// `GET /v1/algos`: every algo, each with its status.
    pub async fn algos(&self) -> Result<Vec<Algo>, MarketsError> {
        Ok(self.get::<AlgoList>("/v1/algos").await?.algos)
    }

    /// An algo's strategy's figures over one period (`24h`, `7d`, `30d`,
    /// `all`) of its account's current epoch, or of an earlier epoch named.
    /// A strategy that has traded nothing has no figures.
    pub async fn figures(
        &self,
        algo: &Algo,
        period: &str,
        epoch: Option<u32>,
    ) -> Result<PeriodFigures, MarketsError> {
        let mut path = format!(
            "/v1/strategies/{}/{}?period={period}",
            algo.venue, algo.alias
        );
        if let Some(epoch) = epoch {
            path.push_str(&format!("&epoch={epoch}"));
        }
        let list: StrategyList = self.get(&path).await?;
        Ok(PeriodFigures {
            epoch: list.epoch,
            total_includes_unrealised: list.total_includes_unrealised,
            figures: list
                .strategies
                .into_iter()
                .find(|row| row.strategy == algo.strategy)
                .map(|row| row.figures),
        })
    }

    /// What the algo's strategy holds now; nothing where it has not traded.
    pub async fn holdings(&self, algo: &Algo) -> Result<Vec<Holding>, MarketsError> {
        let path = format!(
            "/v1/strategies/{}/{}/{}",
            algo.venue, algo.alias, algo.strategy
        );
        match self.get::<Holdings>(&path).await {
            Ok(h) => Ok(h.instruments),
            Err(MarketsError::NotFound) => Ok(Vec::new()),
            Err(e) => Err(e),
        }
    }

    /// The fills attributed to the algo's strategy, newest first, in its
    /// account's current epoch or an earlier one named; an opening holding
    /// is left out.
    pub async fn fills(&self, algo: &Algo, epoch: Option<u32>) -> Result<Vec<Fill>, MarketsError> {
        let mut path = format!(
            "/v1/strategies/{}/{}/{}/fills",
            algo.venue, algo.alias, algo.strategy
        );
        if let Some(epoch) = epoch {
            path.push_str(&format!("?epoch={epoch}"));
        }
        let fills: Fills = self.get(&path).await?;
        Ok(fills
            .rows
            .into_iter()
            .filter(|f| {
                !f.order_id
                    .as_deref()
                    .is_some_and(|id| id.starts_with("opening:"))
            })
            .collect())
    }

    /// `GET /v1/algos/{name}/activity`: its counts by period. `None` from a
    /// galata-markets that keeps none yet.
    pub async fn activity(
        &self,
        name: &str,
        epoch: Option<u32>,
    ) -> Result<Option<Activity>, MarketsError> {
        let mut path = format!("/v1/algos/{name}/activity");
        if let Some(epoch) = epoch {
            path.push_str(&format!("?epoch={epoch}"));
        }
        match self.get::<Activity>(&path).await {
            Ok(a) => Ok(Some(a)),
            Err(MarketsError::NotFound) => Ok(None),
            Err(e) => Err(e),
        }
    }

    /// `GET /v1/algos/{name}/changes`: every kept change, newest first.
    pub async fn changes(&self, name: &str) -> Result<Vec<Change>, MarketsError> {
        let mut changes = self
            .get::<Changes>(&format!("/v1/algos/{name}/changes"))
            .await?
            .changes;
        changes.reverse();
        Ok(changes)
    }

    /// One switch of an algo's record, sent once.
    pub async fn switch(&self, name: &str, switch: Switch) -> Result<Switched, MarketsError> {
        self.ask(
            Method::POST,
            &format!("/v1/algos/{name}/{}", switch.verb()),
            None,
        )
        .await
    }

    /// `PUT /v1/algos/{name}/params`: values set, merged by key for a param
    /// set per class or instrument, and values cleared, each `(name, key)`.
    /// Sent once.
    pub async fn set_params(
        &self,
        name: &str,
        set: &serde_json::Map<String, Value>,
        clear: &[(String, Option<String>)],
    ) -> Result<ParamsChanged, MarketsError> {
        let clear: Vec<Value> = clear
            .iter()
            .map(|(name, key)| match key {
                Some(key) => json!({ "name": name, "key": key }),
                None => json!({ "name": name }),
            })
            .collect();
        self.ask(
            Method::PUT,
            &format!("/v1/algos/{name}/params"),
            Some(json!({ "set": set, "clear": clear })),
        )
        .await
    }

    /// `PUT /v1/algos/{name}/limits`: the record's limits replaced whole.
    /// Sent once.
    pub async fn set_limits(
        &self,
        name: &str,
        limits: &crate::tuning::Limits,
    ) -> Result<LimitsChanged, MarketsError> {
        let body = serde_json::to_value(limits).expect("limits serialise");
        self.ask(Method::PUT, &format!("/v1/algos/{name}/limits"), Some(body))
            .await
    }

    /// Reset a paper account to `cash`, starting a new epoch: sent once.
    pub async fn reset(&self, alias: &str, cash: &str) -> Result<Reset, MarketsError> {
        self.ask(
            Method::POST,
            &format!("/v1/paper/accounts/{alias}/reset"),
            Some(json!({ "cash": cash })),
        )
        .await
    }
}
