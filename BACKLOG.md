# Daikon backlog

Bugs, fixes and refactors found so far, grouped by the part of the code they touch so you can finish one area before moving to the next. Each `###` entry is meant to become one GitHub issue.

Locations are given as file plus function or type, never line numbers, so they stay valid while the code changes. Last reviewed on 2026-12-20 against commit `883d588` ("EXISTS command"). Finished items stay in the file, marked `[x]`, with a short **Status** line.

---

## How to read this file

### Issue format

```
### [ ] <ID> <title>
Labels: <comma-separated labels>
<body: context, location, done-when, refs>
```

- Change `[ ]` to `[x]` when you finish an item. Once it's an issue, add the issue number after the ID, e.g. `PROTO-1 (#12)`. `scripts/backlog_issues.py --apply` does this for you.
- IDs are stable. Use them in commit messages (`PROTO-1: cap array length`) so you can find the history later.
- `Depends on:` means do that item first. Usually the other item changes the same code.

### Labels

Every issue gets one label from each of these groups. Labels marked `(optional)` are only added when they apply.

| Group | Labels | Meaning |
|---|---|---|
| Priority | `p0` | The build is broken, or **any client can crash the connection or the server** |
| | `p1` | Implemented commands behave differently from Redis |
| | `p2` | Design or refactor work that gets more expensive the longer you wait |
| | `p3` | Polish, performance, nice-to-have |
| Type | `bug`, `refactor`, `feature`, `test`, `chore`, `docs` | |
| Area | `area:connection` | `src/lib.rs`, `src/main.rs` |
| | `area:protocol` | `src/parser/input.rs`: RESP framing |
| | `area:commands-parser` | `src/parser/commands.rs`, `src/data/commands.rs` |
| | `area:commands` | `src/commands/*.rs` |
| | `area:lists` | `src/data/types.rs` (`List`, `ListPack`), `rpush.rs`, `lrange.rs` |
| | `area:errors` | `src/data/errors.rs` and how errors reach the client |
| | `area:storage` | `src/storage.rs` |
| | `area:tests`, `area:docs`, `area:deps` | |
| Size | `size:S` (< 1h), `size:M` (an evening), `size:L` (several sessions) | Rough effort |
| Extra (optional) | `client-crash` | A client can trigger a panic with one request |
| | `redis-compat` | Reply text or behavior differs from real Redis |

### Suggested order

Done so far: WIP-1, CMDP-2 to CMDP-5, LIST-1 to LIST-4 and LIST-7 (`LRANGE` works), CMDS-1 (`EXISTS`), PROTO-3.

The same order is in the GitHub project (`Phase` field, items sorted manually within each phase). Items that wait on another one are linked as "blocked by" on GitHub, following the `Depends on:` notes below.

1. **Crash fixes:** PROTO-3, PROTO-4, PROTO-2, PROTO-1, CMDP-1, ERR-1, CONN-1. Any client can crash the connection or the server with these. ERR-1 comes right before CONN-1, which needs it, and every new command that can return `Err` (`LRANGE`/`RPUSH` on the wrong type, `ECHO` with non-UTF-8 bytes) is another way to hit CONN-1.
2. **Correct replies:** CMD-1, CMD-2, CMDP-6, CMDP-9, ERR-2, PROTO-5, CONN-2. Replies and framing that differ from Redis. PROTO-5 and CONN-2 come before TEST-1 because it tests bulk strings and pipelining.
3. **Tests:** TEST-1, TEST-3. Locks in phases 1 and 2.
4. **Cleanup:** CMDP-7, CMDP-8, CONN-3, DOCS-1, DEPS-1, ERR-3. ERR-3 comes last because CMDP-7, CMDP-8 and CMD-1 remove the code that uses `BadEncoding`.
5. **New commands:** CMDS-2 to CMDS-8, in the order of section 10. CMDS-2 (`INCR`) needs CMDP-7's integer parser.
6. **Polish:** CONN-4, LIST-5, TEST-2, PROTO-6, STOR-1, LIST-6, CMDS-9.

---

## 0. Work in progress

### [x] WIP-1 (#5) Finish the migration to byte-based keys and values
Labels: `p0`, `refactor`, `area:commands-parser`, `area:storage`, `area:commands`, `size:L`

**Context:** Redis keys and values are binary-safe, so they should be bytes, not `str`/`String`. The migration is half done: `BulkString` holds `Bytes` in the parser, but `RespValue` still has a lifetime parameter, keys are still `Arc<str>`, and `cargo build` currently fails with about 25 errors.

