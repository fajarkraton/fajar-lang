# GRAMMAR REFERENCE

> Formal EBNF Grammar Specification — Fajar Lang

---

## 1. Notation

```
Notation EBNF yang digunakan:
  rule      = definition ;
  'literal' = terminal string
  UPPER     = token dari lexer
  |         = alternatif
  [ ... ]   = opsional (0 atau 1)
  { ... }   = repetisi (0 atau lebih)
  ( ... )   = grouping
```

---

## 2. Program Structure

```ebnf
program     = { item } EOF ;

item        = { modifier } annotation fn_def
            | annotation struct_def
            | annotation enum_def
            | annotation const_def
            | context impl_block
            | context mod_decl
            | context trait_def
            | use_decl ;

annotation  = [ '@' IDENT [ '(' annotation_args ')' ] ] ;
annotation_args = IDENT { ',' IDENT } ;
context     = [ '@kernel' | '@device' | '@safe' | '@unsafe' | '@npu' | '@gpu' ] ;
modifier    = '@test' | '@should_panic' | '@ignore' | '@noinline'
            | '@naked' | '@no_mangle' | '@no_vectorize' ;
```

- A `context` in front of `impl`, `trait` or `mod` applies to every function
  inside, also in nested `impl` blocks and modules, unless the function has
  an annotation of its own: `@kernel impl Uart { .. }` checks every method as
  kernel code.
- A `modifier` belongs to a function (`fn`, `const fn`, `async fn`, `gen fn`).
- An annotation or modifier anywhere else is an error (PE010): any of them
  in front of `use`, `type` or `effect`; a modifier in front of a struct, a
  constant or a block; an annotation that is not a context in front of
  `impl`, `trait` or `mod`.

---

## 3. Declarations

```ebnf
fn_def      = 'fn' IDENT [ generic_params ] '(' params ')' [ '->' type_expr ] block_expr ;
params      = [ param { ',' param } ] ;
param       = IDENT ':' type_expr ;
generic_params = '<' generic_param { ',' generic_param } '>' ;
generic_param  = IDENT [ ':' trait_bound { '+' trait_bound } ] ;
trait_bound    = IDENT [ '<' type_expr { ',' type_expr } '>' ] ;

struct_def  = 'struct' IDENT [ generic_params ] '{' struct_fields '}' ;
struct_fields = field { ',' field } [ ',' ] ;
field       = IDENT ':' type_expr ;

enum_def    = 'enum' IDENT [ generic_params ] '{' enum_variants '}' ;
enum_variants = variant { ',' variant } [ ',' ] ;
variant     = IDENT [ '(' type_list ')' ] ;

impl_block  = 'impl' [ generic_params ] [ trait_name 'for' ] type_name '{' { annotation fn_def } '}' ;

trait_def   = 'trait' IDENT [ generic_params ] '{' { trait_method } '}' ;
trait_method = 'fn' IDENT '(' params ')' [ '->' type_expr ] [ block_expr ] ';'? ;

const_def   = 'const' IDENT ':' type_expr '=' expr ';'? ;

use_decl    = 'use' use_path ';' ;
use_path    = IDENT { '::' IDENT } [ '::' ( '*' | '{' IDENT { ',' IDENT } '}' ) ] ;
// `use name` with one segment also brings in the file `name.fj` that lies
// next to the importing file. That file is analysed in full; an error in
// it is reported at the `use` line (SE026).

mod_decl    = 'mod' IDENT [ '{' { item } '}' ] ;
```

---

## 4. Statements

```ebnf
stmt        = let_stmt | const_stmt | expr_stmt | jump_stmt ;

let_stmt    = 'let' [ 'mut' ] IDENT [ ':' type_expr ] '=' expr ';'? ;
const_stmt  = 'const' IDENT ':' type_expr '=' expr ';'? ;

expr_stmt   = expr ';'? ;

jump_stmt     = return_stmt | break_stmt | continue_stmt ;
return_stmt   = 'return' [ expr ] ';'? ;
break_stmt    = 'break' [ LABEL ] [ expr ] ';'? ;
continue_stmt = 'continue' [ LABEL ] ';'? ;
```

