//! The only place that calls a model, and so the only place that spends money.
//! It knows nothing about papers or prompts: give it a job and some messages.

use crate::{
    keys::{Keys, Service},
    settings::{Job, Thinking},
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    collections::HashMap,
    fs::{self, File, OpenOptions},
    io::Write,
    path::{Path, PathBuf},
    time::{Duration, SystemTime, UNIX_EPOCH},
};
use tokio::sync::Mutex;

/// Limits from AGENTS.md, in US dollars. Only the user changes these.
pub const PAPER_LIMIT: f64 = 0.50;
pub const TOTAL_LIMIT: f64 = 5.00;

/// Web search, done by OpenRouter during a call. One search per call, always.
const SEARCH_ENGINE: &str = "parallel";
const SEARCH_MODE: &str = "basic";
const SEARCH_RESULTS: usize = 8;
const SEARCH_CHARS: usize = 3000;
/// More than any engine we'd use charges for one search of this size.
const SEARCH_FEE: f64 = 0.01;

pub struct OpenRouter {
    http: reqwest::Client,
    base: String,
    keys: Keys,
    ledger: PathBuf,
    /// Held for a whole call, so two calls can't both fit under the same limit.
    one_at_a_time: Mutex<()>,
}

pub struct Reply {
    pub text: String,
    /// Why the text may be incomplete, if it is.
    pub problem: Option<String>,
    /// What a web search returned, straight from the search engine.
    pub pages: Vec<Page>,
}

pub struct Page {
    pub url: String,
    pub title: String,
    pub text: String,
}

#[derive(Serialize)]
pub struct Spend {
    pub paper: f64,
    pub paper_limit: f64,
    pub total: f64,
    pub total_limit: f64,
    /// True when a real cost never arrived and the worst case is counted.
    pub estimated: bool,
}

/// Each call writes a line with its worst case before anything is sent, then a
/// second line with the real cost. The last line for an id is the one that counts.
#[derive(Serialize, Deserialize)]
struct Entry {
    id: String,
    paper: String,
    #[serde(default)]
    model: String,
    usd: f64,
    actual: bool,
}

/// What OpenRouter lists for a model right now.
struct Listing {
    input: f64,
    output: f64,
    request: f64,
    can_think: bool,
}

impl OpenRouter {
    pub fn new(base: &str, keys: Keys, ledger: PathBuf) -> Self {
        let http = reqwest::Client::builder()
            .connect_timeout(Duration::from_secs(20))
            // Time without hearing anything. There's no limit on the whole reply.
            .read_timeout(Duration::from_secs(180))
            .build()
            .expect("HTTP client");
        OpenRouter {
            http,
            base: base.into(),
            keys,
            ledger,
            one_at_a_time: Mutex::new(()),
        }
    }

    pub fn spend(&self, paper: &str) -> Result<Spend, String> {
        let mut entries = HashMap::new();
        if self.ledger.exists() {
            let text = fs::read_to_string(&self.ledger).map_err(|e| format!("Can't read the spending log: {e}"))?;
            for line in text.lines() {
                let entry: Entry =
                    serde_json::from_str(line).map_err(|e| format!("The spending log is damaged: {e}"))?;
                entries.insert(entry.id.clone(), entry);
            }
        }
        Ok(Spend {
            paper: entries.values().filter(|e| e.paper == paper).map(|e| e.usd).sum(),
            paper_limit: PAPER_LIMIT,
            total: entries.values().map(|e| e.usd).sum(),
            total_limit: TOTAL_LIMIT,
            estimated: entries.values().any(|e| !e.actual),
        })
    }