**What's left:**
- **`RespValue`:** remove the `<'a>` lifetime and have `BulkString` own `Bytes`. A borrowed reply can't escape the storage mutex guard, so the lifetime can't work for replies like `LRANGE`.
- **`Command`:** remove the `<'a>` lifetime (`src/data/commands.rs`).
- **Keys:** switch `Arc<str>` to `Bytes` in `Storage` (both maps), in the `Command` variants, in every `invoke` signature, and in the rpush tests. `Bytes` is already reference-counted, so don't wrap it in `Arc`.
- **`Bytes` has no `to_uppercase` or `parse`:**
  - Command names and `EX`/`PX` (`parse_command_array` and `parse_ttl` in `src/parser/commands.rs`): compare as bytes, ASCII case-insensitive.
  - The TTL number (`parse_ttl`): parse via UTF-8, then an integer.
- **Logging:** log keys and values with `{:?}` (prints `b"..."`) instead of `{}`.
- **`RedisData::to_resp_value`** (`src/data/redis_data.rs`): drop the `String::from_utf8(...).unwrap()`.

**Done when:** `cargo build` and `cargo test` pass, and the code no longer contains `Arc<str>` or a lifetime on `RespValue`/`Command`.

**Status:** done in `4209d9b`. Leftovers moved to CMDP-8 (command names still go through UTF-8 + `to_uppercase`) and ERR-3.

**Refs:** REDIS_NOTES.md §3 "String" (binary-safe); RESP bulk strings: https://redis.io/docs/latest/develop/reference/protocol-spec/#bulk-strings

---

## 1. Protocol parser: `src/parser/input.rs`

Any client can trigger every item in this section with a single request, so do these first.

### [ ] PROTO-1 (#6) Cap array and bulk-string lengths before allocating
Labels: `p0`, `bug`, `area:protocol`, `client-crash`, `size:S`

**Context:** In the array branch of `parse_data_bytes`, `VecDeque::with_capacity(length)` uses the array length straight from the client. Sending `*9999999999999\r\n` makes the allocation panic or abort the whole process, which takes down every client, not just the one connection. Bulk lengths have no upper bound either: `$999999999\r\n` makes the server wait and buffer forever.

**Fix:** reject lengths above a limit before allocating anything. Redis allows at most 1024×1024 elements per command and `proto-max-bulk-len` (512 MB by default) per bulk string, and replies `-ERR Protocol error: invalid multibulk length` / `invalid bulk length`.

**Done when:** an oversized `*N` or `$N` gets an error reply, the server stays up, and a test covers each case.

**Refs:** https://redis.io/docs/latest/operate/oss_and_stack/management/config-file/ (`proto-max-bulk-len`)

### [ ] PROTO-2 (#7) `unwrap()` on UTF-8 in length prefixes
Labels: `p0`, `bug`, `area:protocol`, `client-crash`, `size:S`

**Context:** In `parse_data_bytes`, `str::from_utf8(chars.as_slice()).unwrap()` in both the bulk-string and array branches panics if the bytes after `$` or `*` aren't valid UTF-8, e.g. `$\xff\r\n`.

**Fix:** return `MalformedRequest` instead of unwrapping. Lengths are ASCII digits, so parsing them directly as digits is also fine.

**Done when:** the input above produces an error reply, and a test covers it.

### [x] PROTO-3 (#8) Slicing past the end of a partially received bulk string
Labels: `p0`, `bug`, `area:protocol`, `client-crash`, `size:S`

**Context:** the bulk-string branch of `parse_data_bytes` checks `rest.len() < length`, then slices `&rest[(length + 2)..]`. If the body has arrived but the trailing `\r\n` hasn't (a TCP read split at the wrong place), the slice panics. The code also never checks that those 2 bytes really are `\r\n`.

**Fix:** require `length + 2` bytes, return `IncompleteRequest` if fewer have arrived, and return `MalformedRequest` if the 2 bytes aren't `\r\n`.

**Done when:** `$3\r\nfoo` and `$3\r\nfoo\r` return incomplete, `$3\r\nfooXY` returns an error, and each has a test.

**Status:** done in `45058a0`, with the tests `incomplete_bulk_string_throws` and `malformed_bulkstring_throws`. PROTO-5 is unblocked: the `content.contains(&b'\r')` check can go now.

### [ ] PROTO-4 (#9) `assert_ne!` in `next_resp_separator` panics on client input
Labels: `p0`, `bug`, `area:protocol`, `client-crash`, `size:S`