The operand of `return` and of `break` must start on the same line as the
keyword. A `return` or `break` at the end of a line has no operand.

### 4.1 Semicolon Rules

Semicolons are **optional** statement terminators. In blocks:
- Expression **with** semicolon → statement (value discarded)
- Expression **without** semicolon as last in block → block's return value
- `let`, `const`, `return`, `use` → semicolon optional but recommended

### 4.2 Line Rules

Without a semicolon, a statement ends at the end of its line unless the next
line visibly continues it:

- A line that starts with an infix operator continues the expression from the
  line before: `+`, `/`, `==`, `&&`, `||`, `|>`, `.method()` and so on.
- `-`, `*`, `&` and `|` are prefix operators as well as infix operators. At the
  start of a line they are read by how they are written:
  - directly against their operand (`-1`, `*p = v`, `&x`, `|a| a + 1`): prefix,
    and the line is a **new statement**;
  - followed by a space (`- b`, `* 2`, `& MASK`, `| FLAG`): infix, and the line
    **continues** the expression.
- A line that starts with `(` or `[` is a new statement, never a call or an
  index on the value of the line before.

```fajar
fn not_found(xs: [i64]) -> i64 {
    let n = len(xs)
    println(n)
    -1                  // a new statement: the function returns -1
}

fn mode() -> i64 {
    let flags = 4
        | 2             // continues the line before: flags is 6
    flags
}
```

---

Nesting is limited. The parser allows 256 levels and reports deeper code
as an error (PE012), once, and stops. What a construct counts for follows
the stack its parsing takes:

| Construct, nested in itself | Levels | Accepted |
|---|---|---|
| parenthesis, call, index, array, tuple, closure, type, pattern, `else if`, operator of one expression (`a + b + c + ...`) | 1 | about 250 |
| block, `if`, `while`, `for`, `loop`, `match` arm, struct literal | 2 | about 125 |
| function, module | 4 | about 60 |

The deepest file among the 1,253 `.fj` files of this repository and the
FajarOS sources uses 54 levels (`stdlib/lexer.fj`); 1,193 of them stay
under 16. At the limit the parser of a debug build uses 6 MB of stack.

### 4.3 Assignment Targets and Receivers

The left side of an assignment is a variable or a part of one, however deep:

```ebnf
place = IDENT { '.' IDENT | '[' expr ']' } ;
```

`grid[i][j] = v`, `o.inner.v += 1` and `ps[i].v = v` change the variable at
the root (`grid`, `o`, `ps`). An index expression in the target is evaluated
once. A target that is not a place, such as `make().v = 1`, is an error
(RE007): the value would have nowhere to go.

A method declared with `&mut self` changes the place it is called on:
`c.inc()`, `w.counter.inc()` and `cs[1].inc()` update `c`, `w` and `cs`. Called
on a temporary value (`make().inc()`), only the result of the call is kept.

### 4.4 Number Literals

```ebnf
INT_LIT   = DEC_DIGITS | '0x' HEX_DIGITS | '0b' BIN_DIGITS | '0o' OCT_DIGITS ;
FLOAT_LIT = DEC_DIGITS '.' DEC_DIGITS [ EXPONENT ] | DEC_DIGITS EXPONENT ;
EXPONENT  = ( 'e' | 'E' ) [ '+' | '-' ] DEC_DIGITS ;
```

- `_` may separate digits (`1_000_000`, `0xFFFF_0000`).
- A number literal ends where its digits end. A letter, a digit or `_`
  written directly after it is an error (LE004): `0b102`, `0o18`, `123abc`.
- Type suffixes (`42i32`, `2.5f32`) are **not supported** (LE004). Annotate the
  binding (`let x: i32 = 42`) or convert (`42 as i32`).
- An integer literal must fit in 64 bits (LE006 otherwise). A value above
  `i64::MAX` is kept as that 64-bit pattern: `0xFFFF_FFFF_FFFF_FFFF` is `-1`
  when read as `i64`. `-9223372036854775808` is the smallest `i64`.
- A float literal must be finite: `1e999` is an error (LE006).

---

## 5. Expressions (Precedence Order)

