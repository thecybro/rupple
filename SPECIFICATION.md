# Rupple language specification (current snapshot)

> Rupple is experimental. This document describes the language subset currently accepted by the frontend and supported by native C code generation. It is a snapshot, not a promise of a stable syntax or ABI. Features that the lexer may recognize but the type checker/code generator does not support are not part of this specification.

## 1. Program and modules

A program consists of a root source file and the modules it declares. The root module must define the native entry point:

```rpl
fn main() {
    // statements
}
```

For native compilation, `main` must be in the root module, take no parameters, and return `Unit` (written by omitting `-> return_type`). Other functions may take typed parameters and return `int`, `bool`, or `Unit`.

A module is declared with `mod name;`. The loader looks for either `name.rpl` beside the declaring source file or `name/mod.rpl`. Defining both is an error. A directory module may declare child modules using the same rule. Module paths use `::`, for example `math::add(1, 2)`. Functions and child modules are private unless declared `pub`; a private item cannot be referenced from outside its containing module.

The hosted standard library is explicitly declared for now:

```rpl
mod std;
```

The current hosted API includes `std::io::print(value: int)`, which writes the integer followed by a newline. The compiler bundles this Rupple module and its host C runtime implementation.

## 2. Types and values

The currently supported types are:

- `int`: signed 64-bit integer in the current C backend.
- `bool`: `true` or `false`.
- `Unit`: the result of a function with no declared return type; there is no source-level `Unit` value to construct.

There are no implicit conversions between types. A `let` binding with an explicit type annotation must have an initializer of that type; without an annotation, its type is inferred from the initializer.

```rpl
let count: int = 3;
let enabled = true; // inferred as bool
```

String and floating-point literals may be recognized by parts of the frontend, but they are not currently supported by the checked native language subset.

## 3. Bindings and assignment

Bindings are immutable by default. Use `let mut` to declare a mutable binding:

```rpl
let fixed = 10;
let mut count = 0;
count = count + 1;
count += 1;
count -= 1;
```

Assigning to an immutable binding is a type-checking error. Assignment is a statement, not an expression. The supported compound assignments are `+=` and `-=`.

`++` and `--` are also supported as prefix or postfix unary operators on a mutable integer identifier. Each changes the binding by one; they do not accept a custom increment/decrement amount.

## 4. Functions

Functions have typed parameters and at most one return type:

```rpl
pub fn add(left: int, right: int) -> int {
    return left + right;
}

fn log(value: int) {
    std::io::print(value);
}
```

A function without `-> type` returns `Unit`. Calls must resolve to a visible function, pass the declared number of arguments, and use matching argument types. Return expressions must match the function's return type. Every non-`Unit` Rupple function body must have a return guaranteed by the current checker; a return nested only inside an `if` or `while` does not guarantee that all paths return.

## 5. Statements and control flow

The supported statements are local `let` declarations, assignment, function calls/expression statements accepted by the parser, `if`, `while`, and `return`.

Conditions for `if` and `while` must have type `bool`:

```rpl
if count > 0 {
    count -= 1;
}

while count < 10 {
    count += 1;
}
```

There is no `else` branch in the current parsed/typed AST. Although `else` is recognized as a keyword by the lexer, it is not currently supported language syntax.

## 6. Expressions and operators

Expressions include integer and boolean literals, identifiers, parenthesized expressions, function calls, arithmetic and boolean binary operators, comparisons, and supported unary operators.

### Arithmetic

| Operator | Meaning | Types/result |
| --- | --- | --- |
| `+` | addition | `int, int -> int` |
| `-` | subtraction | `int, int -> int` |
| `*` | multiplication | `int, int -> int` |
| `/` | division | `int, int -> int` |

### Comparison

| Operator | Meaning | Supported operands/result |
| --- | --- | --- |
| `==` | equal | `int, int -> bool`; `bool, bool -> bool` |
| `!=` | not equal | `int, int -> bool`; `bool, bool -> bool` |
| `<`, `<=`, `>`, `>=` | integer ordering | `int, int -> bool` |

### Boolean operators

| Operator | Meaning | Types/result |
| --- | --- | --- |
| `!` | logical not | `bool -> bool` |
| `&&` | logical and | `bool, bool -> bool` |
| `||` | logical or | `bool, bool -> bool` |

The C backend emits `&&` and `||` with C's short-circuit behavior: the right operand is evaluated only when required by the left operand.

Unary `+` and `-` operate on integers. Prefix and postfix `++`/`--` operate on mutable integer identifiers as described above.

From lowest to highest, the current expression precedence is:

1. `||`
2. `&&`
3. `==`, `!=`
4. `<`, `<=`, `>`, `>=`
5. `+`, `-`
6. `*`, `/`
7. prefix unary operators
8. postfix unary operators and function calls
9. literals, identifiers, and parenthesized expressions

Assignment is a statement and is not included in expression precedence.

Integer overflow and division-by-zero semantics are not yet specified as stable Rupple behavior; programs should not rely on a particular result for those cases.

## 7. Static checking

The frontend type-checks and resolves names before code generation. It rejects, among other errors:

- unknown or inaccessible functions/modules and unknown variables;
- wrong function argument count or argument types;
- incompatible operator operand types;
- assigning to an immutable binding;
- invalid return types or non-`Unit` functions without a guaranteed return.

The C backend consumes the checked representation; it does not repeat source-level name or type resolution.

## 8. Not in the current specification

The following are not currently supported as part of the checked native language: strings, floating-point values, `else`, loops with `break`/`continue`, user-defined types, traits, generics, closures, implicit std/prelude imports, and cross-target compilation. The language and generated C ABI are not stable yet.
