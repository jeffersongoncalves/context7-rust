![context7-rust](banners/context7-rust.png)

# context7-rust

[Context7](https://context7.com) from the terminal: search libraries, fetch up-to-date documentation snippets, submit new sources for indexing and manage your teamspace policies. One native `context7` binary.

```console
> context7 search laravel queues --fast
+------------------------------+---------+-------------+----------+-------+
| ID                           | Title   | Trust Score | Snippets | Stars |
+------------------------------+---------+-------------+----------+-------+
| /laravel/docs                | Laravel | 9.7         | 13373    | 3149  |
| /laravel/laravel             | Laravel | 9           | 186      | 81529 |
+------------------------------+---------+-------------+----------+-------+
```

It replaces [context7-cli](https://github.com/jeffersongoncalves/context7-cli), the PHP version: same command, same options, same saved API key, no runtime to install.

## Install

**Scoop**

```console
scoop bucket add context7-rust https://github.com/jeffersongoncalves/context7-rust
scoop install context7-rust
```

**winget**

```console
winget install JeffersonGoncalves.Context7Rust
```

**Cargo**

```console
cargo install jeffersongoncalves-context7-rust
```

**Download**: grab the archive for your machine from [Releases](https://github.com/jeffersongoncalves/context7-rust/releases) (`x86_64-pc-windows-msvc` for most PCs, `aarch64-pc-windows-msvc` for ARM) and put `context7.exe` in a folder on your `PATH`. Linux (static musl) and macOS builds are there too.

Coming from context7-cli? Run `composer global remove jeffersongoncalves/context7-cli` first so the two `context7` commands don't clash. Your saved API key keeps working.

## Usage

Every command takes its input as arguments and flags, so a script or an AI agent can drive it without a TTY. `auth:save` is the only exception: without an argument or `--from-env` it asks for the key (`-n` makes it fail instead).

### Authentication

An API key raises your rate limit and is required for `refresh`, `add:*` and `policies:*`. Get one at [context7.com/dashboard](https://context7.com/dashboard).

```console
context7 auth:save ctx7sk-your-api-key   # pass it directly
context7 auth:save                       # or get prompted for it
CONTEXT7_API_KEY=ctx7sk-your-api-key context7 auth:save --from-env   # or read it from the environment
context7 auth:show                       # masked key + config path
context7 auth:forget
```

The key is stored in `~/.context7-cli/config.json` (`HOME`, then `USERPROFILE`), the same file the PHP version used, with `0600` permissions on Linux and macOS. It is sent as an `Authorization: Bearer` header.

### Search for a library

Both the library name and a query (used to rank results by relevance) are required:

```console
context7 search next.js "how to use the app router"
context7 search react "state management" --fast   # skip the slower ranking pass
```

### Fetch documentation

```console
context7 docs /vercel/next.js "how to use useState"
context7 docs /vercel/next.js "how to use useState" --type=json
context7 docs /vercel/next.js "how to use useState" --fast
```

### Usage metrics

```console
context7 metrics /vercel/next.js               # JSON
context7 metrics /vercel/next.js --days=7 --format=txt
```

### Refresh a library's indexed docs (requires an API key)

```console
context7 refresh /vercel/next.js
context7 refresh /vercel/next.js --branch=canary --git-token=ghp_xxx
```

### Submit a new source for indexing (requires an API key)

```console
context7 add:github https://github.com/vercel/next.js
context7 add:github vercel/next.js laravel/framework   # owner/repo works too; several at once
context7 add:github --from=repos.txt --delay=8         # one repo per line, # comments allowed
context7 add:gitlab https://gitlab.com/org/repo
context7 add:bitbucket https://bitbucket.org/org/repo
context7 add:git https://git.example.com/org/repo --private --skip-version-filtering --generate-docs
context7 add:openapi https://api.example.com/openapi.json
context7 add:llmstxt https://example.com/llms.txt
context7 add:website https://example.com/docs --base-url=https://example.com/docs
```

`add:github`, `add:gitlab`, `add:bitbucket` and `add:git` take `--git-token=` for private repositories. When several repositories are sent, `add:github` waits `--delay` seconds (default 8) between them, keeps going when one fails and ends with a summary; the exit code is 1 if any failed.

### Teamspace policies (requires an API key)

```console
context7 policies:show
context7 policies:show --format=json
context7 policies:update '{"sourceTypes":{"websites":{"enabled":false}}}'
context7 policies:update @path/to/policies.json
```

### `self-update`

```console
context7 self-update           # download the latest release and replace context7
context7 self-update --check   # only check
```

If you installed with Scoop, winget or Cargo, update through them instead so they keep track of the version.

Commands can be abbreviated like in Symfony Console (`context7 a:gith`, `context7 auth:sh`).

## Windows notes

- **Git Bash** rewrites a leading `/` in a library ID (`/vercel/next.js`) into a Windows path. If a command fails with `library_not_found`, prefix it with `MSYS_NO_PATHCONV=1`. CMD and PowerShell are not affected.
- **Windows PowerShell 5.1** drops double quotes inside arguments it passes to programs, so inline JSON for `policies:update` arrives broken. Use PowerShell 7.3+ or `@file.json`.

## Configuration

| Variable | |
|----------|--|
| `CONTEXT7_API_BASE_URL` | API base URL (default `https://context7.com/api/v2`) |
| `CONTEXT7_API_KEY` | read by `auth:save --from-env` |
| `NO_COLOR` | turn colours off (`--ansi` / `--no-ansi` force them) |

## Exit codes

| Code | |
|------|--|
| 0 | success (including "no results" / "no documentation found") |
| 1 | no API key, API or network error, invalid input, or a usage error |

## Development

```console
cargo test
cargo clippy --all-targets -- -D warnings
cargo build --release      # target/release/context7(.exe)
```

Releases: bump `version` in `Cargo.toml`, commit, then push a tag with the same version (`git tag 0.2.0 && git push origin 0.2.0`). The workflow builds every target, publishes the release with all archives, and updates the Scoop manifest.

## License

MIT. See [LICENSE.md](LICENSE.md).
