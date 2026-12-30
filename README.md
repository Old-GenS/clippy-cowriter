# Clippy Cowriter

Someone beside you while you write. Your draft is in the middle, and the
co-writer in the side panel helps you brainstorm, find sources, cite, check and
edit. You keep the creative work and decide what goes in.

**Status:** second milestone. You can brainstorm, load a feed of news and papers,
search papers and the web, add your own files, save sources, draft a section with
citations, and copy a finished version in APA, MLA or Chicago. No checks yet.

## Run it

You need [Rust](https://rustup.rs) and an [OpenRouter key](https://openrouter.ai/keys).
From this folder:

    cargo run --release

Then open http://127.0.0.1:4747. It asks for your key the first time. A free
[OpenAlex key](https://openalex.org/settings/api) is worth adding for paper search.
The **Keys** button changes either one. `OPENROUTER_API_KEY` and `OPENALEX_API_KEY`
work too, but a key saved in the app wins. Papers are saved as plain files in `papers/`.

## Citations

`[@king-2026]` in the draft is a citation of that saved source. Add a page with
`[@king-2026, p. 12]`. "Finished copy" turns them into proper citations with a
reference list. Check each source's details first: the reference is only as good
as they are, and web pages often come without an author.

## Change the model or thinking level

Edit `models.json`, which has one entry each for brainstorming, drafting and
reading search results. It applies to the next request, with no restart.

- `model`: any model id from [openrouter.ai/models](https://openrouter.ai/models)
- `thinking`: `none`, `minimal`, `low`, `medium`, `high`, `xhigh` or `max`
- `max_tokens`: the longest reply allowed, thinking included. Raise it if you
  raise thinking.

Dearer choices reach the spending limits sooner: $0.50 a paper, $5.00 in total.

## More

- [SPEC.md](SPEC.md): what we're building and how we know each part is done
- [AGENTS.md](AGENTS.md): how to work on it, for people and coding agents