**Context:** `next_resp_separator` ends with an `assert_ne!` that checks the byte after `\r\n` isn't `\r`. Any request containing `\r\n\r` panics the connection task. Assertions are for invariants of your own code, not for checking input.

**Fix:** remove the assertion, or turn it into a `MalformedRequest`.

### [ ] PROTO-5 (#10) Bulk strings containing `\r` are rejected
Labels: `p1`, `bug`, `area:protocol`, `redis-compat`, `size:S`

**Context:** In the bulk-string branch of `parse_data_bytes`, `if content.contains(&b'\r')` rejects valid values. A bulk string is length-prefixed so that it can contain any bytes, including `\r\n`. `SET k "a\r\nb"` must work.

**Fix:** delete the check. The length prefix already gives the boundaries.

**Depends on:** PROTO-3, which validates the trailing CRLF so that framing errors are still caught.

### [ ] PROTO-6 (#11) Inline commands (`PING\r\n` without `*`/`$`)
Labels: `p3`, `feature`, `area:protocol`, `size:M`

**Context:** real Redis accepts space-separated plain-text commands, which is what `nc` and `telnet` send. Right now they fall into `_ => Ok(None)` and get a generic error. This is optional, but it makes manual testing easier.

**Refs:** REDIS_NOTES.md §2 "Inline commands".

---

## 2. Connection handling: `src/lib.rs`, `src/main.rs`

### [ ] CONN-1 (#12) `execute_command(...).unwrap()` kills the connection on any command error
Labels: `p0`, `bug`, `area:connection`, `client-crash`, `size:S`

**Context:** in `handle_connection` (`src/lib.rs`), the result of `execute_command` is unwrapped. Any `Err(StorageError)` panics the task, including normal errors. The client sees the connection drop instead of an error reply. Requests that do this today:
- `RPUSH` or `LRANGE` on a string key (`WrongType`)
- `ECHO` with non-UTF-8 bytes (`BadEncoding` from `String::from_utf8` in `echo.rs`)

**Fix:** turn the error into a RESP error reply and keep the connection open.

**Depends on:** ERR-1, which provides the conversion.

### [ ] CONN-2 (#13) Pipelining: commands after the first in one read are dropped
Labels: `p1`, `bug`, `area:connection`, `area:protocol`, `size:M`

**Context:** `parse_command_array` ignores the `rest` that `parse_data_bytes` returns, and `handle_connection` calls `buf.clear()` after every command and every parse error. Two commands in one TCP write (`PING` + `PING`) get one reply. Clients and benchmarks such as `redis-benchmark -P` pipeline by default.

**Fix:** after parsing a command, drop only the bytes it used (e.g. `BytesMut::advance`) and keep parsing until the buffer is empty or incomplete. On `IncompleteRequest`, keep the buffer and read more, as happens now.

**Done when:** a test that writes `PING` twice in one write receives `+PONG` twice.

**Refs:** https://redis.io/docs/latest/develop/use/pipelining/

### [ ] CONN-3 (#14) `accept().unwrap()` kills the server on transient errors
Labels: `p2`, `bug`, `area:connection`, `size:S`

**Context:** `main` (`src/main.rs`) calls `listener.accept().await.unwrap()`. `accept` fails temporarily under load (e.g. running out of file descriptors). Right now that panics `main` and stops the server.

**Fix:** log the error and keep looping. Optionally sleep briefly first so the loop doesn't spin.

### [ ] CONN-4 (#15) Logging is always on and runs inside the lock
Labels: `p3`, `chore`, `area:connection`, `size:S`

**Context:** `DEBUG` and `TRACE` are hard-coded to `true` in `src/lib.rs`, so every request writes several lines to stderr, including full values. Some logging also bypasses the flags: `handle_connection` and `Storage::remove_if_expired` call `eprintln!` directly. `set.rs`, `del.rs` and `remove_if_expired` log while holding the storage mutex, which slows down every other client.

**Fix:** add a `--log-level` (or `-v`) flag to the existing `clap` args, and log after the lock is released.

---

## 3. Errors: `src/data/errors.rs`

### [ ] ERR-1 (#16) Convert errors to RESP replies with Redis's exact text in one place
Labels: `p1`, `bug`, `area:errors`, `area:connection`, `redis-compat`, `size:M`

**Context:** every parse error currently replies `-Unknown command` (the parse-error branch of `handle_connection`), whether the problem was a wrong argument count, a non-integer, or malformed input. Clients read the first word of an error as its kind, so they all see `Unknown`. Error texts are also inconsistent: `WrongType` displays only `WRONGTYPE`. And `RespValue::Err` always encodes as `-ERR <msg>`, so it can't produce `-WRONGTYPE ...`: the error kind has to be part of the message, or a separate field.

