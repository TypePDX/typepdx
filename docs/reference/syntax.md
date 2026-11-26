# PDX and CWT syntax

This page specifies the syntax implemented by `tpd_syntax` for Hearts of Iron IV PDX script
(`.txt`) and CWTools configuration (`.cwt`): the byte-level contract, the token set, both
grammars and how parse errors are represented. Whether a block is a record, list or scope is
decided by later layers from the generated schema.

## Source text and encoding

Parsing starts from bytes (`&[u8]`). `tpd_span::SourceText::decode` decodes them as:

1. UTF-8 when the bytes are valid UTF-8 (a UTF-8 BOM is preserved as a token);
2. Latin-1 otherwise, byte for byte.

`SourceText::to_bytes` reproduces the original bytes for both cases. The parser stores the
decoded text in the CST, and `Parse::to_bytes` returns the exact input bytes: round-tripping
never normalises whitespace, comments, quoting or line endings.

## Tokens

The lexer keeps every byte and classifies:

| Kind | Examples |
|---|---|
| whitespace | spaces, tabs, CR, LF |
| line comment | `# …`, `// …` |
| block comment | none (not part of the PDX/CWT grammar) |
| quoted string | `"text"`, escapes are kept verbatim |
| atom | `add_political_power`, `yes`, `0.5`, `var:name`, `@var`, `key.nodes` |
| punctuation | `{`, `}`, `=`, `<`, `>`, `[`, `]`, `(`, `)`, `,` |

CWT mode additionally recognises bracketed keys (`alias[effect:add_ideas]`,
`type[focus]`, `enum[dlc]`) and `##`/`###` annotations as trivia attached to entries.

## Grammar

PDX script is a sequence of statements:

```text
file       := statement*
statement  := key operator value
key        := atom | string
operator   := "=" | "<" | ">" | "==" | "!=" | ">=" | "<="
value      := atom | string | "{" statement* "}"
                 | list | value-bracket
```

Lists (`{ 1 2 3 }`), anonymous value blocks and mixed lists are accepted where the schema
allows them. CWT uses the same statement grammar with bracket keys and annotation comments
before entries or fields.

## Concrete syntax tree

The parser produces a rowan CST with lossless trivia:

```text
SourceFile
  Statement
    Key (Atom)
    Whitespace
    Operator
    Value / Block
```

`SyntaxKind` distinguishes tokens and nodes; `AstNode::cast` provides the typed facade
(`SourceFile`, `Statement`, `Value`, `Block`). `debug_tree` renders the CST for `typepdx
parse --tree`.

Recovery: PDX script is parsed the way the engine reads it. The end of input closes any
still-open blocks, and closing braces that match nothing are ignored when only whitespace or
comments follow them; both keep the bytes in the tree without producing an error. A missing
value or operator still produces a `SyntaxError` with a byte span, and the parser continues
at the next statement: a value-less statement right before a `}` reports the missing value
but leaves the `}` for its block, so one bad line cannot cascade into a file-wide
unterminated-block report. CWT config keeps the strict grammar, where an unclosed block is a
`SyntaxError`. Nesting is capped so pathological input cannot recurse unbounded.
`Parse::errors` exposes the errors and `Parse::line_index` maps them to positions.

## Printing and formatting

- `print_verbatim(&parse)` reproduces the input bytes exactly.
- `Formatter::new(style).format(&source)` renders canonical output with tabs, two spaces or
  four spaces; `format_source` uses tabs.
- The formatter sorts nothing and preserves comments, but normalises indentation, spacing
  around operators and line breaks. Formatting is idempotent.

Byte-exact round-tripping is a CI invariant: `cargo xtask corpus` verifies every committed
fixture and optionally a full game installation.
