mod cite;
mod keys;
mod openrouter;
mod papers;
mod prompts;
mod search;
mod settings;
mod sources;

use axum::{
    Json, Router,
    body::Bytes,
    extract::{DefaultBodyLimit, Path, Query, Request, State},
    http::{Method, StatusCode, header},
    middleware::{self, Next},
    response::{Html, IntoResponse, Response},
    routing::{get, post, put},
};
use cite::Details;
use keys::{Keys, Service};
use openrouter::OpenRouter;
use papers::{Message, Papers};
use search::OpenAlex;
use serde::Deserialize;
use serde_json::{Value, json};
use sources::{Found, Sources};
use std::{env, sync::Arc};

const ADDRESS: &str = "127.0.0.1:4747";

struct App {
    papers: Papers,
    openrouter: OpenRouter,
    openalex: OpenAlex,
    keys: Keys,
}

impl App {
    fn sources(&self, name: &str) -> Result<Sources, String> {
        Ok(Sources { dir: self.papers.dir(name)?.join("sources") })
    }
}

type Shared = State<Arc<App>>;
type Answer = Result<Json<Value>, Problem>;

/// Something to tell the user, in words.
struct Problem(String);

impl From<String> for Problem {
    fn from(text: String) -> Self {
        Problem(text)
    }
}

impl IntoResponse for Problem {
    fn into_response(self) -> Response {
        (StatusCode::BAD_REQUEST, Json(json!({"error": self.0}))).into_response()
    }
}

#[tokio::main]
async fn main() {
    let keys = Keys::new();
    // These two are only for trying the page against a stand-in server.
    let base = env::var("OPENROUTER_BASE_URL").unwrap_or("https://openrouter.ai/api/v1".into());
    let alex_base = env::var("OPENALEX_BASE_URL").unwrap_or("https://api.openalex.org".into());
    let app = Arc::new(App {
        papers: Papers { root: "papers".into() },
        openrouter: OpenRouter::new(&base, keys.clone(), ".spend/log.jsonl".into()),
        openalex: OpenAlex::new(&alex_base, keys.clone()),
        keys,
    });
    let router = Router::new()
        .route("/", get(|| async { Html(include_str!("page.html")) }))
        .route("/api/keys", get(key_status).put(set_key))
        .route("/api/papers", get(list).post(create))
        .route("/api/papers/{name}", get(open))
        .route("/api/papers/{name}/ask", post(ask))
        .route("/api/papers/{name}/feed", post(feed))
        .route("/api/papers/{name}/find", post(find))
        .route("/api/papers/{name}/sources", post(save_source))
        .route("/api/papers/{name}/sources/{key}", put(edit_source).delete(remove_source))
        .route("/api/papers/{name}/upload", post(upload).layer(DefaultBodyLimit::max(60_000_000)))
        .route("/api/papers/{name}/style", put(set_style))
        .route("/api/papers/{name}/finished", get(finished))
        .route("/api/papers/{name}/{file}", put(save))
        .layer(middleware::from_fn(only_this_page))
        .with_state(app);

    let listener = match tokio::net::TcpListener::bind(ADDRESS).await {
        Ok(l) => l,
        Err(e) => {
            eprintln!("Couldn't start on {ADDRESS}: {e}. Is it already running?");
            std::process::exit(1);
        }
    };
    println!("Clippy Cowriter is running. Open http://{ADDRESS} in your browser.");
    println!("Your papers are in {}", env::current_dir().unwrap_or_default().join("papers").display());
    axum::serve(listener, router).await.expect("server");
}

/// Stops other websites from reading drafts or spending money through this
/// server by pointing their own address at it.
async fn only_this_page(request: Request, next: Next) -> Response {
    let host = request.headers().get(header::HOST).and_then(|h| h.to_str().ok());
    let ours = |a: &str| a == ADDRESS || a == "localhost:4747";
    let origin = request.headers().get(header::ORIGIN).map(|o| o.to_str().unwrap_or(""));
    let from_us = origin.is_none_or(|o| o.strip_prefix("http://").is_some_and(ours));
    if host.is_some_and(ours) && (from_us || request.method() == Method::GET) {
        next.run(request).await
    } else {
        StatusCode::FORBIDDEN.into_response()
    }
}

/// Says which keys there are, never what they are.
async fn key_status(State(app): Shared) -> Answer {
    Ok(Json(json!({
        "openrouter": app.keys.status(Service::OpenRouter)?,
        "openalex": app.keys.status(Service::OpenAlex)?,
    })))
}

#[derive(Deserialize)]
struct SetKey {
    service: Service,
    key: String,
}

