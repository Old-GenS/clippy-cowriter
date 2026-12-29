# Clippy Cowriter

Someone beside you while you write. Your draft is in the middle, and the
co-writer in the side panel helps you brainstorm, find sources, cite, check and
edit. You keep the creative work and decide what goes in.

**Status:** first milestone. You can brainstorm, save ideas to notes, get one
section drafted at a time, and edit it. No research, citations or checks yet.

## Run it

You need [Rust](https://rustup.rs) and an [OpenRouter key](https://openrouter.ai/keys)
in the `OPENROUTER_API_KEY` environment variable. From this folder:

    cargo run --release

Then open http://127.0.0.1:4747. Papers are saved as plain files in `papers/`.

## Change the model or thinking level

Edit `models.json`. It applies to the next request, with no restart.

- `model`: any model id from [openrouter.ai/models](https://openrouter.ai/models)
- `thinking`: `none`, `minimal`, `low`, `medium`, `high`, `xhigh` or `max`
- `max_tokens`: the longest reply allowed, thinking included. Raise it if you
  raise thinking.

Dearer choices reach the spending limits sooner: $0.50 a paper, $5.00 in total.

## More

- [SPEC.md](SPEC.md): what we're building and how we know each part is done
- [AGENTS.md](AGENTS.md): how to work on it, for people and coding agents
