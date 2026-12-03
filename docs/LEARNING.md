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