async fn set_key(State(app): Shared, Json(new): Json<SetKey>) -> Answer {
    app.keys.set(new.service, &new.key)?;
    key_status(State(app)).await
}

async fn list(State(app): Shared) -> Answer {
    Ok(Json(json!(app.papers.list().map_err(|e| e.to_string())?)))
}

#[derive(Deserialize)]
struct Create {
    name: String,
}

async fn create(State(app): Shared, Json(new): Json<Create>) -> Answer {
    app.papers.create(&new.name)?;
    Ok(Json(json!({})))
}

async fn open(State(app): Shared, Path(name): Path<String>) -> Answer {
    let paper = app.papers.load(&name)?;
    let dir = app.papers.dir(&name)?;
    let kept = |file: &str| -> Result<Value, String> {
        let text = papers::read(&dir.join(file))?;
        Ok(serde_json::from_str(&text).unwrap_or(Value::Null))
    };
    Ok(Json(json!({
        "paper": paper,
        "spend": app.openrouter.spend(&name)?,
        "sources": app.sources(&name)?.list()?,
        "style": style(&app, &name)?,
        "feed": kept("feed.json")?,
        "found": kept("found.json")?,
    })))
}

/// The citation style picked for a paper.
fn style(app: &App, name: &str) -> Result<String, String> {
    let style = papers::read(&app.papers.dir(name)?.join("style.txt"))?;
    Ok(if style.trim().is_empty() { "apa".into() } else { style.trim().into() })
}

#[derive(Deserialize)]
struct Style {
    style: String,
}

async fn set_style(State(app): Shared, Path(name): Path<String>, Json(new): Json<Style>) -> Answer {
    if !cite::STYLES.iter().any(|s| s.0 == new.style) {
        return Err(Problem("Unknown citation style.".into()));
    }
    app.papers.load(&name)?;
    papers::write(&app.papers.dir(&name)?.join("style.txt"), &new.style)?;
    Ok(Json(json!({})))
}

async fn finished(State(app): Shared, Path(name): Path<String>) -> Answer {
    let draft = app.papers.load(&name)?.draft;
    let sources = app.sources(&name)?.list()?.into_iter().map(|s| (s.key, s.details)).collect();
    let (text, missing) = cite::finish(&draft, &sources, &style(&app, &name)?)?;
    Ok(Json(json!({"text": text, "missing": missing})))
}

#[derive(Deserialize)]
struct Feed {
    topic: String,
    /// The user's own date, YYYY-MM-DD.
    today: String,
}

/// Recent papers and news. Either half can fail without losing the other.
async fn feed(State(app): Shared, Path(name): Path<String>, Json(ask): Json<Feed>) -> Answer {
    let task = tokio::spawn(async move {
        app.papers.load(&name)?;
        let year: u32 = ask.today.get(..4).and_then(|y| y.parse().ok()).ok_or("The date is missing.")?;
        let since = format!("{}{}", year - 1, &ask.today[4..]).replace("-02-29", "-02-28");
        let mut problems = Vec::new();
        let mut papers = app.openalex.search(&ask.topic, Some(&since)).await.unwrap_or_else(|e| {
            problems.push(e);
            Vec::new()
        });
        let mut news = web(&app, &name, prompts::web(&ask.topic, Some(&ask.today))).await.unwrap_or_else(|e| {
            problems.push(e);
            Vec::new()
        });
        for list in [&mut papers, &mut news] {
            list.sort_by(|a, b| b.details.date.cmp(&a.details.date));
        }
        let feed = json!({"topic": ask.topic, "loaded": ask.today, "news": news, "papers": papers});
        if !(news.is_empty() && papers.is_empty()) {
            papers::write(&app.papers.dir(&name)?.join("feed.json"), &feed.to_string())?;
        }
        Ok::<_, String>(json!({"feed": feed, "spend": app.openrouter.spend(&name)?, "error": problems.join(" ")}))
    });
    Ok(Json(task.await.map_err(|e| e.to_string())??))
}

/// One paid web search.
async fn web(app: &App, name: &str, messages: Vec<Value>) -> Result<Vec<Found>, String> {
    let job = settings::load("models.json".as_ref())?.search;
    let replies = app.papers.dir(name)?.join("replies");
    let reply = app.openrouter.call(name, &job, messages, &replies, true).await?;
    if reply.pages.is_empty() {
        return Err("The web search came back with nothing. Try different words.".into());
    }
    Ok(search::web_results(reply.pages, &reply.text))
}

#[derive(Deserialize)]
struct Find {
    query: String,
    /// papers, web or mine
    place: String,
}