**Fix:** add one conversion from `ParsingError` and `StorageError` to an error `RespValue`, used by `handle_connection` for both parse and execute errors. It must produce the exact texts below.

| Error | Exact reply |
|---|---|
| Unknown command | `-ERR unknown command 'foo', with args beginning with: 'a' 'b'` |
| Wrong argument count (`InvalidCommand` already formats this) | `-ERR wrong number of arguments for 'get' command` |
| Malformed or unknown option | `-ERR syntax error` |
| Bad integer | `-ERR value is not an integer or out of range` |
| Wrong type | `-WRONGTYPE Operation against a key holding the wrong kind of value` |

**Done when:** every error in REDIS_NOTES.md §2 "Common error messages" can be produced, and CONN-1 uses the conversion.

**Refs:** REDIS_NOTES.md §2.

### [ ] ERR-2 (#17) Commands handle errors two different ways
Labels: `p2`, `refactor`, `area:errors`, `area:commands`, `size:S`

**Context:**
- A poisoned lock is reported two ways:
  - `get.rs`, `del.rs`, `exists.rs` and `set.rs` return `Ok(RespValue::Err("Internal error occured"))`.
  - `rpush.rs` and `lrange.rs` return `Err(StorageError::InaccessibleStorage)`.
- `set.rs` and `echo.rs` also return `Ok(Err(...))` for bad input.
- `Data::to_resp_value` returns `RespValue::Err("")` for a list (see CMD-2).

**Fix:** decide that commands return `Err(...)` for every failure and that only ERR-1 produces RESP errors.

**Depends on:** ERR-1.

### [ ] ERR-3 (#18) Reconsider `BadEncoding` after the byte migration
Labels: `p3`, `refactor`, `area:errors`, `size:S`

**Context:** keys and values are bytes now (WIP-1 is done), so UTF-8 matters only for numeric arguments, and Redis replies "value is not an integer or out of range" for those. `BadEncoding` is still produced in:
- `ParsingError::BadEncoding`: the command name in `parse_command_array`, `parse_index`, `parse_ttl`. CMDP-7 and CMDP-8 remove all three.
- `StorageError::BadEncoding`: only `echo.rs`, which goes away with CMD-1.

**Fix:** once those are gone, delete both variants.

---

## 4. Command parsing: `src/parser/commands.rs`, `src/data/commands.rs`

### [ ] CMDP-1 (#19) `SET k v EX <huge>` panics on `Instant` overflow
Labels: `p0`, `bug`, `area:commands-parser`, `area:commands`, `client-crash`, `size:S`

**Context:** two overflows, one after the other:
- `parse_ttl` computes `ttl * multiplier` in `u64`. `SET k v EX 18446744073709551615` overflows there: a panic in debug builds, a silently wrong TTL in release builds (`your_program.sh` builds release).
- `invoke` in `set.rs` computes `Instant::now() + ttl`, which panics on overflow in every build. `SET k v PX 18446744073709551615` reaches it.

**Fix:** use `checked_mul` and a checked add, and reply `-ERR invalid expire time in 'set' command` on overflow. That also covers part of CMDP-6.

### [x] CMDP-2 (#20) `LRANGE` can't be called: missing from `CommandName::from_str`
Labels: `p0`, `bug`, `area:commands-parser`, `size:S`

**Context:** `CommandName::from_str` (`src/data/commands.rs`) has no `"LRANGE"` arm, so `LRANGE` gets `UnknownCommand` and the parser and command code behind it never run.

**Done when:** `LRANGE` reaches `commands::lrange::invoke`.

**Status:** done in `e4d78c2`.

### [x] CMDP-3 (#21) `parse_index` unwraps the integer parse
Labels: `p0`, `bug`, `area:commands-parser`, `client-crash`, `size:S`

**Context:** `parse_index` (`src/parser/commands.rs`) unwraps the result of `parse`, so `LRANGE k abc 1` panics. `ParsingError::NotAnInt` has `#[from] ParseIntError`, so `?` works there. You don't need `unwrap`.

**Status:** done: `parse_index` now uses `?` (landed with `2e7d7e7`). The `-ERR value is not an integer or out of range` reply text is still ERR-1.

### [x] CMDP-4 (#22) The `stop < start` check rejects `LRANGE k 0 -1`
Labels: `p1`, `bug`, `area:commands-parser`, `redis-compat`, `size:S`