Dari terendah ke tertinggi (19 levels):

```ebnf
expr        = assignment ;

// Level 1: Assignment (Right-associative)
assignment  = pipeline [ ('=' | '+=' | '-=' | '*=' | '/=' | '%='
                         | '&=' | '|=' | '^=' | '<<=' | '>>=') pipeline ] ;

// Level 2: Pipeline (Left-associative)
pipeline    = logic_or { '|>' logic_or } ;

// Level 3: Logical OR (Left-associative)
logic_or    = logic_and { '||' logic_and } ;

// Level 4: Logical AND (Left-associative)
logic_and   = bit_or { '&&' bit_or } ;

// Level 5: Bitwise OR (Left-associative)
bit_or      = bit_xor { '|' bit_xor } ;

// Level 6: Bitwise XOR (Left-associative)
bit_xor     = bit_and { '^' bit_and } ;

// Level 7: Bitwise AND (Left-associative)
bit_and     = equality { '&' equality } ;

// Level 8: Equality (Left-associative)
equality    = comparison { ('==' | '!=') comparison } ;

// Level 9: Comparison (Left-associative)
comparison  = range { ('<' | '>' | '<=' | '>=') range } ;

// Level 10: Range (Non-associative)
range       = bit_shift [ '..' [ '=' ] bit_shift ] ;

// Level 11: Bit Shift (Left-associative)
bit_shift   = addition { ('<<' | '>>') addition } ;

// Level 12: Addition (Left-associative)
addition    = multiply { ('+' | '-') multiply } ;

// Level 13: Multiplication / Matrix Multiply (Left-associative)
multiply    = power { ('*' | '/' | '%' | '@') power } ;

// Level 14: Power (Right-associative)
power       = cast [ '**' cast ] ;

// Level 15: Type Cast (Left-associative)
cast        = unary [ 'as' type_expr ] ;

// Level 16: Unary (Right-associative, prefix)
unary       = ( '!' | '-' | '~' | '&' | '&mut' ) unary | try_expr ;

// Level 17: Try / Error Propagation (Postfix)
try_expr    = postfix [ '?' ] ;

// Level 18: Postfix (Left-associative)
postfix     = primary { call | index | field | method } ;

call        = '(' [ call_arg { ',' call_arg } ] ')' ;
call_arg    = [ IDENT ':' ] expr ;
index       = '[' expr ']' ;
field       = '.' IDENT ;
method      = '.' IDENT call ;

// Level 19: Primary (Atoms)
primary     = INT_LIT | FLOAT_LIT | STRING_LIT | BOOL_LIT | CHAR_LIT
            | IDENT
            | '(' expr ')'
            | array_lit | tuple_lit | tensor_lit
            | if_expr | match_expr | while_expr | for_expr | loop_expr
            | block_expr
            | closure_expr ;
```

### 5.1 Named Arguments

Function calls support both positional and named arguments:

```ebnf
call_arg    = [ IDENT ':' ] expr ;
```

Example: `add(a: 1, b: 2)` or `add(1, 2)`. Named and positional cannot be mixed.

---

## 6. Type Expressions

```ebnf
type_expr   = simple_type | generic_type | tensor_type | pointer_type
            | tuple_type | array_type | slice_type | fn_type
            | ref_type ;

simple_type = 'bool' | 'i8' | 'i16' | 'i32' | 'i64' | 'i128' | 'isize'
            | 'u8' | 'u16' | 'u32' | 'u64' | 'u128' | 'usize'
            | 'f32' | 'f64' | 'char' | 'str' | 'void' | 'never'
            | IDENT ;

generic_type = IDENT '<' type_expr { ',' type_expr } '>' ;
tensor_type  = ( 'tensor' | 'Tensor' ) '<' simple_type '>' '[' dim { ',' dim } ']' ;
dim          = INT_LIT | '*' | SYM_DIM ;
SYM_DIM      = uppercase-initial IDENT ;  (* symbolic dim, fn-signature-scoped;
                                             unified per call site — TE011 on
                                             conflict. P3 Compass §6.3 / D3a *)
pointer_type = '*const' type_expr | '*mut' type_expr ;
ref_type     = '&' [ 'mut' ] type_expr ;
tuple_type   = '(' type_expr { ',' type_expr } ')' ;
array_type   = '[' type_expr ';' INT_LIT ']' ;
slice_type   = '[' type_expr ']' ;
fn_type      = 'fn' '(' type_list ')' '->' type_expr ;
```

