# Learning log

A personal log of Rust concepts met while building this project. `/teach-me` can
append entries here when asked.

## Suggested path through the code

Each module is a stub with ignored tests. Work in this order; each step uses
the previous one.

| Step | Module | Rust concepts you will meet | Reading |
|---|---|---|---|
| 1 | `key.rs` | `String` vs `&str`, `Vec`, `Result`, enums, `split`, `char` methods, iterators, `?` | Rust Book ch. 4, 6, 8, 9 |
| 2 | `parse.rs` | `strip_prefix` / `strip_suffix`, `split_once`, enums with data (`Expiry`), `#[from]` error conversion, `Duration` | ch. 6, 9, 13 |
| 3 | `detect.rs` | `IpAddr` / `SocketAddr` + `FromStr`, early returns, ordering detectors by priority | ch. 18, std docs for `str`, `char`, `std::net` |
| 4 | `search.rs` | iterator adapters (`all`, `any`, `position`), borrowing in closures, then a lookup table (`HashMap`) for abbreviations | ch. 8, 13 |
| 5 | `store.rs` | external crates, traits, file I/O, atomic writes, error mapping, temp-file tests | ch. 10, 11, 12 |

Each step's rules are in the matching section of [SPEC.md](SPEC.md): "Naming keys",
"Inline modifiers", "Type detection", "Searching", "Security model".

To start an exercise: delete its `#[ignore = ...]` line, run
`cargo test -p tuck-core <module>::`, and make it pass.

Useful references: [The Rust Book](https://doc.rust-lang.org/book/),
[Rust by Example](https://doc.rust-lang.org/rust-by-example/),
[std docs](https://doc.rust-lang.org/std/),
[Clippy lint list](https://rust-lang.github.io/rust-clippy/master/).

## Entries

<!-- Template:
### YYYY-MM-DD: Concept
- **Java/C# equivalent:**
- **Where the analogy breaks:**
- **Where it appears in this repo:**
- **Exercise / what I did:**
-->

### 2026-12-04: Function pointers and a priority table
- **Java/C# equivalent:** strategy pattern; `List<Map.Entry<Kind, Predicate<String>>>` / `Func<string, bool>`.
- **Where the analogy breaks:** a `fn(&str) -> bool` pointer cannot capture variables (that needs a closure, `Box<dyn Fn>`). A `const` array is built at compile time, no allocation.
- **Where it appears in this repo:** `DETECTORS` in `crates/tuck-core/src/detect.rs`; `detect` walks it with `.iter().find(...)`.
- **Exercise / what I did:** started `detect` (IP via `IpAddr` / `SocketAddr`); exercise: add `ValueKind::from_filter_name` reusing `filter_name()`.

### 2026-12-04: `let ... else` and slice patterns
- **Java/C# equivalent:** a guard clause (`if (parts.Length != 3) return false;`) followed by indexing.
- **Where the analogy breaks:** the length check and the naming are one step (`let [a, b, c] = parts.as_slice() else { return false; };`), so an index can't go out of range. The `else` block must leave the function.
- **Where it appears in this repo:** `is_jwt`, `is_email`, `is_env_line` in `detect.rs`.
- **Exercise / what I did:**

### 2026-12-04: `Option` helpers instead of null checks
- **Java/C# equivalent:** `a ?? b` → `or_else`; `x != null && test(x)` → `is_some_and`; `Optional.map(f).orElse(d)` → `map_or`.
- **Where the analogy breaks:** there is no null; the compiler forces handling `None` before using the value. `?` on an `Option` returns `None` early.
- **Where it appears in this repo:** `detect` (`map_or`), `is_url` / `is_flag` (`or_else`, `is_some_and`), `parse_duration` in `parse.rs` (`?` on `Option`).
- **Exercise / what I did:**

### 2026-12-04: Bytes vs characters in strings
- **Java/C# equivalent:** `String.length()` counts UTF-16 units; it rarely surprises anyone.
- **Where the analogy breaks:** Rust strings are UTF-8 bytes. `s.len()` counts bytes (`"é".len() == 2`), `s.chars().count()` counts characters, and slicing `&s[..n]` panics if `n` falls inside a character.
- **Where it appears in this repo:** `parse_duration` (`len_utf8`), the secret length rule (`chars().count()`), `is_uuid` (ASCII, so bytes == chars).
- **Exercise / what I did:**

**Tips from detect.rs:** order is behaviour, so write the near-miss test first; heuristics misfire by design (`!` overrides; a git hash shown masked is the safe failure); prefer `try_from`/`from` over `as` for number conversions, since `as` silently truncates.