**Context:** The `CommandName::Lrange` branch of `parse_command_array` rejects the request when `stop < start`. Negative indexes count from the end, so the most common call, `LRANGE k 0 -1`, is rejected. The order only makes sense after resolving indexes against the list length, and Redis returns an empty array for an inverted range, not an error.

**Fix:** delete the check. The normalization algorithm in LIST-1 handles it.

**Status:** done in `04d898c`.

### [x] CMDP-5 (#23) Use `i64` for list indexes, not `i16`
Labels: `p1`, `bug`, `area:commands-parser`, `area:lists`, `redis-compat`, `size:S`

**Context:** `parse_index` returns `i16` and `Command::Lrange` stores `i16`, so `LRANGE k 0 40000` is rejected even though the list may be much longer. Redis uses signed 64-bit indexes.

**Fix:** use `i64` end to end, and clamp when converting to `usize` (see LIST-1).

**Status:** done in `64da597`.

### [ ] CMDP-6 (#24) Validate `SET` options the way Redis does
Labels: `p1`, `bug`, `area:commands-parser`, `redis-compat`, `size:M`

**Context:** REDIS_NOTES.md §1 marks this done, but these still don't match Redis:

| Input | Current behavior | Redis reply |
|---|---|---|
| `SET k v EX 0` | Accepted; the key expires immediately | `-ERR invalid expire time in 'set' command` |
| `SET k v EX -5` | `parse::<u64>` fails, so `NotAnInt` | `-ERR invalid expire time in 'set' command` |
| `SET k v FOO 10` | `parse_ttl` returns `None`, leftover arguments give "wrong number of arguments" | `-ERR syntax error` |
| `SET k v EX abc` | `NotAnInt`, the right error, but sent as `-Unknown command` until ERR-1 | `-ERR value is not an integer or out of range` |

Also: `parse_ttl` only looks at the last two arguments, so `SET k v EX 10 NX` (or any option Redis adds later) can't be parsed. Scanning the options left to right after `key value` fixes both this and the `FOO` row.

**Refs:** https://redis.io/docs/latest/commands/set/

### [ ] CMDP-7 (#25) Use one strict integer parser for every numeric argument
Labels: `p2`, `refactor`, `area:commands-parser`, `redis-compat`, `size:S`

**Context:** `parse_index` and `parse_ttl` parse integers separately, and later `INCR`, `EXPIRE` and `LPOP count` will need the same thing. Rust's `parse` accepts `"+1"`, which Redis rejects. Redis also rejects `" 1"`, `"01"` and `"1.0"`.

**Fix:** write one helper that parses bytes into an integer with Redis's rules, and use it everywhere.

**Refs:** REDIS_NOTES.md §4.3 "INCR" edge cases.

### [ ] CMDP-8 (#26) Match command names on bytes, case-insensitively
Labels: `p2`, `refactor`, `area:commands-parser`, `size:S`

**Context:** in `parse_command_array`, the command name still goes through `str::from_utf8`, is uppercased into a new `String`, and is matched with `CommandName::from_str`. Comparing bytes ASCII-case-insensitively avoids the allocation and the UTF-8 step. `ttl_units` already does this for `EX`/`PX` with `eq_ignore_ascii_case`; the command name is what's left.

### [ ] CMDP-9 (#49) Argument-count checks are missing or wrong for several commands
Labels: `p1`, `bug`, `area:commands-parser`, `redis-compat`, `size:S`

**Context:** `parse_command_array` checks arity per command, and a few branches get it wrong:

| Input | Current behavior | Redis reply |
|---|---|---|
| `LRANGE k 0 1 extra` | Accepted; extra arguments ignored (no `require_empty`) | `-ERR wrong number of arguments for 'lrange' command` |
| `DEL` / `EXISTS` with no keys | `:0` | `-ERR wrong number of arguments for 'del' command` |
| `RPUSH k` with no values | `MalformedRequest` | `-ERR wrong number of arguments for 'rpush' command` |
| `GET`, `LRANGE k 0`, `SET k` (too few) | `MalformedRequest` from `parse_key`/`parse_index`/`parse_value` | `-ERR wrong number of arguments for '<cmd>' command` |

**Fix:** check the argument count once per command before parsing any arguments: a fixed count, or a minimum for variadic commands. Then the per-argument helpers only need to check types.

**Depends on:** ERR-1, so the reply text actually reaches the client.

---

## 5. Commands: `src/commands/`

### [ ] CMD-1 (#27) `ECHO` replies with a simple string instead of a bulk string
Labels: `p1`, `bug`, `area:commands`, `redis-compat`, `size:S`

