# Clippy Cowriter: product spec

This is the reference for what we are building. If it isn't in here, we don't
build it. Only the user changes this file's meaning; see "Changing this spec".

## Goal

A co-writer and editor for essays, research papers, reports and blog/opinion
pieces. The draft is on one side, the co-writer on the other.

**The user is in the loop the whole way.** The user owns the argument and the
final wording. The app asks, proposes, drafts, checks and edits. The user
accepts, rejects or changes what it offers.

The product is the app, never any particular essay. A good essay produced by
hand-tuning the app to that essay is a failure.

**It has to beat a one-shot.** If the user would rather have what the same model
writes from a single prompt, the app has no reason to exist.

## Not building

- An autonomous paper generator that runs unattended.
- A tool for getting past AI detectors. Checks exist to make writing better.
- A command-line tool.
- A hosted service, accounts, plugins or a multi-agent framework.
- Themes, dashboards, settings screens or a fancy editor before the Gate.

## Shape

- A Rust program on the user's own computer that serves one writing page, plain
  HTML/CSS/JS with no build step.
- It opens in the browser until the Gate is passed. After that the same page and
  Rust code can go in a desktop window.
- One folder per paper, plain Markdown, readable without the app:

      papers/<name>/
        brief.md      what it is, who it's for, length, what the user wants to say
        sources/      the user's source texts
        outline.md    thesis and structure, approved by the user
        draft.md      the paper

## Requirements

Each has an ID, and a "done when" that someone can try. M1 to M3 are the
milestones below.

### Writing

| ID | The app must | Done when | In |
|---|---|---|---|
| W1 | Take a brief and draft one section from it | A typed brief gives a real section on the page and in `draft.md` | M1 |
| W2 | Let the user type in the draft at any time | Typed changes are still there after closing and reopening | M1 |
| W3 | Ask questions about this piece before outlining: what the user thinks, why, who disagrees | Questions differ between two unrelated briefs, and no opinion is put in the user's mouth | M2 |
| W4 | Propose a thesis and outline, and challenge weak spots | The user can edit it, and nothing can be drafted until they approve it | M2 |
| W5 | Draft one section at a time | It stops after each section, and the user's steering shows in the next one | M2 |
| W6 | Let the user select a passage and ask about it | The answer is about that passage | M2 |
| W7 | Show edits in the draft with original, replacement and reason | Accept, reject and own wording all work, one edit at a time | M2 |
| W8 | Never change the draft without the user | Only typing and accepted edits or sections change `draft.md` | M1 on |
| W9 | Start from an existing draft | A pasted draft can be reviewed and edited without an outline | M3 |

### Checking

Code checks are free, use no model and give the same result every time. Model
review covers what code can't judge, using a different model from the drafter.

| ID | The app must | Done when | In |
|---|---|---|---|
| C1 | Check that quotes appear word for word in the named source | A quote with one changed word is flagged; an exact one is not | M3 |
| C2 | Check that citations point to a file in `sources/` | A made-up citation is flagged | M3 |
| C3 | Check length against the brief | Over and under are both reported | M3 |
| C4 | Flag repeated phrases, monotonous sentences and stock AI phrasing | Catches sloppy samples and leaves good human samples alone | M3 |
| C5 | Review the argument: does it hold, do sources support claims, what's missing, what to cut | Every finding names a passage and a reason | M3 |
| C6 | Show every finding as a suggestion in the draft | No overall quality score, and no rewriting until a number goes up | M3 |

Style findings are only suggestions: "leverage" is slop in one essay and the
right word in a finance report. A broken quote or citation is an error, and
stays flagged until it is fixed or the user dismisses it.

### Money and safety

| ID | The app must | Done when | In |
|---|---|---|---|
| S1 | Refuse a call that could pass the spending limits in AGENTS.md | A test shows the refusal happens before anything is sent | M1 |
| S2 | Record the real cost of every call and show it | The page's total matches the costs OpenRouter returned | M1 |
| S3 | Never lose paid-for text | A response cut off midway leaves what arrived on disk, with a clear error and no automatic paid retry | M1 |
| S4 | Keep the API key private | It is never in the repo, logs or page | M1 |

## Milestones

In order. Each ends with a page the user can open and use, and only the user
marks one done.

- **M1. One real section.** Type a brief, get one real section, edit it, save it.
- **M2. The co-writing loop.** Questions, outline, section by section, edits.
  The user tries it on something they want to write.
- **M3. The checks.** Code checks, then model review.
- **M4. The Gate.**
- **After the Gate, only if it passes:** the user decides. Desktop window first.

### The Gate

The user supplies 4 new briefs, one per writing type, and makes one paper from
each with the app. A one-shot by the same drafting model gets the brief, the
sources and every note the user gave the app. The user reads both with the
labels hidden and picks one. They may recognise their own paper, so they also
say whether the difference was worth the extra effort.

**Pass: the user prefers the app's version on at least 3 of 4, and says it was
worth it.** Four papers is a small test, so report it as that. An AI judge can't
pass the Gate. On a fail, stop building and bring the user the reasons, not a
list of fixes.

## Changing this spec

The spec can change, but never by drifting. Propose the change in one or two
sentences, say which IDs it affects, and get the user's yes. Then edit this file
before writing any code, and add a line here.

| Date | Change |
|---|---|
| 2026-12-29 | First version. Browser page instead of command line. Rust instead of Python. |

**Parked ideas** (not approved, don't build): none.