---

## 7. Pattern Matching

```ebnf
match_expr  = 'match' expr '{' { match_arm } '}' ;
match_arm   = pattern [ 'if' expr ] '=>' ( expr | block_expr | jump_stmt ) ','? ;
pattern     = literal_pat | ident_pat | tuple_pat | struct_pat
            | enum_pat | range_pat | wildcard_pat ;

literal_pat = INT_LIT | FLOAT_LIT | STRING_LIT | BOOL_LIT ;
ident_pat   = IDENT ;
tuple_pat   = '(' pattern { ',' pattern } ')' ;
struct_pat  = IDENT '{' field_pat { ',' field_pat } '}' ;
field_pat   = IDENT [ ':' pattern ] ;
enum_pat    = IDENT '::' IDENT [ '(' pattern { ',' pattern } ')' ] ;
range_pat   = INT_LIT '..' [ '=' ] INT_LIT ;
wildcard_pat = '_' ;
```

An arm may end the function or the enclosing loop: `0 => return v`,
`1 => break`, `2 => continue`. Such an arm has type `never` and does not
decide the type of the `match`. Wherever an expression is expected, a
`jump_stmt` is read as the block `{ jump_stmt }`.

---

## 8. Block & Control Flow Expressions

```ebnf
block_expr  = '{' { stmt } [ expr ] '}' ;

if_expr     = 'if' expr block_expr [ 'else' ( if_expr | block_expr ) ] ;
while_expr  = 'while' expr block_expr ;
for_expr    = 'for' IDENT 'in' expr block_expr ;
loop_expr   = 'loop' block_expr ;

match_expr  = 'match' expr '{' { match_arm } '}' ;
match_arm   = pattern [ 'if' expr ] '=>' ( expr | block_expr ) ','? ;
```

---

## 9. Closure Expressions

```ebnf
closure_expr = '|' [ closure_param { ',' closure_param } ] '|'
               [ '->' type_expr ] ( expr | block_expr ) ;
closure_param = IDENT [ ':' type_expr ] ;
```

Examples:
```fajar
|x| x * 2
|x: i32, y: i32| -> i32 { x + y }
|| println("hello")
```

---

## 10. Gradient Control Block

```ebnf
no_grad_block = 'with' 'no_grad' block_expr ;
```

Example:
```fajar
with no_grad {
    let pred = model.forward(input)
}
```

> Note: `with` is a contextual keyword, only recognized before `no_grad`.

---

## 11. Operator Precedence Summary

| Level | Name | Operators | Assoc |
|-------|------|-----------|-------|
| 1 | Assignment | `= += -= *= /= %= &= \|= ^= <<= >>=` | Right |
| 2 | Pipeline | `\|>` | Left |
| 3 | Logical OR | `\|\|` | Left |
| 4 | Logical AND | `&&` | Left |
| 5 | Bitwise OR | `\|` | Left |
| 6 | Bitwise XOR | `^` | Left |
| 7 | Bitwise AND | `&` | Left |
| 8 | Equality | `== !=` | Left |
| 9 | Comparison | `< > <= >=` | Left |
| 10 | Range | `.. ..=` | None |
| 11 | Bit Shift | `<< >>` | Left |
| 12 | Addition | `+ -` | Left |
| 13 | Multiply | `* / % @` | Left |
| 14 | Power | `**` | Right |
| 15 | Type Cast | `as` | Left |
| 16 | Unary | `! - ~ & &mut` | Right |
| 17 | Try | `?` | Postfix |
| 18 | Postfix | `. () [] .method()` | Left |
| 19 | Primary | Literals, idents, groups | - |

---

*Grammar Version: 0.2 | Updated: 2026-03-05 | Aligned with FAJAR_LANG_SPEC.md v0.1 + Gap Analysis fixes*
