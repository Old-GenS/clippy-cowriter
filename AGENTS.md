# Working on Clippy Cowriter

`SPEC.md` says what we are building. This file says how to work on it. Read both
in full before doing anything. If a request or your own plan conflicts with
them, stop and say so. Only the user changes the spec, the hard rules or the
budget.

## Staying on the spec

**Before coding**, tell the user in a line or two which requirement IDs you're
working on and what they'll be able to do afterwards. Work with no ID doesn't
start: propose a spec change or add it to Parked ideas.

**While working**, stay in the current milestone. If you're fixing something for
the second time, or building something the "done when" doesn't need, stop and
reread the spec.

**Before saying you're finished:**
1. Reread the IDs in SPEC.md, not your memory of them.
2. Try each "done when" for real and note what happened.
3. Go through the diff. Anything that serves no ID comes out.
4. Search the code and prompts for anything taken from a test brief.
5. Update Status below.

**When reporting**, list each ID as met, not met or not tested, with what you saw.

## Hard rules

Each one is here because its absence helped sink an earlier attempt.

1. **Never fit the app to a test essay.** No topic, name, phrase or fact from a
   test brief in code, prompts, word lists or defaults. Before changing anything
   because of a bad output, state the general problem and show it on at least
   two briefs of different types. If it shows up on only one, write it down and
   leave the code alone.
2. **No patches on patches.** Find the cause before fixing. If the second fix
   for the same problem fails, stop, revert both, and tell the user what is
   wrong with the design. There is no third attempt without their OK.
3. **Real or it doesn't count.** A fake API server can support unit tests, but
   never the words "works" or "fixed". Those need a real OpenRouter run, tried
   in a real browser, and a report of what was run, the output and the cost.
4. **Keep it small.** A new dependency, abstraction, setting or extra model call
   needs a reason that exists today. One Rust crate until that hurts. If
   something doesn't clearly improve the result, delete it.
5. **Test checks both ways.** Every code check has tests for text it must flag
   and good human writing it must leave alone.

## Budget

OpenRouter. **$0.50 per run, $5.00 total for building and testing.** A run is
all the paid calls for one paper, start to finish. A one-shot comparison is its
own run.

- The limit lives in the single function that makes model calls. Before each
  call it works out the worst-case cost (input, maximum output and search
  fees, at current prices) and refuses if that could pass either limit.
- Actual cost comes from the response's `usage.cost`, logged in `.spend/`. If a
  cost is unknown, assume the worst case.
- $2.50 of the $5.00 is reserved for the Gate.
- Web searches need a set maximum number of searches and results per call.
  OpenAlex has its own free daily allowance; stop when it runs out, never pay.
- Before a paid test, say what it will answer and its estimated cost.

## Test briefs

- **Development:** 10 short briefs, 2 per writing type, on unrelated topics, in
  `evals/dev/`. Rotate through them.
- **Gate:** 5 briefs the user supplies at the Gate. Don't ask for them, guess at
  them or see them earlier. A repeat Gate needs 5 new ones.

## Talking to the user

Short and plain. What works now, how to try it, what it cost, what is broken.
Say "not tested" when it isn't.

## Background

- Three earlier attempts failed: fitted to one or two test essays, fixes stacked
  on fixes, results worse than a one-shot. The last was a Rust desktop app whose
  fixes were tested against a fake server. That code is deleted. Don't
  recreate it.
- Loosely inspired by [autonovel](https://github.com/NousResearch/autonovel).
  **Taken:** code checks separate from model review, a different model as
  reviewer, hunting for cuts. **Rejected:** running unattended, looping until a
  score passes, its fantasy-novel rules. We found no license file in that repo, so borrow
  ideas, not code.

## Setup

`cargo test` runs the free tests. `cargo run` starts the app. Setting
`OPENROUTER_BASE_URL` and `OPENALEX_BASE_URL` points it at a stand-in server for free page tests.

Keys come from the app's Keys box, or else from the environment:
`OPENROUTER_API_KEY` and `OPENALEX_API_KEY`.
The cloud environment currently allows only those two services, so opening other
web pages has to be tested on the user's computer.

## Status

**M1:** the user OK'd it on 2026-12-30.

**Current milestone:** M2, built and waiting for the user to try it. Only they
mark it done. Project spend so far: about $0.04 (the log in `.spend/` is per
machine and misses tests made outside the app, so add to this figure by hand).

**Models:** Mistral 5 Flash for every job so far, the user's choice. The reviewing
model (M4) isn't chosen.

**M2 tested for real,** on a research paper and a blog post: B3, B4, R1, R2, R4,
R5, S5 (one injected file, four replies, ignored each time).
**Tested without paid calls:** R3, R6 and S7 (free code; PDF tried with one
simple file; keys on Linux only). **Not tested:** whether result links open, because the cloud blocks them.
**Tested only against a stand-in server:** S1 refusals, S3 cut-off replies.

**Seen on one brief only, so left alone (hard rule 1).** Look for a second case:
- a drafted scene had the lens turning before it was wound (creative-1)
- drafts typed "(Author, 2026)" as well as the [@key] marker (research-1; looked
  for in blog-2 with a style named, not there)

**Known limits:** the draft and finished copy show raw Markdown. A web source
keeps only the extract the search returned (up to 3000 characters). Many web
results show no date or author. Word order in names such as "Garcia Lopez" can't
be guessed from OpenAlex, so check details.
