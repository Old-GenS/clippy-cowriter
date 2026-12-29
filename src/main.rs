mod openrouter;
mod papers;
mod prompts;
mod settings;

use axum::{
    Json, Router,
    extract::{Path, Request, State},
    http::{StatusCode, header},
    middleware::{self, Next},
    response::{Html, IntoResponse, Response},
    routing::{get, post, put},
};
use openrouter::OpenRouter;
use papers::{Message, Papers};
use serde::Deserialize;
use serde_json::{Value, json};
use std::{env, sync::Arc};

const ADDRESS: &str = "127.0.0.1:4747";

struct App {
    papers: Papers,
    openrouter: OpenRouter,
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
    let key = env::var("OPENROUTER_API_KEY").unwrap_or_default();
    // Only for trying the page against a stand-in server.
    let base = env::var("OPENROUTER_BASE_URL").unwrap_or("https://openrouter.ai/api/v1".into());
    let app = Arc::new(App {
        papers: Papers { root: "papers".into() },
        openrouter: OpenRouter::new(&base, key.trim(), ".spend/log.jsonl".into()),
    });
    let router = Router::new()
        .route("/", get(|| async { Html(include_str!("page.html")) }))
        .route("/api/papers", get(list).post(create))
        .route("/api/papers/{name}", get(open))
        .route("/api/papers/{name}/ask", post(ask))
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
    if host == Some(ADDRESS) || host == Some("localhost:4747") {
        next.run(request).await
    } else {
        StatusCode::FORBIDDEN.into_response()
    }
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
    Ok(Json(json!({"paper": paper, "spend": app.openrouter.spend(&name)?})))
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
        let settings = settings::load("models.json".as_ref())?;
        let (job, messages) = match ask.kind.as_str() {
            "chat" => (settings.brainstorm, prompts::brainstorm(&paper, &ask.text)),
            "section" => (settings.draft, prompts::section(&paper, &ask.text)),
            _ => return Err("Unknown request.".to_string()),
        };
        let replies = app.papers.dir(&name)?.join("replies");
        let result = app.openrouter.call(&name, &job, messages, &replies).await;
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