**Context:** `invoke` in `src/commands/echo.rs` turns the bulk string into `RespValue::SimpleString`. REDIS_NOTES.md §1 marks this done, but it's still there. A simple string can't hold `\r` or `\n`, and `ECHO ""` must reply `$0\r\n\r\n`.

It also converts the bytes to a `String`, so `ECHO` with non-UTF-8 bytes returns `BadEncoding`, which currently crashes the connection (CONN-1). Returning the `Bytes` as-is fixes both.

**Done when:** `ECHO hi` replies `$2\r\nhi\r\n`.

### [ ] CMD-2 (#28) `GET` on a list replies with an empty error instead of `WRONGTYPE`
Labels: `p1`, `bug`, `area:commands`, `redis-compat`, `size:S`

**Context:** `Data::to_resp_value` (`src/data/types.rs`) returns `RespValue::Err("")` for anything that isn't a string, so the client receives `-ERR \r\n`.

**Fix:** `GET` should check the type and return `StorageError::WrongType`, like `lrange.rs` and `rpush.rs` already do with `let Data::List(list) = ... else`. Then delete `Data::to_resp_value`: `GET` is its only caller, and "how to reply" depends on the command, not just the type.

---

## 6. Lists: `src/data/types.rs`, `src/commands/lrange.rs`, `src/commands/rpush.rs`

### [x] LIST-1 (#29) Finish `LRANGE` with Redis's index normalization
Labels: `p1`, `feature`, `area:lists`, `area:commands`, `size:M`

**Context:** `lrange.rs` is unfinished and doesn't compile. Bugs already in it:
- **Wrong condition for `to`:** it checks `start < 0` instead of `stop < 0` when computing `to`.
- **Underflow panic:** `*length - start.unsigned_abs()` (and the same for `stop`) panics in debug builds, or wraps around in release builds, when a negative index reaches past the head (`LRANGE k -100 -1` on a 5-element list). Redis clamps to 0.
- **No missing-key reply:** a missing key must reply `*0\r\n`. The function currently ends with `NullBulkString`.

**Fix:** follow the normalization algorithm in REDIS_NOTES.md §4.8 step by step, then take `skip`/`take` from the list iterator (LIST-3).

**Depends on:** CMDP-2, CMDP-4, CMDP-5, LIST-3.

**Done when:** every example in REDIS_NOTES.md §4.8 gives the documented reply.

**Status:** done in `2e7d7e7`. Unit tests in `lrange.rs` cover the examples, a missing key and a wrong type. One gap is split out as LIST-7. `LRANGE k 5 5` on a 5-element list correctly returns `*0`: indexes are 0-based, so the last element is index 4 (or -1).

**Refs:** https://redis.io/docs/latest/commands/lrange/

### [x] LIST-2 (#30) `list_index_to_list_pack_index` divides by the number of packs
Labels: `p1`, `bug`, `area:lists`, `size:S`

**Context:** `list_index_to_list_pack_index` (`src/data/redis_data.rs`) computes `i / list.len()`, where `list.len()` is the number of packs, not the entries per pack. Even with `LP_MAX_SIZE`, the math assumes every pack except the last is full. That's true with only `RPUSH`, but stops being true once `LPUSH`, pops or `LREM` exist.

**Fix:** to find index `i`, skip whole packs by subtracting each pack's stored `size` until `i` falls inside one. That's O(number of packs) and works whatever the pack sizes are. Or delete the function if `LRANGE` only uses the iterator.

**Status:** obsolete: the function was deleted in `2e7d7e7` and `LRANGE` uses the iterator. If `LINDEX` (CMDS-7) needs random access, use the skip-whole-packs approach above.

### [x] LIST-3 (#31) Iterator over list entries
Labels: `p1`, `feature`, `area:lists`, `size:M`

**Context:** `ListPack::iter` returns `self.data.iter()`, which yields individual raw bytes, length prefixes included, not entries. `RedisListIter` mixes two designs: it has offset fields as if it implemented `next()` itself, plus an `iter()` method using `flat_map`.

**Fix:**
- **Pack iterator:** borrows the pack's bytes. Each `next()` reads the 4-byte LE length (`split_first_chunk`), slices out the entry, skips the trailing length, and yields `&[u8]`.
- **List iterator:** `flat_map` over the packs, in an `iter()` method on the list type (LIST-4). Delete `RedisListIter` and its offsets.
- **Reverse iteration (optional):** implement `DoubleEndedIterator` by reading the trailing length (`split_last_chunk`), so that `.rev()` works. That makes negative indexes and `RPOP` cheap.
- **Errors:** read with checked slicing, so a corrupted length returns `None` or an error instead of panicking.

