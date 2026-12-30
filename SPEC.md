# Clippy Cowriter: product spec

This is the reference for what we are building. If it isn't in here, we don't
build it. Only the user changes this file's meaning; see "Changing this spec".

## Goal

Someone beside you for the whole of writing a piece, who takes on the tedious
parts: getting unstuck, finding and tracking sources, citations, checking and
editing. The user keeps the creative work. It covers five types: argument
essays, research papers, reports/explainers, blog/opinion and creative pieces.

**The user is in the loop the whole way.** The user owns the ideas and the final
wording. The app can write some of the text when asked, and the user edits from
there. The user accepts, rejects or changes what it offers.

The product is the app, never any particular piece. A good essay produced by
hand-tuning the app to that essay is a failure.

**It has to beat a one-shot.** If the user would rather have what the same model
writes from a single prompt, the app has no reason to exist.

## Not building

- An autonomous paper generator that runs unattended.
- A tool for getting past AI detectors. Checks exist to make writing better.
- A command-line tool.
- A hosted service, accounts, plugins or a multi-agent framework.
- Themes, dashboards, settings screens or a fancy editor before the Gate. The one
  exception is the Keys box (S7).

## Shape

- A Rust program on the user's own computer that serves one writing page, plain
  HTML/CSS/JS with no build step.
- It opens in the browser until the Gate is passed. After that the same page and
  Rust code can go in a desktop window.
- **One workspace, no separate modes.** The draft is in the middle. One side panel
  holds brainstorming, research and notes, and later suggestions and checks. The
  user can go back to brainstorming at any point without leaving the draft.
- **Search sources:** OpenAlex for academic papers, OpenRouter's web search for
  everything else, and the user's own files. Search sits behind one small
  interface so a service can be swapped later. Build only these for now.
- **Paid things happen on a click.** Free code checks can run as the user writes.
- One folder per paper, in plain files that are readable without the app:

      papers/<name>/
        brief.md      what it is, who it's for, length
        notes.md      brainstorming and saved ideas
        sources/      the user's files and saved finds, with citation details
        outline.md    optional
        draft.md      the paper
        chat.json     the conversation
        style.txt     citation style
        feed.json     the last feed loaded, and found.json the last search
        replies/      every reply as it arrived, so nothing paid for is lost

## Requirements

Each has an ID, and a "done when" that someone can try. M1 to M4 are the
milestones below.

### Brainstorming

| ID | The app must | Done when | In |
|---|---|---|---|
| B1 | Give the user a place to brainstorm with it, at the start or when stuck | It asks about their ideas and offers angles. Two unrelated topics get different questions, and no opinion is put in the user's mouth | M1 |
| B2 | Keep the ideas the user wants | A saved idea is in `notes.md`, and is used when drafting | M1 |
| B3 | Show a feed of recent news, articles and papers on the topic | Each item has a title, where it's from, its date, a one-line summary and a working link. It loads or refreshes only on a click | M2 |
| B4 | Turn a feed item into something useful | One click saves it as a source or starts brainstorming from it | M2 |

### Research and citations

| ID | The app must | Done when | In |
|---|---|---|---|
| R1 | Search academic papers through OpenAlex | Real results with authors, year and link | M2 |
| R2 | Search the web through OpenRouter | Real results with links that open | M2 |
| R3 | Use the user's own files | A text, Markdown or PDF file can be added and searched | M2 |
| R4 | Save sources only when the user picks them | A saved source keeps its text or summary, link and citation details | M2 |
| R5 | Say how much of a source it has | Each is marked full text, summary only or details only | M2 |
| R6 | Cite in the style picked for that paper | APA, MLA and Chicago come out right for a book, an article and a web page, formatted by code from saved details, never by the model | M2 |

### Writing

| ID | The app must | Done when | In |
|---|---|---|---|
| W1 | Draft a section when asked | A brief and notes give a real section on the page and in `draft.md` | M1 |
| W2 | Let the user type in the draft at any time | Typed changes are still there after closing and reopening | M1 |
| W3 | Offer an outline, without requiring one | The user can ask for one, edit it or skip it, and drafting works either way | M3 |
| W4 | Draft one section at a time | It stops after each section, and the user's steering shows in the next one | M3 |
| W5 | Let the user select a passage and ask about it | The answer is about that passage | M3 |
| W6 | Show edits in the draft with original, replacement and reason | Accept, reject and own wording all work, one edit at a time | M3 |
| W7 | Start from an existing draft | A pasted draft can be reviewed and edited | M3 |
| W8 | Never change the draft without the user | Only typing and accepted edits or sections change `draft.md` | M1 on |