async fn find(State(app): Shared, Path(name): Path<String>, Json(ask): Json<Find>) -> Answer {
    let task = tokio::spawn(async move {
        app.papers.load(&name)?;
        if ask.place == "mine" {
            return Ok(json!({"passages": app.sources(&name)?.search(&ask.query)?}));
        }
        let result = match ask.place.as_str() {
            "papers" => app.openalex.search(&ask.query, None).await,
            "web" => web(&app, &name, prompts::web(&ask.query, None)).await,
            _ => return Err("Unknown place to search.".to_string()),
        };
        let spend = app.openrouter.spend(&name)?;
        let items = match result {
            Ok(items) => items,
            Err(error) => return Ok(json!({"error": error, "spend": spend})),
        };
        let found = json!({"query": ask.query, "place": ask.place, "items": items});
        papers::write(&app.papers.dir(&name)?.join("found.json"), &found.to_string())?;
        Ok(json!({"found": found, "spend": spend}))
    });
    Ok(Json(task.await.map_err(|e| e.to_string())??))
}

#[derive(Deserialize)]
struct SaveSource {
    found: Found,
    today: String,
}

async fn save_source(State(app): Shared, Path(name): Path<String>, Json(mut new): Json<SaveSource>) -> Answer {
    app.papers.load(&name)?;
    new.found.details.accessed = new.today;
    let sources = app.sources(&name)?;
    sources.save_found(new.found)?;
    Ok(Json(json!({"sources": sources.list()?})))
}

async fn edit_source(
    State(app): Shared,
    Path((name, key)): Path<(String, String)>,
    Json(details): Json<Details>,
) -> Answer {
    let sources = app.sources(&name)?;
    sources.edit(&key, details)?;
    Ok(Json(json!({"sources": sources.list()?})))
}

async fn remove_source(State(app): Shared, Path((name, key)): Path<(String, String)>) -> Answer {
    let sources = app.sources(&name)?;
    sources.remove(&key)?;
    Ok(Json(json!({"sources": sources.list()?})))
}

#[derive(Deserialize)]
struct Upload {
    file: String,
    /// A source this is the full text of.
    to: Option<String>,
    today: String,
}

async fn upload(State(app): Shared, Path(name): Path<String>, Query(about): Query<Upload>, bytes: Bytes) -> Answer {
    app.papers.load(&name)?;
    // Reading a long PDF takes a while, so it gets its own thread.
    let task = tokio::task::spawn_blocking(move || {
        let sources = app.sources(&name)?;
        sources.save_file(about.to.as_deref(), &about.file, &bytes, &about.today)?;
        sources.list()
    });
    let list = task.await.map_err(|e| e.to_string())??;
    Ok(Json(json!({"sources": list})))
}

#[derive(Deserialize)]
struct Save {
    was: String,
    text: String,
}

async fn save(State(app): Shared, Path((name, file)): Path<(String, String)>, Json(new): Json<Save>) -> Answer {
    app.papers.save(&name, &file, &new.was, &new.text)?;
    Ok(Json(json!({})))
}

#[derive(Deserialize)]
struct Ask {
    kind: String,
    text: String,
}

async fn ask(State(app): Shared, Path(name): Path<String>, Json(ask): Json<Ask>) -> Answer {
    // Runs on its own, so closing the page doesn't throw away a paid reply.
    let task = tokio::spawn(async move {
        let paper = app.papers.load(&name)?;
        let sources = app.sources(&name)?;
        let texts: Result<Vec<_>, String> =
            sources.list()?.into_iter().map(|s| sources.text(&s.key).map(|text| (s, text))).collect();
        let texts = texts?;
        let settings = settings::load("models.json".as_ref())?;
        let (job, messages) = match ask.kind.as_str() {
            "chat" => (settings.brainstorm, prompts::brainstorm(&paper, &texts, &ask.text)),
            "section" => (settings.draft, prompts::section(&paper, &texts, &ask.text)),
            _ => return Err("Unknown request.".to_string()),
        };
        let replies = app.papers.dir(&name)?.join("replies");
        let result = app.openrouter.call(&name, &job, messages, &replies, false).await;
        let spend = app.openrouter.spend(&name)?;
        // A failed call can still have cost something, so the cost goes back too.
        let reply = match result {
            Ok(reply) => reply,
            Err(error) => return Ok(json!({"error": error, "spend": spend})),
        };
        let message = |role: &str, text, problem| Message { role: role.into(), kind: ask.kind.clone(), text, problem };
        let chat = app.papers.add_chat(
            &name,
            vec![message("user", ask.text.clone(), None), message("assistant", reply.text, reply.problem)],
        )?;
        Ok(json!({"chat": chat, "spend": spend}))
    });
    Ok(Json(task.await.map_err(|e| e.to_string())??))
}