**Done when:** iterating over a list built with `RPUSH` gives back exactly the pushed values, in order, across several packs, and a test covers it.

**Status:** done in `2e7d7e7`: `PackIter` with checked slicing, `List::iter` with `flat_map`, `RedisListIter` deleted. The `lrange.rs` tests cover several packs. Reverse iteration wasn't done; it's now part of CMDS-7, where `RPOP` and negative `LINDEX` need it.

### [x] LIST-4 (#32) Move list logic into its own struct inside `RedisData`
Labels: `p2`, `refactor`, `area:lists`, `size:M`

**Context:** `RedisData::List { packs, length }` exposes its fields. `rpush.rs` updates `packs` and `length` separately (filling the last pack, `pack()`, the `length` bookkeeping), and `lrange.rs` reads them directly. Any command can get them out of sync, and every new list command would repeat the same logic.

**Fix:**
- Make the variant hold a list struct with private fields. Methods: `push_back`, `len`, `iter`, and later `push_front`/`pop_*`.
- Add an accessor on `RedisData` that returns the list or `WrongType`, so that each command does one call plus `?`.
- Keep `RedisData` an enum, not a trait: the set of types is closed, and commands need the concrete type.

**Done when:** no command touches `packs` or `length` directly.

**Status:** done in `2e7d7e7`: `RedisData` became `Data` in `src/data/types.rs`, holding `Data::List(List)` with private fields and `push_back`/`len`/`iter`/`is_empty`. The `WrongType` accessor wasn't added; commands still match `Data::List` themselves, which is fine until a few more list commands repeat it.

### [ ] LIST-5 (#33) `value.len() as u32` truncates silently
Labels: `p3`, `bug`, `area:lists`, `size:S`

**Context:** `ListPack::push` (`src/data/types.rs`) casts the length to `u32`. A value over 4 GB would get a wrong prefix and corrupt the pack. Capping bulk length in PROTO-1 makes this impossible in practice, but a `try_from` or a debug assertion documents the assumption.

**Depends on:** PROTO-1.

### [ ] LIST-6 (#34) More compact listpack encoding
Labels: `p3`, `feature`, `area:lists`, `size:L`

**Context:** every entry carries 8 bytes of length prefixes (4 before, 4 after). That's more than the data for short values like `"one"`. Packs are also capped by entry count (`LP_MAX_SIZE = 10`), while Redis caps them by bytes (`list-max-listpack-size -2` means 8 KB). `ListPack::new` also passes `LP_MAX_SIZE` (an entry count) to `BytesMut::with_capacity` (a byte count).

**Fix:** use a variable-width entry header and back-length like real listpacks, and limit packs by size in bytes. Don't change the iterator's interface (LIST-3), so nothing else has to change.

**Refs:** listpack spec: https://github.com/antirez/listpack/blob/master/listpack.md; REDIS_NOTES.md §3 "List".

### [x] LIST-7 (#50) `LRANGE k 0 9223372036854775807` overflows when counting elements
Labels: `p2`, `bug`, `area:lists`, `size:S`

**Context:** `invoke` in `lrange.rs` doesn't clamp a positive `stop` to `len - 1`, and then computes `to - from + 1`. With `stop = i64::MAX` and `start = 0`, that overflows: a panic in debug builds and in `cargo test`, a wrap-around in release builds that happens to give the right answer (`take` of a huge number). The algorithm in REDIS_NOTES.md §4.8 has the clamp step (`if stop >= len: stop = len - 1`); the code skipped it.

**Fix:** add the clamp. A test with `i64::MAX` as `stop` covers it.

**Status:** done in `e489bbf`, with the test `to_is_clamped_at_len_minus_1`.

---

## 7. Storage: `src/storage.rs`

### [ ] STOR-1 (#35) Active expiry
Labels: `p3`, `feature`, `area:storage`, `size:M`

**Context:** keys expire only when something reads them (`get_live`/`get_mut_live`). A key with a TTL that's never read again stays in memory forever.

**Fix:** a background task (`tokio::time::interval`) samples keys from `expiry` about 10 times per second and deletes the expired ones. Hold the lock briefly each time.

**Refs:** REDIS_NOTES.md §5 "Active expiry".

---

## 8. Tests: `tests/`

### [ ] TEST-1 (#36) Integration tests over TCP
Labels: `p1`, `test`, `area:tests`, `size:M`

**Context:** there are only unit tests (`input.rs`, `rpush.rs`). Nothing exercises the full path: socket, parser, command, reply. Every `client-crash` item above is a one-request test case.

