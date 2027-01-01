# Static message references

See the [quick start](../README.md) for the generated query API. References are an authoring feature. They do not change the argument list, locale state, or return type of a query.

## Syntax

| In a TOML string | Meaning |
| --- | --- |
| `{name}` or `{id:08X}` | A runtime argument with an optional format specifier |
| `{@title}` or `{@menu.file.open}` | A static message at the root of this language file |
| `{@shared.brand.app}` | A local key under `[shared.brand]` |
| `{@shared::brand.app}` | A static term supplied by the locale configuration package |
| `{{@menu.file.open}}` | The literal text `{@menu.file.open}` |

Each dot-separated segment follows the same Rust identifier rules as a translation key. The path must have at least one segment. Spaces, format specifiers, and relative paths are invalid. A reference can point forward, appear multiple times, or refer to a message that uses other static messages. Authors choose which text to share explicitly.

```toml
[help]
example = "{@labels.literal} in {@labels.app} ({id:08X})"

[labels]
literal = "{{name}}"
app = "{@product.name}"

[product]
name = "Notes"
```

`text::help::example(42)` returns `{name} in Notes (0000002A)`. The escaped braces in `literal` survive substitution. They introduce no argument named `name`. A target containing a real runtime argument is a compile error, even if the caller has an argument with that name.

## Resolution and fallback

1. Parse each string once in its own language file. Record reference spans separately from runtime arguments. Resolve targets from the file root regardless of declaration order.
2. Check dependencies and expanded byte counts before building the expanded strings. Reuse the result for each target. The resolver replaces only the original reference spans and never interprets inserted text as another template.
3. Decode doubled braces once for static messages. For a message with arguments, preserve doubled braces for the final Rust `format!` call. Static queries use the ordinary locale match and string literals. Neither query needs a runtime catalog or a reference lookup.
4. Compare keys and argument names against the default locale. Each language can choose its own references and argument order. The existing formatting trait requirements combine across languages.

With `fallback: true`, a missing key or absent non-default file inherits the **entire expanded default message**. For example, if `welcome` is missing in French and the English message uses `{@greeting}`, the inherited sentence uses the English greeting even if a French greeting exists. A French `welcome` that explicitly references a missing French `greeting` fails to compile. This rule also applies to shared terms. Missing shared terms stay unavailable to explicit references. The default file is required, and extra keys and invalid translations still fail validation.

Errors identify the source file and key. Graph errors include a path such as `menu.open -> labels.action -> menu.open`. A target must be a nonempty string. A table cannot be inserted into a string.

## Resource limits

Each language file allows a dependency chain of up to 64 messages, including the starting message. An expanded message with references may use up to 1 MiB, and all such results in one file may use up to 16 MiB. Counts use UTF-8 bytes before brace decoding. Repeated insertions count each time they contribute bytes. A shared term is already resolved by its owner and counts as one leaf in the consumer. These budgets limit reference expansion, not the size of the original TOML input.

## Shared packages

In the [language package](../examples/shared/language), `shared: "terms"` in `define_locales!` selects `terms/<tag>.toml` relative to its manifest. Each file supplies only static terms. Terms can refer to other entries in the same file with `{@key}`. They cannot access consumer messages. Without `shared`, a single package can still use all local references.

The configuration package passes expanded strings to consumers through its exported `catalog!` macro. Consumers can rename that dependency, and the configuration package can rename `localnx`. No consumer has to locate another package's source directory, read a sibling package's files, or install a build script. The host compiler performs resolution even when the binary targets a different platform.

Cargo tracks the files read by each package via `include_str!`. Editing an existing shared file rebuilds the owner and can rebuild all consumers of its macro, including those that do not use the particular changed term. A file absent during a fallback build cannot be registered this way. When adding such a file, also touch the owning macro invocation or clean that package once.

Keep resource files inside the package that reads them. If using `package.include`, list the term directory in the owner and the local translations in each consumer. Check the archive contents with `cargo package --list` in each package. For registry publication, publish `localnx-macros` before the matching `localnx`, then the language package before its consumers. Declare dependency versions for published packages.

Run `cargo test -p localnx --test incremental -- --ignored` to build an isolated offline consumer, check the package file list, edit both kinds of resources and verify the rebuilt output. The test requires the dependencies to be available in Cargo's local cache.
