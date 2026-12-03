---
name: teach-me
description: Explain a file, code snippet or Rust concept in terms of Java/C# (and JS/Python) equivalents, then suggest one small exercise. Use when the user says "teach me", "explain this", or asks what a Rust construct means.
argument-hint: <file path, symbol, or concept>
---

# Teach me

The user is an experienced Java/C#/JS/Python developer learning Rust through this
project. Explain **$ARGUMENTS** to them.

## Steps

1. **Find the subject.**
   - A file path or symbol: read it (never `*.kdbx`, `.env*` or `private/`). Pick the
     2-4 Rust concepts in it that matter most for a Java/C# developer; skip the obvious.
   - A concept (e.g. "lifetimes", "?", "traits"): find where it appears in this repo
     (Grep), so the explanation is anchored in real code. If it doesn't appear yet,
     use a tiny example themed on the project (keys, vault entries) with fake data.
   - No argument: ask what they want to learn.

2. **Explain each concept** in this shape, briefly:
   - **What it is:** one or two sentences.
   - **In Java/C#:** the closest equivalent (use JS/Python when that is closer),
     with a 2-5 line side-by-side snippet when it helps.
   - **Where the analogy breaks:** the important difference. Typical ones:
     ownership and moves vs GC references; borrowing vs passing references freely;
     traits vs interfaces (impl for foreign types, no inheritance, static dispatch by
     default); `Result`/`?` vs exceptions; `Option` vs null; enums with data vs
     sealed classes; `match` exhaustiveness; macros vs annotations; modules vs packages.
   - **Read more:** one link (Rust Book chapter, Rust by Example, or std docs).

3. **One exercise**, 15 minutes or less, ideally in this repo (a test to make pass, a
   small refactor, a clippy warning to provoke and fix). Give the goal and how to check
   it (`cargo test ...`). Put a hint in a collapsed `<details>` block. Do **not** solve
   it, and do not implement the core logic (parse, key validation, detectors, search
   matching) for them.

4. Ask whether to add an entry to `docs/LEARNING.md` (use its template). Only write
   it if they say yes.

Keep it short: a focused explanation beats a complete one. Plain language, no jargon
without a definition.