    /// Makes one paid call. Text is written to a file in `replies` as it arrives,
    /// so a dropped connection keeps what was paid for. Never retries.
    pub async fn call(
        &self,
        paper: &str,
        job: &Job,
        messages: Vec<Value>,
        replies: &Path,
        web_search: bool,
    ) -> Result<Reply, String> {
        let _turn = self.one_at_a_time.lock().await;
        let key = self.keys.get(Service::OpenRouter)?;
        if key.is_empty() {
            return Err("There's no OpenRouter key yet. Add one with the Keys button at the top.".into());
        }

        let price = self.look_up(&job.model).await?;
        if job.thinking != Thinking::None && !price.can_think {
            return Err(format!("Not sent. {} has no thinking levels. Set its thinking to \"none\".", job.model));
        }
        let worst = worst_case(&messages, job.max_tokens, &price, web_search);
        let spend = self.spend(paper)?;
        if spend.paper + worst > PAPER_LIMIT {
            return Err(format!(
                "Not sent. This could cost up to ${worst:.3}, and this paper has used ${:.3} of its ${PAPER_LIMIT:.2} limit.",
                spend.paper
            ));
        }
        if spend.total + worst > TOTAL_LIMIT {
            return Err(format!(
                "Not sent. This could cost up to ${worst:.3}, and ${:.3} of the ${TOTAL_LIMIT:.2} total has been used.",
                spend.total
            ));
        }

        // Everything that could fail on our side happens before money is spent.
        let id = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_millis().to_string();
        fs::create_dir_all(replies).map_err(|e| format!("Can't save replies: {e}"))?;
        let mut file = File::create(replies.join(format!("{id}.md"))).map_err(|e| format!("Can't save replies: {e}"))?;
        self.log(&id, paper, &job.model, worst, false)?;

        let mut body = json!({
            "model": job.model,
            "messages": messages,
            "max_tokens": job.max_tokens,
            "stream": true,
            // Without this, a pricier provider could be picked than the one we checked.
            "provider": {"max_price": {"prompt": price.input * 1e6, "completion": price.output * 1e6}},
        });
        if price.can_think {
            body["reasoning"] = json!({"effort": job.thinking.effort()});
        }
        if web_search {
            body["tools"] = json!([{"type": "openrouter:web_search", "parameters": {
                "engine": SEARCH_ENGINE,
                "mode": SEARCH_MODE,
                "max_uses": 1,
                "max_results": SEARCH_RESULTS,
                "max_total_results": SEARCH_RESULTS,
                "max_characters": SEARCH_CHARS,
            }}]);
        }
        let url = format!("{}/chat/completions", self.base);
        let sent = self.http.post(url).bearer_auth(&key).json(&body).send().await;
        let mut response = match sent {
            Ok(r) => r,
            Err(e) => {
                if e.is_connect() {
                    self.log(&id, paper, &job.model, 0.0, true)?; // It never got there.
                }
                return Err(format!("Couldn't reach OpenRouter: {}", explain(&e)));
            }
        };
        let status = response.status();
        if !status.is_success() {
            if status.is_client_error() {
                self.log(&id, paper, &job.model, 0.0, true)?; // Turned away, not charged.
            }
            let body: Value = response.json().await.unwrap_or_default();
            let why = body["error"]["message"].as_str().unwrap_or("no reason given");
            return Err(format!("OpenRouter refused ({}): {why}", status.as_u16()));
        }

        let mut stream = Stream::default();
        let mut problem = None;
        while !stream.done {
            match response.chunk().await {
                Ok(Some(bytes)) => {
                    let new = stream.feed(&bytes);
                    if let Err(e) = file.write_all(new.as_bytes()) {
                        problem.get_or_insert(format!("This couldn't be saved to disk: {e}"));
                    }
                }
                Ok(None) => break,
                Err(e) => {
                    problem = Some(format!("The connection dropped partway: {}", explain(&e)));
                    break;
                }
            }
        }
        if let Some(cost) = stream.cost {
            self.log(&id, paper, &job.model, cost, true)?;
        }
        let problem = stream.error.or(problem).or(match stream.finish.as_deref() {
            Some("stop") => None,
            Some("length") => Some("It hit the length limit and stopped early.".into()),
            Some(other) => Some(format!("It stopped early ({other}).")),
            None => Some("The reply was cut off partway.".into()),
        });
        if stream.text.trim().is_empty() && stream.pages.is_empty() {
            return Err(problem.unwrap_or_else(|| "The model sent back nothing.".into()));
        }
        Ok(Reply { text: stream.text, problem, pages: stream.pages })
    }

    async fn look_up(&self, name: &str) -> Result<Listing, String> {
        let get = async {
            let r = self.http.get(format!("{}/models", self.base)).send().await?;
            r.error_for_status()?.json::<Value>().await
        };
        let body = get.await.map_err(|e| format!("Not sent. Couldn't check current prices: {}", explain(&e)))?;
        let model = body["data"].as_array().and_then(|all| all.iter().find(|m| m["id"] == name));
        let model = model.ok_or_else(|| format!("Not sent. OpenRouter doesn't list a model called {name}."))?;
        let read = |field: &str| model["pricing"][field].as_str()?.parse::<f64>().ok().filter(|p| *p >= 0.0);
        match (read("prompt"), read("completion")) {
            (Some(input), Some(output)) => Ok(Listing {
                input,
                output,
                request: read("request").unwrap_or(0.0),
                can_think: model["supported_parameters"].as_array().is_some_and(|p| p.iter().any(|p| p == "reasoning")),
            }),
            _ => Err(format!("Not sent. OpenRouter has no fixed price for {name}.")),
        }
    }

