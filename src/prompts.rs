//! What the model is told. Nothing here may come from a test brief (hard rule 1).

use crate::papers::{Message, Paper};
use serde_json::{Value, json};

const BRAINSTORM: &str = "\
You are sitting beside a writer, helping them think. The piece and its ideas are theirs.

- Respond to what they just said. If they are stuck, give them something concrete to react to.
- Ask at most two questions at a time, and only ones that fit this particular piece.
- Offer angles, objections and examples as options. Make clear they are suggestions. Never \
state an opinion as if the writer already holds it.
- Push back when an idea is vague or weak, and say why.
- Never make up facts, figures, quotes or sources. You cannot look anything up, so say when \
something needs checking.
- Do not write passages of the piece here. They have a separate button for that.
- Keep it short and plain, the way a sharp friend would talk.";

const SECTION: &str = "\
You are drafting one section of a writer's piece. They will edit it.

- Write only the section they ask for, then stop. Do not summarise or continue the piece.
- Follow the brief for type, reader and tone. Continue naturally from the draft so far, \
match its voice, and do not repeat it.
- The ideas come from the brief and the notes. Use the notes that belong in this section.
- Never make up facts, figures, quotes, sources, personal experiences or opinions for the \
writer. Where one is needed, leave a short marker such as [NEEDED: what is missing]. \
Invention is fine only in a creative piece, and only for its fictional content.
- Make each sentence say something specific. No warm-up, no restating, no closing moral.
- Reply with the section only, in Markdown, with no comment before or after.";

/// How much of the conversation goes along with each request.
const HISTORY: usize = 20;

pub fn brainstorm(paper: &Paper, text: &str) -> Vec<Value> {
    build(BRAINSTORM, paper, &paper.chat, text)
}

/// Drafting sees the brief, saved notes and draft, but not the chat: an idea
/// counts once the writer has chosen to keep it.
pub fn section(paper: &Paper, text: &str) -> Vec<Value> {
    build(SECTION, paper, &[], text)
}

fn build(rules: &str, paper: &Paper, chat: &[Message], text: &str) -> Vec<Value> {
    let part = |name: &str, body: &str| {
        let body = if body.trim().is_empty() { "(empty)" } else { body };
        format!("<{name}>\n{body}\n</{name}>\n")
    };
    let context = part("brief", &paper.brief) + &part("notes", &paper.notes) + &part("draft", &paper.draft);
    let mut messages = vec![json!({"role": "system", "content": format!("{rules}\n\n{context}")})];
    for m in &chat[chat.len().saturating_sub(HISTORY)..] {
        messages.push(json!({"role": m.role, "content": m.text}));
    }
    messages.push(json!({"role": "user", "content": text}));
    messages
}
