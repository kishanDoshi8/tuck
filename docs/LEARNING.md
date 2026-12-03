# Learning log

A personal log of Rust concepts met while building this project. `/teach-me` can
append entries here when asked.

## Suggested path through the code

Each module is a stub with ignored tests. Work in this order; each step uses
the previous one.

| Step | Module | Rust concepts you will meet | Reading |
|---|---|---|---|
| 1 | `key.rs` | `String` vs `&str`, `Vec`, `Result`, enums, `split`, iterators, `?` | Rust Book ch. 4, 6, 8, 9 |
| 2 | `parse.rs` | string slicing, `strip_suffix`, `Option` combinators, `#[from]` error conversion, `Duration` | ch. 6, 9, 13 |
| 3 | `detect.rs` | `std::net::IpAddr` + `FromStr`, `match` guards, `char` methods | ch. 18, std docs for `str` and `char` |
| 4 | `search.rs` | iterator adapters (`zip`, `all`, `any`, `peekable`), borrowing in closures | ch. 13 |
| 5 | `store.rs` | external crates, traits, file I/O, error mapping, temp-file tests | ch. 10, 11, 12 |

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