    fn log(&self, id: &str, paper: &str, model: &str, usd: f64, actual: bool) -> Result<(), String> {
        let entry = Entry { id: id.into(), paper: paper.into(), model: model.into(), usd, actual };
        let write = || -> std::io::Result<()> {
            if let Some(dir) = self.ledger.parent() {
                fs::create_dir_all(dir)?;
            }
            let mut file = OpenOptions::new().create(true).append(true).open(&self.ledger)?;
            file.write_all((serde_json::to_string(&entry)? + "\n").as_bytes())
        };
        write().map_err(|e| format!("Can't write the spending log: {e}"))
    }
}

/// A token is at least one byte, so counting bytes can't undercount the input.
/// A search makes the model run twice, the second time with the results added.
fn worst_case(messages: &[Value], max_tokens: u32, price: &Listing, web_search: bool) -> f64 {
    let input: usize = messages.iter().map(|m| m["content"].as_str().unwrap_or("").len() + 50).sum();
    let once = input as f64 * price.input + max_tokens as f64 * price.output + price.request;
    if !web_search {
        return once;
    }
    // Two tokens a character covers languages where one character is several tokens.
    2.0 * once + (SEARCH_RESULTS * SEARCH_CHARS * 2) as f64 * price.input + SEARCH_FEE
}

pub fn explain(e: &reqwest::Error) -> String {
    // The address can hold a key, so it's never shown.
    let mut text = match e.is_timeout() {
        true => "it took too long".to_string(),
        false => "the connection failed".to_string(),
    };
    if let Some(status) = e.status() {
        text = format!("it answered {status}");
    }
    let mut source = std::error::Error::source(e);
    while let Some(s) = source {
        text = format!("{text}: {s}");
        source = s.source();
    }
    text
}

/// Reads OpenRouter's event stream.
#[derive(Default)]
struct Stream {
    pending: Vec<u8>,
    text: String,
    finish: Option<String>,
    cost: Option<f64>,
    pages: Vec<Page>,
    error: Option<String>,
    done: bool,
}

impl Stream {
    /// Takes raw bytes, returns any new text. Lines and characters can be split
    /// across chunks, so only whole lines are read.
    fn feed(&mut self, bytes: &[u8]) -> String {
        self.pending.extend_from_slice(bytes);
        let mut new = String::new();
        while let Some(end) = self.pending.iter().position(|b| *b == b'\n') {
            let line: Vec<u8> = self.pending.drain(..=end).collect();
            let line = String::from_utf8_lossy(&line);
            let Some(data) = line.trim().strip_prefix("data:") else { continue };
            if data.trim() == "[DONE]" {
                self.done = true;
                continue;
            }
            let Ok(event) = serde_json::from_str::<Value>(data) else { continue };
            if let Some(message) = event["error"]["message"].as_str() {
                self.error = Some(format!("The model stopped with an error: {message}"));
            }
            if let Some(cost) = event["usage"]["cost"].as_f64() {
                self.cost = Some(cost);
            }
            let choice = &event["choices"][0];
            if let Some(text) = choice["delta"]["content"].as_str() {
                new.push_str(text);
            }
            for found in choice["delta"]["annotations"].as_array().into_iter().flatten() {
                let get = |field: &str| found["url_citation"][field].as_str().unwrap_or("").to_string();
                let page = Page { url: get("url"), title: get("title"), text: get("content") };
                if !page.url.is_empty() && !self.pages.iter().any(|p| p.url == page.url) {
                    self.pages.push(page);
                }
            }
            if let Some(finish) = choice["finish_reason"].as_str() {
                self.finish = Some(finish.into());
            }
        }
        self.text.push_str(&new);
        new
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::{Json, Router, routing};
    use std::sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    };

    const GOOD: &str = "data: {\"choices\":[{\"delta\":{\"content\":\"Caf\u{e9} \"}}]}\n\n\
        : OPENROUTER PROCESSING\n\n\
        data: {\"choices\":[{\"delta\":{\"content\":\"open.\"},\"finish_reason\":\"stop\"}]}\n\n\
        data: {\"choices\":[{\"delta\":{\"content\":\"\"},\"finish_reason\":\"stop\"}],\"usage\":{\"cost\":0.0123}}\n\n\
        data: [DONE]\n\n";