**Fix:** create `tests/` that starts the server on a random port, writes raw RESP with `tokio::net::TcpStream`, and asserts on the raw reply bytes. Start with these cases:
- Every `client-crash` input
- Pipelined `PING PING`
- A command split across two writes
- `LRANGE k 0 -1`

**Refs:** REDIS_NOTES.md §6.

### [ ] TEST-2 (#37) Fuzz the RESP parser
Labels: `p3`, `test`, `area:tests`, `area:protocol`, `size:M`

**Context:** the parser takes untrusted bytes and has already had several panics (PROTO-1 to PROTO-4). `cargo fuzz` on `parse_data_bytes` would find the rest.

**Depends on:** PROTO-1 to PROTO-4, so the fuzzer doesn't keep rediscovering them.

### [ ] TEST-3 (#51) The `EXISTS` unit test never calls `EXISTS`
Labels: `p3`, `test`, `area:tests`, `size:S`

**Context:** `returns_number_of_existing_keys` in `exists.rs` sets two keys and stops. It asserts nothing about `exists::invoke`. Cases from REDIS_NOTES.md §4.2 worth covering: a missing key (`:0`), a repeated key (`EXISTS a a` gives `:2`), and an expired key counting as missing.

---

## 9. Dependencies and docs

### [ ] DEPS-1 (#38) Remove unused dependencies
Labels: `p3`, `chore`, `area:deps`, `size:S`

**Context:** `dashmap` and `anyhow` are in `Cargo.toml`, but nothing in `src/` uses them anymore: storage is a `Mutex<HashMap>`, and errors use `thiserror`.

### [ ] DOCS-1 (#39) Update REDIS_NOTES.md §1 and §7
Labels: `p2`, `docs`, `area:docs`, `size:S`

**Context:** several parts of the notes no longer match the code:
- **"Code layout":** mentions `CommandArray`, `src/data/types.rs`, `Value` and `DashMap`, none of which exist anymore.
- **"Implemented commands":** missing `DEL`, `RPUSH`, `LRANGE` and `EXISTS`.
- **"Implemented RESP types (`src/data/types.rs`)":** RESP types live in `src/data/resp_types.rs`; `types.rs` now holds the stored data (`Data`, `List`, `ListPack`).
- **Checklist:**
  - ECHO and the SET options are marked done but aren't (see CMD-1 and CMDP-6).
  - "CRLF check" is unchecked but already fixed.
  - "Error replies", "unwraps" and "Pipelining" are tracked here now as ERR-1, CONN-1 and CONN-2.
  - "Expiry race in `GET`" talks about `DashMap::remove_if`; the race is gone since storage moved behind one `Mutex`.
- **§7 "What this means for Daikon":** describes `Arc<DashMap>`, but the code now uses `Mutex<HashMap>`.

**Fix:** make §1 a short status summary and point to this file for open work.

---

## 10. Commands still to implement

In the order given in REDIS_NOTES.md §4, where each command and its edge cases are described. Each one can become its own `feature` issue labeled `area:commands`. Collection commands also get `area:lists` or a new area label.

- [x] CMDS-1 (#40) `EXISTS key [key ...]` (`p2`, `size:S`; done in `883d588`; zero-key arity is CMDP-9, missing test assertions are TEST-3)
- [ ] CMDS-2 (#41) `INCR` / `DECR` / `INCRBY` / `DECRBY` (`p2`, `size:M`, depends on CMDP-7)
- [ ] CMDS-3 (#42) `EXPIRE` / `PEXPIRE` / `PERSIST` (`p2`, `size:M`)
- [ ] CMDS-4 (#43) `TTL` / `PTTL` (`p2`, `size:S`)
- [ ] CMDS-5 (#44) `TYPE` (`p2`, `size:S`)
- [ ] CMDS-6 (#45) `LPUSH` (`p2`, `size:M`, LIST-4 is done so this means adding `push_front` to `List`; `LPUSH k a b c` inserts one by one, giving `c b a`)
- [ ] CMDS-7 (#46) `LLEN`, `LPOP`, `RPOP`, `LINDEX` (`p2`, `size:M`, LIST-3 and LIST-4 are done; `RPOP` and negative `LINDEX` want reverse iteration, the `DoubleEndedIterator` part of LIST-3 that wasn't built; popping the last element must delete the key)
- [ ] CMDS-8 (#47) `HSET` / `HGET` / `HGETALL` (`p2`, `size:M`)
- [ ] CMDS-9 (#48) Stretch goals: see REDIS_NOTES.md §5 (`p3`)