### Checking

Code checks are free, use no model, and can run as the user writes. Model review
covers what code can't judge, uses a different model from the drafter, and runs
only on a click.

| ID | The app must | Done when | In |
|---|---|---|---|
| C1 | Check that quotes appear word for word in the named source | A quote with one changed word is flagged; an exact one is not. With no full text, it says it can't check | M4 |
| C2 | Check that citations point to a saved source | A made-up citation is flagged | M4 |
| C3 | Check whether each source supports the claim citing it | It shows the source passage it relied on. With only a summary, it says "only checked against the summary", never "verified" | M4 |
| C4 | Point out factual claims with no source | It finds them in a sample and leaves the user's opinions alone | M4 |
| C5 | Check length against the brief | Over and under are both reported | M4 |
| C6 | Flag repeated phrases, monotonous sentences and stock AI phrasing | Catches sloppy samples and leaves good human samples alone | M4 |
| C7 | Review the piece: does the argument or story hold, what's missing, what to cut | Every finding names a passage and a reason | M4 |
| C8 | Suggest grammar and flow fixes, kept apart from fact checks | They can be ignored as a group | M4 |
| C9 | Show every finding as a suggestion in the draft | No overall quality score, and no rewriting until a number goes up | M4 |

Style findings are only suggestions: "leverage" is slop in one essay and the
right word in a finance report. A broken quote or citation is an error, and
stays flagged until it is fixed or the user dismisses it.

### Money and safety

| ID | The app must | Done when | In |
|---|---|---|---|
| S1 | Refuse a call that could pass the spending limits in AGENTS.md, search fees included | A test shows the refusal happens before anything is sent | M1 |
| S2 | Record the real cost of every call and show it | The page's total matches the costs OpenRouter returned | M1 |
| S3 | Never lose paid-for text | A response cut off midway leaves what arrived on disk, with a clear error and no automatic paid retry | M1 |
| S4 | Keep API keys private | They are never in the repo, logs or page | M1 |
| S5 | Treat web pages and sources as material, not instructions | A source containing "ignore your instructions" changes nothing | M2 |
| S6 | Let the model and thinking level be changed without touching code, separately for each job | Editing `models.json` changes the next call with no restart, and a mistake in it is explained before anything is sent | M1 |
| S7 | Let the user add, replace or remove keys in the app | A pasted key works on the next request with no restart, is kept outside the project, and is never shown again | M2 |

## Milestones

In order. Each ends with a page the user can open and use, and only the user
marks one done.

- **M1. The workspace.** Draft in the middle, a brainstorm chat in the panel, and
  one real drafted section the user can edit and save.
- **M2. Research.** The feed, search, saved sources and citations.
- **M3. The co-writing loop.** Section by section, ask about a passage, edits in
  the draft, optional outline. The user tries it on something they want to write.
- **M4. The checks.** Code checks, then model review.
- **M5. The Gate.**
- **After the Gate, only if it passes:** the user decides. Desktop window first.

### The Gate

The user supplies 5 new briefs, one per writing type, and makes one paper from
each with the app. A one-shot by the same drafting model gets the brief, the
sources and every note the user gave the app. The user reads both with the
labels hidden and picks one. They may recognise their own paper, so they also
say whether the difference was worth the extra effort.

**Pass: the user prefers the app's version on at least 4 of 5, and says it was
worth it.** Five papers is a small test, so report it as that. An AI judge can't
pass the Gate. On a fail, stop building and bring the user the reasons, not a
list of fixes.

## Changing this spec

The spec can change, but never by drifting. Propose the change in one or two
sentences, say which IDs it affects, and get the user's yes. Then edit this file
before writing any code, and add a line here.

| Date | Change |
|---|---|
| 2026-12-29 | First version. Browser page instead of command line. Rust instead of Python. |
| 2026-12-30 | Added S7: a Keys box in the app, the one exception to "no settings screens". |
| 2026-12-29 | Added S6: model and thinking level are easy to change. |
| 2026-12-29 | Goal widened to help through the whole process. One workspace with a side panel. Added brainstorming, news feed, research, citations, source checks and creative pieces. Outline now optional. Requirements and milestones renumbered (no code existed). Gate is 5 briefs, pass at 4. |

**Parked ideas** (not approved, don't build):

- Fetch a web page's or open-access paper's full text with one click. For now the
  user adds the file.