    /// A stand-in OpenRouter: output costs $10 per million tokens.
    async fn fake(test: &str, reply: &'static str) -> (OpenRouter, PathBuf, Arc<AtomicUsize>) {
        let calls = Arc::new(AtomicUsize::new(0));
        let counter = calls.clone();
        let prices = json!({"data": [{"id": "m", "pricing": {"prompt": "0.000002", "completion": "0.00001"}}]});
        let app = Router::new()
            .route("/models", routing::get(move || async { Json(prices) }))
            .route(
                "/chat/completions",
                routing::post(move || async move {
                    counter.fetch_add(1, Ordering::SeqCst);
                    reply
                }),
            );
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        tokio::spawn(async move { axum::serve(listener, app).await });
        let dir = std::env::temp_dir().join(format!("cowriter-{test}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        (OpenRouter::new(&base, Keys::fixed("test-key"), dir.join("spend.jsonl")), dir, calls)
    }

    fn job() -> Job {
        Job { model: "m".into(), thinking: Thinking::None, max_tokens: 1000 }
    }

    fn hello() -> Vec<Value> {
        vec![json!({"role": "user", "content": "hello"})]
    }

    #[tokio::test]
    async fn records_the_cost_openrouter_returned() {
        let (model, dir, _) = fake("cost", GOOD).await;
        let reply = model.call("a", &job(), hello(), &dir, false).await.unwrap();
        assert_eq!(reply.text, "Caf\u{e9} open.");
        assert!(reply.problem.is_none());
        let spend = model.spend("a").unwrap();
        assert_eq!((spend.paper, spend.total, spend.estimated), (0.0123, 0.0123, false));
        assert_eq!(model.spend("b").unwrap().paper, 0.0);
    }

    #[tokio::test]
    async fn refuses_before_sending_when_a_paper_could_go_over() {
        let (model, dir, calls) = fake("paper-limit", GOOD).await;
        model.log("1", "a", "m", 0.495, true).unwrap();
        let error = model.call("a", &job(), hello(), &dir, false).await.err().unwrap();
        assert!(error.starts_with("Not sent."), "{error}");
        assert_eq!(calls.load(Ordering::SeqCst), 0);
        // Another paper still has room.
        assert!(model.call("b", &job(), hello(), &dir, false).await.is_ok());
    }

    #[tokio::test]
    async fn refuses_before_sending_when_the_total_could_go_over() {
        let (model, dir, calls) = fake("total-limit", GOOD).await;
        for n in 0..10 {
            model.log(&n.to_string(), &n.to_string(), "m", 0.4995, true).unwrap();
        }
        let error = model.call("new", &job(), hello(), &dir, false).await.err().unwrap();
        assert!(error.contains("total"), "{error}");
        assert_eq!(calls.load(Ordering::SeqCst), 0);
    }

    #[tokio::test]
    async fn a_cut_off_reply_is_kept_and_not_retried() {
        let half = "data: {\"choices\":[{\"delta\":{\"content\":\"Half a thought\"}}]}\n\n";
        let (model, dir, calls) = fake("cut-off", half).await;
        let replies = dir.join("replies");
        let reply = model.call("a", &job(), hello(), &replies, false).await.unwrap();
        assert_eq!(reply.text, "Half a thought");
        assert!(reply.problem.is_some());
        let saved = fs::read_dir(&replies).unwrap().next().unwrap().unwrap().path();
        assert_eq!(fs::read_to_string(saved).unwrap(), "Half a thought");
        assert_eq!(calls.load(Ordering::SeqCst), 1);
        // No cost arrived, so the worst case stays on the books.
        let spend = model.spend("a").unwrap();
        assert!(spend.estimated && spend.paper > 0.01, "{}", spend.paper);
    }

    #[tokio::test]
    async fn search_fees_count_towards_the_limit() {
        let (model, dir, calls) = fake("search-fee", GOOD).await;
        model.log("1", "a", "m", 0.485, true).unwrap();
        assert!(model.call("a", &job(), hello(), &dir, true).await.is_err());
        assert_eq!(calls.load(Ordering::SeqCst), 0);
        assert!(model.call("a", &job(), hello(), &dir, false).await.is_ok());
    }

    #[tokio::test]
    async fn a_bad_model_choice_is_refused_before_sending() {
        let (model, dir, calls) = fake("bad-choice", GOOD).await;
        let unknown = Job { model: "nope".into(), ..job() };
        let cannot_think = Job { thinking: Thinking::High, ..job() };
        for bad in [unknown, cannot_think] {
            assert!(model.call("a", &bad, hello(), &dir, false).await.err().unwrap().starts_with("Not sent."));
        }
        assert_eq!(calls.load(Ordering::SeqCst), 0);
    }

    #[test]
    fn text_survives_being_split_anywhere() {
        for size in 1..40 {
            let mut stream = Stream::default();
            for chunk in GOOD.as_bytes().chunks(size) {
                stream.feed(chunk);
            }
            assert_eq!((stream.text.as_str(), stream.cost, stream.done), ("Caf\u{e9} open.", Some(0.0123), true));
        }
    }
}
