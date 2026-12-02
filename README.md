# ScriptRS

[![License](https://img.shields.io/badge/License-AGPL--3.0-blue?style=flat-square)](LICENSE)
[![Rust](https://img.shields.io/badge/Rust-2021-DEA584?style=flat-square&logo=rust&logoColor=white)](Cargo.toml)
[![Typed IR](https://img.shields.io/badge/IR-Typed%20IR-3B82F6?style=flat-square)](#design-principles)
[![Interval Analysis](https://img.shields.io/badge/Analysis-Interval%20Analysis-6366F1?style=flat-square)](#design-principles)

[![JS Codegen](https://img.shields.io/badge/Codegen-JS%20Codegen-F7DF1E?style=flat-square&logo=javascript&logoColor=black)](#tech-stack)
[![Monomorphic JS](https://img.shields.io/badge/Output-Monomorphic%20JS-0F766E?style=flat-square)](#design-principles)
[![Deopt-Safe](https://img.shields.io/badge/Runtime-Deopt--Safe-10B981?style=flat-square)](#design-principles)
[![syn](https://img.shields.io/badge/Parser-syn-8B5CF6?style=flat-square)](#frontend-first-slice)

## Overview

**ScriptRS** is a compiler core that generates **idiomatic, deopt-safe JavaScript** from a typed intermediate representation (IR).

---

## Design Principles

- **Scalar Types:** `i8`, `i16`, `i32`, `u8`, `u16`, `u32`, `f32`, `f64`, `bool` (`i64`/`u64` are not yet supported; see [Roadmap](#roadmap)).
- **Proven Internal Transitions:** Type-to-type transitions in internal code are **proven** via range analysis; wherever proven, redundant coercions such as `|0` or `& 255` are omitted.
- **Boundary Guards:** Guards are emitted at the boundary for externally supplied values, with policies specified in syntax by the developer:
  - `Strict`: errors if the value does not match the type
  - `Wrap`: wraps the value
  - `Refine(lo, hi)`: range check that feeds into internal analysis
  - `Trusted`: no guard (similar to `unsafe`)
- **Target JS:** Aims for fixed-type, monomorphic output that preserves hidden classes.

---

## Tech Stack

| Layer             | Technology                                  | Role                                            |
| :---------------- | :------------------------------------------ | :---------------------------------------------- |
| **Core Compiler** | Rust (`edition = 2021`)                     | Typed IR, type checking & JS emission           |
| **Frontend**      | `syn` (`full`, `parsing`, `printing`), `proc-macro2` | Restricted Rust syntax parsing with spans |
| **Analysis**      | `i128`-based Interval Analysis              | Range proofs, bounds elimination & narrowing    |
| **Target**        | Idiomatic JavaScript (`.mjs`)               | Monomorphic, deopt-safe codegen                 |
| **Verification**  | `cargo test`, Node.js                       | Semantics validation & control-flow benchmarks  |

---

## Running

```sh
cargo run
cargo test
```

The default flow reads `docs/examples/demo.rs` in restricted Rust syntax and generates `dev/out/generated.mjs`:

```sh
cargo run -- dev/out/generated.mjs
cargo run -- docs/examples/demo.rs dev/out/generated.mjs
cargo run -- --ir-demo dev/out/ir-demo.mjs
node docs/tests/semantics.mjs
node docs/tests/bench-control.mjs
```

`--ir-demo` runs the hand-crafted IR demo. Identical outputs verify that the frontend lowers accurately to the existing IR.

---

## Frontend (First Slice)

`src/frontend.rs` lowers a restricted Rust syntax into the existing IR using `syn`. This is not a Rust subset, but Comet with Rust syntax: identical syntax may carry different semantics.

### Supported Constructs

- `struct` (named fields, scalar/struct fields)
- `fn` / `pub fn`, scalar and `&[u8]` / `&[Struct]` parameters
- `let`, `let mut`, simple identifier patterns, type annotations
- Assignment and compound assignment (`+=`, `-=`, `*=`, `/=`, `%=`, bitwise and shift variants)
- `return`, block-tail expressions
- `if/else`, `while`, `break`, `continue` (unlabeled; as statements)
- `for i in start..end`
- Indexing, field access, `.len()`, function calls
- Struct literals, `as` casts
- Arithmetic `+ - * / %`, bitwise `& | ^`, shifts `<< >>`
- Comparisons `< <= > >= == !=`, logical `&& || !`

### Boundary Policies

Boundary policies are declared via function attributes:

```rust
#[comet::wrap]
pub fn mulWrap(a: i32, b: i32) -> i32 { a * b }

#[comet::refine(0, 100)]
pub fn dbl(x: i32) -> i32 { x + x }

#[comet::trusted]
pub fn sumPoints(a: &[Point]) -> i32 { /* ... */ }
```

- `pub fn`: exported, defaults to `Strict`.
- Private `fn`: internal function, defaults to `Trusted` (no guard).
- `#[comet::wrap]`: sets all parameters to `Wrap`.
- `#[comet::trusted]`: sets all parameters to `Trusted`.
- `#[comet::refine(lo, hi)]`: single-parameter functions only; sets the integer parameter to `Refine(lo, hi)`.

### Current Slice Boundaries & Semantics

- **Unsupported in this slice:** `loop`, `match`, `if let`, labeled `break`/`continue`, `break value`, `usize`, `isize`, `i64/u64`, `String`, `Vec`, non-slice references, and borrow checking.
- **Unary & attribute rules:** Unary negation is only supported on numeric literals; `!x` is available as logical NOT. Per-parameter comet attributes are rejected; policy is function-level.
- **Array Bounds Proofs:** Array indexing is proven in two ways:
  - `for i in 0..a.len()` loop counter
  - `if i < a.len()` guard (and additionally `i >= 0` for signed types)
  The proof is valid only when both the index and array are simple variables, `a` is immutable, and assignments to the index variable or array do not invalidate the proof; otherwise compilation is rejected.
- **Division & Overflow:** Integer `/` and `%` throw `RangeError` via a helper on division by zero; proven non-zero divisions are emitted without the helper. Overflow behavior is wrapping and intentionally differs from Rust.
- **Benchmarks & Design Docs:** Control-flow slice benchmarks showed that generated code is at parity with hand-written guarded JS, with measurable cost coming from boundary guards and zero checks rather than codegen shape ([control-flow-baseline.md](docs/benchmarks/control-flow-baseline.md)). See [0002-restricted-rust-frontend.md](docs/decisions/0002-restricted-rust-frontend.md) and [0003-control-flow-slice.md](docs/decisions/0003-control-flow-slice.md) for details.

---

## Project Structure

| Path                                             | Description                                     |
| :----------------------------------------------- | :---------------------------------------------- |
| [src/types.rs](src/types.rs)                     | Scalar types and narrowing patterns             |
| [src/range.rs](src/range.rs)                     | `i128`-based interval/range analysis            |
| [src/ir.rs](src/ir.rs)                           | IR definitions and boundary policies (incl. structs) |
| [src/emit.rs](src/emit.rs)                       | Type checking, JS code generation, and tests    |
| [src/frontend.rs](src/frontend.rs)               | Restricted Rust syntax to IR lowering           |
| [src/demo.rs](src/demo.rs)                       | Hand-crafted IR demo (`--ir-demo`)              |
| [docs/examples/demo.rs](docs/examples/demo.rs)   | Frontend example source                         |
| [docs/](docs/README.md)                          | Architecture decisions and benchmark records    |
| `docs/tests/`                                    | Semantic tests and benchmark scripts            |

---

## Roadmap

- [x] **Control flow:** `if/else`, `while`, `break/continue`, comparison and logical operators, division/modulo, per-branch range joining, and guard-based index proofs ([0003-control-flow-slice.md](docs/decisions/0003-control-flow-slice.md)).
- [x] **Control-flow benchmarks:** Baseline parity measurements ([bench-control.mjs](docs/tests/bench-control.mjs), [control-flow-baseline.md](docs/benchmarks/control-flow-baseline.md)).
- [ ] **Extended guard proofs:** `a.len() - 1`, cast indices, and two-part non-zero intervals.
- [ ] **Per-parameter policy attributes:** e.g. `#[comet::wrap(param)]`.
- [ ] **Struct enhancements:** Forward references for structs and nested struct fields.
- [ ] **Proc-macro & runtime integration:** Proc-macro crate accepting `#[comet::...]` attributes for `rustc`; concretizing direct `rustc` / `comet_rt` paths.
- [ ] **`i64`/`u64` strategy:** `f64` + 53-bit proof, `BigInt`, or hi/lo representation.
- [ ] **Hot-path `u32`:** Keep `u32` as an `int32` bit pattern on the hot path.
- [ ] **Struct and typed arrays (next slice):** First slice complete (`u8[]`, fixed-layout `Struct`). `i32`/`f64` arrays, struct array allocation, and field writes in the next slice ([0001-typed-array-struct-slice.md](docs/decisions/0001-typed-array-struct-slice.md)).
- [ ] **Optional `StructArr` validation:** Optional shape validation at the `StructArr` boundary.
- [ ] **Accumulation research:** Range-proven accumulation research for the `i32` addition cliff.

---

## Project Assistance

If you find **ScriptRS** useful and want to support the project:

- Share or write about Comet on [X (Twitter)](http://x.com/), [Dev.to](https://dev.to/), [Medium](https://medium.com/), or your blog.
- Open issues or share feedback on compiler diagnostics, range proofs, and JS codegen.

---

## Contributing

Contributions are welcome! Feel free to open an issue or submit a pull request with tests (`cargo test` and `node docs/tests/semantics.mjs`) for bug fixes, range-analysis improvements, or documentation updates.

---

## License

ScriptRS is available under either the **GNU Affero General Public License v3.0** ([LICENSE](LICENSE)) or a **Commercial License**.

- **Open-Source (GNU AGPLv3):** Permits use in open-source projects, subject to full source code disclosure for derivative and integrated works, including network-accessible deployments. Pursuant to AGPLv3 Section 7, the **ScriptRS** name and associated marks may not be used to endorse or promote derived products without prior written authorization.
- **Commercial License:** Commercial use, closed-source integration, redistribution, or deployment without open-source disclosure under GNU AGPLv3 requires a separate written commercial license. Unauthorized commercial use is not permitted. For commercial licensing inquiries, contact [cometsw@hotmail.com](mailto:cometsw@hotmail.com).
