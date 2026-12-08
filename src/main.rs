mod context7;
mod out;

use clap::{CommandFactory, Parser, Subcommand};
use context7::Client;
use out::Out;
use serde_json::{Map, Value};
use std::io::{BufRead, IsTerminal, Write};
use std::process::ExitCode;

const REPO_OWNER: &str = "jeffersongoncalves";
const REPO_NAME: &str = "context7-rust";

/// Search Context7 libraries, fetch up-to-date documentation and manage Context7 resources.
#[derive(Parser)]
#[command(name = "context7", version)]
struct Cli {
    #[command(subcommand)]
    command: Option<Command>,
    /// Do not ask any interactive question
    #[arg(short = 'n', long, global = true)]
    no_interaction: bool,
    /// Force ANSI output
    #[arg(long, global = true, hide = true)]
    ansi: bool,
    /// Disable ANSI output
    #[arg(long, global = true, hide = true)]
    no_ansi: bool,
}

#[derive(Subcommand)]
enum Command {
    /// Fetch up-to-date documentation for a library from Context7
    Docs {
        /// Context7 library ID, e.g. "/vercel/next.js" (see "search")
        library_id: String,
        /// Your question or task, used to select the most relevant snippets
        query: String,
        /// Response type: txt (concatenated docs text) or json (structured snippets)
        #[arg(long = "type", default_value = "txt")]
        kind: String,
        /// Skip the slower, more thorough ranking pass
        #[arg(long)]
        fast: bool,
    },
    /// Show usage metrics for a library on Context7 (requires an API key)
    Metrics {
        /// Context7 library ID, e.g. "/vercel/next.js"
        library_id: String,
        /// Number of days of daily history to return (1-365)
        #[arg(long, default_value = "30")]
        days: String,
        /// Output format: txt or json
        #[arg(long, default_value = "json")]
        format: String,
    },
    /// Trigger a documentation refresh for a library on Context7 (requires an API key)
    Refresh {
        /// Context7 library ID to refresh, e.g. "/vercel/next.js"
        library_id: String,
        /// Branch to refresh (defaults to the indexed branch)
        #[arg(long)]
        branch: Option<String>,
        /// Git access token, for private repositories
        #[arg(long)]
        git_token: Option<String>,
    },
    /// Search Context7 for libraries matching a name
    Search {
        /// Library name to search for, e.g. "react"
        library_name: String,
        /// Your question or task, used to rank results by relevance
        query: String,
        /// Skip the slower, more thorough ranking pass
        #[arg(long)]
        fast: bool,
    },
    /// Update the context7 CLI to the latest version
    SelfUpdate {
        /// Only check for updates without installing
        #[arg(long)]
        check: bool,
    },
    /// Submit a Bitbucket repository to Context7 for indexing (requires an API key)
    #[command(name = "add:bitbucket")]
    AddBitbucket {
        /// Bitbucket repository URL
        repo_url: String,
        /// Git access token, for private repositories
        #[arg(long)]
        git_token: Option<String>,
    },
    /// Submit a repository from any git host to Context7 for indexing (requires an API key)
    #[command(name = "add:git")]
    AddGit {
        /// Repository URL, for any self-hosted or other git host
        repo_url: String,
        /// Git access token, for private repositories
        #[arg(long)]
        git_token: Option<String>,
        /// Mark the repository as private
        #[arg(long)]
        private: bool,
        /// Skip filtering out version-specific documentation pages
        #[arg(long)]
        skip_version_filtering: bool,
        /// Generate documentation from the repository source code
        #[arg(long)]
        generate_docs: bool,
    },
    /// Submit one or more GitHub repositories to Context7 for indexing (requires an API key)
    #[command(name = "add:github")]
    AddGithub {
        /// GitHub repository URL(s) or owner/repo, e.g. "https://github.com/vercel/next.js" or vercel/next.js
        repo_url: Vec<String>,
        /// File with one repository per line (blank lines and # comments are ignored)
        #[arg(long)]
        from: Option<String>,
        /// Seconds to wait between submissions when sending several repositories
        #[arg(long, default_value = "8")]
        delay: String,
        /// Git access token, for private repositories
        #[arg(long)]
        git_token: Option<String>,
    },
    /// Submit a GitLab repository to Context7 for indexing (requires an API key)
    #[command(name = "add:gitlab")]
    AddGitlab {
        /// GitLab repository URL
        repo_url: String,
        /// Git access token, for private repositories
        #[arg(long)]
        git_token: Option<String>,
    },
    /// Submit an llms.txt file to Context7 for indexing (requires an API key)
    #[command(name = "add:llmstxt")]
    AddLlmstxt {
        /// URL of the llms.txt file to index
        llmstxt_url: String,
    },
    /// Submit an OpenAPI spec to Context7 for indexing (requires an API key)
    #[command(name = "add:openapi")]
    AddOpenapi {
        /// URL of the OpenAPI spec to index
        openapi_url: String,
    },
    /// Submit a website to Context7 for indexing (requires an API key)
    #[command(name = "add:website")]
    AddWebsite {
        /// URL of the website to index
        website_url: String,
        /// Restrict crawling to pages under this base URL
        #[arg(long)]
        base_url: Option<String>,
    },
    /// Remove the saved Context7 API key
    #[command(name = "auth:forget")]
    AuthForget,
    /// Save a Context7 API key
    #[command(name = "auth:save")]
    AuthSave {
        /// Context7 API key from https://context7.com/dashboard
        api_key: Option<String>,
        /// Read the key from $CONTEXT7_API_KEY instead of prompting
        #[arg(long)]
        from_env: bool,
    },
    /// Show the saved Context7 API key
    #[command(name = "auth:show")]
    AuthShow,
    /// Show the current teamspace's Context7 library policies (requires an API key)
    #[command(name = "policies:show")]
    PoliciesShow {
        /// Output format: txt or json
        #[arg(long, default_value = "txt")]
        format: String,
    },
    /// Update the current teamspace's Context7 library policies (requires an API key)
    #[command(name = "policies:update")]
    PoliciesUpdate {
        /// Partial policy payload as inline JSON, or "@path/to/file.json"
        json: String,
    },
}

/// A command's outcome: Ok(false) is a handled failure (message already
/// printed), Err is an error message the caller prints (HandlesApiErrors).
type Outcome = Result<bool, String>;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().collect();
    let cli = match Cli::try_parse_from(expand_command(args)) {
        Ok(cli) => cli,
        Err(e) => {
            let _ = e.print();
            // Like Symfony Console: usage errors exit 1, help/version exit 0.
            return ExitCode::from(u8::from(e.use_stderr()));
        }
    };
    let force_color = match (cli.ansi, cli.no_ansi) {
        (_, true) => Some(false),
        (true, _) => Some(true),
        _ => None,
    };
    let out = Out::new(force_color);
    let Some(command) = cli.command else {
        let _ = Cli::command().print_help();
        return ExitCode::SUCCESS;
    };
    let result = run(&out, command, !cli.no_interaction);
    match result {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::FAILURE,
        Err(e) => {
            out.error(&e);
            ExitCode::FAILURE
        }
    }
}

fn run(out: &Out, command: Command, interactive: bool) -> Outcome {
    match command {
        Command::Docs {
            library_id,
            query,
            kind,
            fast,
        } => docs(out, &library_id, &query, &kind, fast),
        Command::Metrics {
            library_id,
            days,
            format,
        } => metrics(out, &library_id, php_int(&days), &format),
        Command::Refresh {
            library_id,
            branch,
            git_token,
        } => {
            require_auth()?;
            Client::new().post(
                "/api/v1/refresh",
                &body(vec![
                    ("libraryName", Some(library_id.clone().into())),
                    ("branch", branch.map(Value::from)),
                    ("gitToken", git_token.map(Value::from)),
                ]),
            )?;
            out.info(&format!("Refresh requested for {library_id}."));
            Ok(true)
        }
        Command::Search {
            library_name,
            query,
            fast,
        } => search(out, &library_name, &query, fast),
        Command::SelfUpdate { check } => Ok(self_update(out, check)),
        Command::AddBitbucket {
            repo_url,
            git_token,
        } => add_repo(out, "add/repo/bitbucket", repo_url, git_token),
        Command::AddGitlab {
            repo_url,
            git_token,
        } => add_repo(out, "add/repo/gitlab", repo_url, git_token),
        Command::AddGit {
            repo_url,
            git_token,
            private,
            skip_version_filtering,
            generate_docs,
        } => {
            require_auth()?;
            let flag = |on: bool| on.then_some(Value::Bool(true));
            let response = Client::new().post(
                "add/repo/git",
                &body(vec![
                    ("docsRepoUrl", Some(repo_url.into())),
                    ("gitToken", git_token.map(Value::from)),
                    ("private", flag(private)),
                    ("skipVersionFiltering", flag(skip_version_filtering)),
                    ("generateDocs", flag(generate_docs)),
                ]),
            )?;
            submitted(out, &response, "Repository submitted successfully.");
            Ok(true)
        }
        Command::AddGithub {
            repo_url,
            from,
            delay,
            git_token,
        } => add_github(out, repo_url, from, php_int(&delay), git_token),
        Command::AddLlmstxt { llmstxt_url } => {
            require_auth()?;
            let mut data = Map::new();
            data.insert("llmstxtUrl".into(), llmstxt_url.into());
            let response = Client::new().post("add/llmstxt", &Value::Object(data))?;
            submitted(out, &response, "llms.txt submitted successfully.");
            Ok(true)
        }
        Command::AddOpenapi { openapi_url } => {
            require_auth()?;
            let mut data = Map::new();
            data.insert("openApiUrl".into(), openapi_url.into());
            let response = Client::new().post("add/openapi", &Value::Object(data))?;
            submitted(out, &response, "OpenAPI spec submitted successfully.");
            Ok(true)
        }
        Command::AddWebsite {
            website_url,
            base_url,
        } => {
            require_auth()?;
            let response = Client::new().post(
                "add/website",
                &body(vec![
                    ("websiteUrl", Some(website_url.into())),
                    ("websiteBaseUrl", base_url.map(Value::from)),
                ]),
            )?;
            submitted(out, &response, "Website submitted successfully.");
            Ok(true)
        }
        Command::AuthForget => {
            context7::forget_api_key();
            out.info("Context7 API key removed.");
            Ok(true)
        }
        Command::AuthSave { api_key, from_env } => auth_save(out, api_key, from_env, interactive),
        Command::AuthShow => {
            let Some(key) = context7::load_api_key() else {
                out.warn("No Context7 API key saved. Run \"context7 auth:save <api-key>\".");
                return Ok(true);
            };
            out.two_column("API Key", &format!("********{}", last_chars(&key, 4)));
            out.two_column(
                "Config Path",
                &context7::config_path().display().to_string(),
            );
            Ok(true)
        }
        Command::PoliciesShow { format } => policies_show(out, &format),
        Command::PoliciesUpdate { json } => policies_update(out, &json),
    }
}

/// Symfony-style command abbreviations: `context7 a:gith`, `context7 d`, ...
fn expand_command(mut args: Vec<String>) -> Vec<String> {
    let Some(given) = args.get(1).filter(|a| !a.starts_with('-')).cloned() else {
        return args;
    };
    let names: Vec<String> = Cli::command()
        .get_subcommands()
        .map(|c| c.get_name().to_string())
        .collect();
    if names.contains(&given) {
        return args;
    }
    let parts: Vec<String> = given.to_lowercase().split(':').map(String::from).collect();
    let matches: Vec<&String> = names
        .iter()
        .filter(|name| {
            let segments: Vec<&str> = name.split(':').collect();
            segments.len() == parts.len()
                && segments
                    .iter()
                    .zip(&parts)
                    .all(|(s, p)| s.starts_with(p.as_str()))
        })
        .collect();
    if let [only] = matches[..] {
        args[1] = only.clone();
    }
    args
}

fn require_auth() -> Result<(), String> {
    context7::load_api_key()
        .map(|_| ())
        .ok_or_else(|| context7::NOT_AUTHENTICATED.to_string())
}

/// Query pairs without null/empty values (`filteredQuery`).
fn query(pairs: Vec<(&str, Option<String>)>) -> Vec<(&str, String)> {
    pairs
        .into_iter()
        .filter_map(|(k, v)| v.filter(|v| !v.is_empty()).map(|v| (k, v)))
        .collect()
}

/// A JSON body without null/empty values (`filteredQuery`).
fn body(pairs: Vec<(&str, Option<Value>)>) -> Value {
    Value::Object(
        pairs
            .into_iter()
            .filter_map(|(k, v)| {
                v.filter(|v| v.as_str() != Some(""))
                    .map(|v| (k.to_string(), v))
            })
            .collect(),
    )
}

fn bool_str(on: bool) -> Option<String> {
    Some(if on { "true" } else { "false" }.into())
}

fn docs(out: &Out, library_id: &str, query_text: &str, kind: &str, fast: bool) -> Outcome {
    let params = query(vec![
        ("libraryId", Some(library_id.into())),
        ("query", Some(query_text.into())),
        ("type", Some(kind.into())),
        ("fast", bool_str(fast)),
    ]);
    let client = Client::new();
    if kind == "json" {
        println!("{}", php_json_pretty(&client.get("context", &params)?));
        return Ok(true);
    }
    let text = client.get_text("context", &params)?;
    if text
        .trim_matches([' ', '\t', '\n', '\r', '\0', '\x0B'])
        .is_empty()
    {
        out.info("No documentation found.");
        return Ok(true);
    }
    println!("{text}");
    Ok(true)
}

fn metrics(out: &Out, library_id: &str, days: i64, format: &str) -> Outcome {
    let metrics = Client::new().get(
        "libs/metrics",
        &query(vec![
            ("libraryId", Some(library_id.into())),
            ("days", Some(days.to_string())),
        ]),
    )?;
    if format == "txt" {
        for (key, value) in entries(&metrics) {
            if !matches!(value, Value::Null | Value::Array(_) | Value::Object(_)) {
                out.two_column(&key, &text(value));
            }
        }
        return Ok(true);
    }
    println!("{}", php_json_pretty(&metrics));
    Ok(true)
}

fn search(out: &Out, library_name: &str, query_text: &str, fast: bool) -> Outcome {
    let response = Client::new().get(
        "libs/search",
        &query(vec![
            ("libraryName", Some(library_name.into())),
            ("query", Some(query_text.into())),
            ("fast", bool_str(fast)),
        ]),
    )?;
    let rows: Vec<Vec<String>> = get(&response, "results")
        .map(entries)
        .unwrap_or_default()
        .into_iter()
        .map(|(_, library)| {
            ["id", "title", "trustScore", "totalSnippets", "stars"]
                .iter()
                .map(|key| get(library, key).map_or("-".into(), text))
                .collect()
        })
        .collect();
    if rows.is_empty() {
        out.info("No results found.");
        return Ok(true);
    }
    out.table(&["ID", "Title", "Trust Score", "Snippets", "Stars"], &rows);
    Ok(true)
}

/// Report a submission: the API's message (or a default) and the library ID.
fn submitted(out: &Out, response: &Value, default: &str) {
    out.info(&get(response, "message").map_or(default.into(), text));
    if let Some(id) = get(response, "libraryName").filter(|v| !php_empty(v)) {
        out.two_column("Library ID", &text(id));
    }
}

fn add_repo(out: &Out, path: &str, repo_url: String, git_token: Option<String>) -> Outcome {
    require_auth()?;
    let response = post_repo(&Client::new(), path, repo_url, git_token.as_deref())?;
    submitted(out, &response, "Repository submitted successfully.");
    Ok(true)
}

fn post_repo(
    client: &Client,
    path: &str,
    repo_url: String,
    git_token: Option<&str>,
) -> Result<Value, String> {
    client.post(
        path,
        &body(vec![
            ("docsRepoUrl", Some(repo_url.into())),
            ("gitToken", git_token.map(Value::from)),
        ]),
    )
}

/// `owner/repo` made of `[A-Za-z0-9_.-]` on both sides.
fn is_shorthand(input: &str) -> bool {
    let ok = |s: &str| {
        !s.is_empty()
            && s.chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '.' | '-'))
    };
    input.split_once('/').is_some_and(|(a, b)| ok(a) && ok(b))
}

/// Arguments plus the --from file, as full GitHub URLs, without duplicates.
fn repositories(args: Vec<String>, from: Option<&str>) -> Result<Vec<String>, String> {
    let mut entries = args;
    if let Some(from) = from.filter(|f| !f.trim().is_empty()) {
        let content = std::fs::read(from).map_err(|_| format!("File not found: {from}"))?;
        for line in String::from_utf8_lossy(&content).lines() {
            let line = line.split('#').next().unwrap_or_default().trim();
            if !line.is_empty() {
                entries.push(line.to_string());
            }
        }
    }
    let mut repos: Vec<String> = Vec::new();
    for entry in entries {
        let url = if is_shorthand(&entry) {
            format!("https://github.com/{entry}")
        } else {
            entry
        };
        if !repos.contains(&url) {
            repos.push(url);
        }
    }
    Ok(repos)
}

fn add_github(
    out: &Out,
    args: Vec<String>,
    from: Option<String>,
    delay: i64,
    git_token: Option<String>,
) -> Outcome {
    require_auth()?;
    let repos = repositories(args, from.as_deref())?;
    if repos.is_empty() {
        out.error("Pass at least one repository URL or a --from file.");
        return Ok(false);
    }
    let client = Client::new();
    let token = git_token.as_deref();
    if let [repo] = &repos[..] {
        let response = post_repo(&client, "add/repo/github", repo.clone(), token)?;
        submitted(out, &response, "Repository submitted successfully.");
        return Ok(true);
    }

    // Keeps going when one repository fails and reports them at the end.
    let total = repos.len();
    let mut failed = Vec::new();
    for (index, repo) in repos.iter().enumerate() {
        let label = format!("[{}/{total}] {repo}", index + 1);
        match post_repo(&client, "add/repo/github", repo.clone(), token) {
            Ok(response) => {
                let id =
                    get(&response, "libraryName").map_or("<fg=green>submitted</>".into(), text);
                out.two_column(&label, &id);
            }
            Err(e) => {
                out.two_column(&label, &format!("<fg=red>{e}</>"));
                failed.push(repo.clone());
            }
        }
        if index < total - 1 {
            std::thread::sleep(std::time::Duration::from_secs(delay.max(0) as u64));
        }
    }
    println!();
    out.info(&format!(
        "{} submitted, {} failed.",
        total - failed.len(),
        failed.len()
    ));
    if !failed.is_empty() {
        out.bullet_list(&failed);
        return Ok(false);
    }
    Ok(true)
}

/// Ask for the key until one is given; None when stdin is closed.
fn prompt_api_key() -> Option<String> {
    loop {
        let answer = if std::io::stdin().is_terminal() {
            rpassword::prompt_password("  Context7 API key: ").ok()?
        } else {
            print!("  Context7 API key: ");
            let _ = std::io::stdout().flush();
            let mut line = String::new();
            if std::io::stdin().lock().read_line(&mut line).ok()? == 0 {
                return None;
            }
            line
        };
        let answer = answer.trim().to_string();
        if !answer.is_empty() {
            return Some(answer);
        }
        println!("  Required.");
    }
}

fn auth_save(out: &Out, api_key: Option<String>, from_env: bool, interactive: bool) -> Outcome {
    let mut api_key = api_key.filter(|k| php_truthy(k));
    if api_key.is_none() && from_env {
        api_key = std::env::var("CONTEXT7_API_KEY")
            .ok()
            .filter(|k| php_truthy(k));
        if api_key.is_none() {
            out.error("CONTEXT7_API_KEY is not set.");
            return Ok(false);
        }
    }
    let api_key = match api_key {
        Some(key) => key,
        None if interactive => prompt_api_key().ok_or("Required.")?,
        None => return Err("Required.".into()),
    };
    let path = context7::config_path().display().to_string();
    context7::save_api_key(&api_key).map_err(|e| format!("Could not write {path}: {e}"))?;
    out.info(&format!("Credentials saved to {path}"));
    Ok(true)
}

fn policies_show(out: &Out, format: &str) -> Outcome {
    require_auth()?;
    let policies = Client::new().get("policies", &[])?;
    if format == "json" {
        println!("{}", php_json_pretty(&policies));
        return Ok(true);
    }
    out.two_column(
        "Accessible Libraries",
        &get(&policies, "accessibleLibraryCount").map_or("-".into(), text),
    );
    for (source, settings) in get(&policies, "sourceTypes")
        .map(entries)
        .unwrap_or_default()
    {
        let enabled =
            settings.is_object() && get(settings, "enabled").is_some_and(|v| !php_empty(v));
        out.two_column(&source, if enabled { "enabled" } else { "disabled" });
    }
    let min_stars = get(&policies, "libraryFilters")
        .and_then(|f| get(f, "quality"))
        .and_then(|q| get(q, "repoFilters"))
        .and_then(|r| get(r, "minStars"))
        .filter(|v| !php_empty(v));
    if let Some(min_stars) = min_stars {
        out.two_column("Min Stars", &text(min_stars));
    }
    Ok(true)
}

fn policies_update(out: &Out, input: &str) -> Outcome {
    require_auth()?;
    let raw = match input.strip_prefix('@') {
        Some(path) => match std::fs::read(path) {
            Ok(bytes) => String::from_utf8_lossy(&bytes).into_owned(),
            Err(_) => {
                out.error(&format!("Could not read file: {input}"));
                return Ok(false);
            }
        },
        None => input.to_string(),
    };
    let payload = match serde_json::from_str::<Value>(&raw) {
        Ok(v @ (Value::Object(_) | Value::Array(_))) => php_normalize(&v),
        _ => {
            out.error("Invalid JSON payload.");
            return Ok(false);
        }
    };
    let policies = Client::new().patch("policies", &payload)?;
    println!("{}", php_json_pretty(&policies));
    Ok(true)
}

fn self_update(out: &Out, check: bool) -> bool {
    let current = env!("CARGO_PKG_VERSION");
    out.info(&format!("Current version: <comment>{current}</comment>"));

    let releases = match self_update::backends::github::Update::configure()
        .repo_owner(REPO_OWNER)
        .repo_name(REPO_NAME)
        .bin_name("context7")
        .current_version(current)
        .build()
        .and_then(|u| u.get_latest_release())
    {
        Ok(r) => r,
        Err(e) => {
            out.error(&format!("Failed to fetch latest release from GitHub: {e}"));
            return false;
        }
    };
    let Some(release) = releases.latest() else {
        out.error("Invalid release data from GitHub.");
        return false;
    };
    let latest = release.version().trim_start_matches('v').to_string();

    if !self_update::version::bump_is_greater(current, &latest).unwrap_or(false) {
        out.info("You are already using the latest version.");
        return true;
    }
    out.info(&format!(
        "A new version is available: <comment>{latest}</comment>"
    ));
    if check {
        return true;
    }

    let target = self_update::get_target();
    let ext = if cfg!(windows) { "zip" } else { "tar.gz" };
    let asset_name = format!("{REPO_NAME}-{latest}-{target}.{ext}");
    let Some(asset) = release.assets().iter().find(|a| a.name() == asset_name) else {
        out.error(&format!(
            "Release asset {asset_name} not found in the latest release."
        ));
        return false;
    };

    let result = (|| -> Result<(), String> {
        let tmp = std::env::temp_dir().join(format!("context7_{}", std::process::id()));
        std::fs::create_dir_all(&tmp).map_err(|e| e.to_string())?;
        let archive = tmp.join(&asset_name);
        out.task("Downloading update", || {
            let mut file = std::fs::File::create(&archive).map_err(|e| e.to_string())?;
            self_update::Download::from_url(asset.download_url())
                .request_header("Accept", "application/octet-stream")
                .download_to(&mut file)
                .map_err(|e| format!("Failed to download the update: {e}"))
        })?;
        let bin = format!("context7{}", std::env::consts::EXE_SUFFIX);
        let replaced = out.task("Replacing binary", || {
            self_update::Extract::from_source(&archive)
                .extract_file(&tmp, &bin)
                .map_err(|e| format!("Failed to extract the update: {e}"))?;
            self_replace::self_replace(tmp.join(&bin))
                .map_err(|e| format!("Failed to replace the binary: {e}"))
        });
        let _ = std::fs::remove_dir_all(&tmp);
        replaced
    })();

    if let Err(e) = result {
        out.error(&e);
        return false;
    }
    println!();
    out.info(&format!(
        "Successfully updated to <comment>{latest}</comment>."
    ));
    true
}

/// PHP's `(int)` cast: leading integer, or 0.
fn php_int(s: &str) -> i64 {
    let s = s.trim_start();
    let end = s
        .char_indices()
        .find(|&(i, c)| !(c.is_ascii_digit() || (i == 0 && (c == '-' || c == '+'))))
        .map_or(s.len(), |(i, _)| i);
    s[..end].parse().unwrap_or(0)
}

/// PHP truthiness of a string (`! $value`): "" and "0" are falsy.
fn php_truthy(s: &str) -> bool {
    !matches!(s, "" | "0")
}

/// PHP's `empty()` on a decoded JSON value.
fn php_empty(v: &Value) -> bool {
    match v {
        Value::Null => true,
        Value::Bool(b) => !b,
        Value::Number(n) => n.as_f64() == Some(0.0),
        Value::String(s) => !php_truthy(s),
        Value::Array(a) => a.is_empty(),
        Value::Object(o) => o.is_empty(),
    }
}

/// `$value['key'] ?? null`: missing and null are the same thing.
fn get<'a>(value: &'a Value, key: &str) -> Option<&'a Value> {
    value.get(key).filter(|v| !v.is_null())
}

/// `foreach ((array) $value as $key => $item)`.
fn entries(value: &Value) -> Vec<(String, &Value)> {
    match value {
        Value::Object(m) => m.iter().map(|(k, v)| (k.clone(), v)).collect(),
        Value::Array(a) => a
            .iter()
            .enumerate()
            .map(|(i, v)| (i.to_string(), v))
            .collect(),
        Value::Null => vec![],
        other => vec![("0".into(), other)],
    }
}

/// A scalar the way PHP's `(string)` cast prints it.
pub fn text(value: &Value) -> String {
    match value {
        Value::String(s) => s.clone(),
        Value::Bool(true) => "1".into(),
        Value::Bool(false) | Value::Null => String::new(),
        Value::Number(n) => match n.as_f64() {
            Some(f) if n.is_f64() && f.fract() == 0.0 && f.abs() < 1e15 => (f as i64).to_string(),
            _ => n.to_string(),
        },
        Value::Array(_) | Value::Object(_) => "Array".into(),
    }
}

/// The last `n` characters (`substr($s, -n)`).
fn last_chars(s: &str, n: usize) -> String {
    let count = s.chars().count();
    s.chars().skip(count.saturating_sub(n)).collect()
}

/// What PHP's json_decode/json_encode round trip does to a map: an empty one
/// or one keyed 0..n becomes a list.
fn php_normalize(value: &Value) -> Value {
    match value {
        Value::Object(m) => {
            let is_list = m.keys().enumerate().all(|(i, k)| *k == i.to_string());
            if is_list {
                Value::Array(m.values().map(php_normalize).collect())
            } else {
                Value::Object(
                    m.iter()
                        .map(|(k, v)| (k.clone(), php_normalize(v)))
                        .collect(),
                )
            }
        }
        Value::Array(a) => Value::Array(a.iter().map(php_normalize).collect()),
        other => other.clone(),
    }
}

/// `json_encode($v, JSON_PRETTY_PRINT | JSON_UNESCAPED_SLASHES)`: 4-space
/// indent, non-ASCII as `\uXXXX`.
pub fn php_json_pretty(value: &Value) -> String {
    use serde::Serialize;
    let mut buf = Vec::new();
    let formatter = serde_json::ser::PrettyFormatter::with_indent(b"    ");
    let mut ser = serde_json::Serializer::with_formatter(&mut buf, formatter);
    php_normalize(value)
        .serialize(&mut ser)
        .expect("JSON values always serialize");
    // Non-ASCII only ever appears inside strings, so escaping it here is safe.
    let mut s = String::with_capacity(buf.len());
    for c in String::from_utf8(buf)
        .expect("serde_json writes UTF-8")
        .chars()
    {
        if c.is_ascii() {
            s.push(c);
        } else {
            let mut units = [0u16; 2];
            for u in c.encode_utf16(&mut units) {
                s.push_str(&format!("\\u{u:04x}"));
            }
        }
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn expands_owner_repo_shorthand_and_dedupes() {
        let file = std::env::temp_dir().join(format!("context7-repos-{}.txt", std::process::id()));
        std::fs::write(
            &file,
            "# kits\r\nacme/one\n\nacme/two  # second\nhttps://github.com/acme/three\nacme/one\n",
        )
        .unwrap();
        let repos = repositories(vec!["acme/zero".into()], file.to_str()).unwrap();
        let _ = std::fs::remove_file(&file);
        assert_eq!(
            repos,
            [
                "https://github.com/acme/zero",
                "https://github.com/acme/one",
                "https://github.com/acme/two",
                "https://github.com/acme/three",
            ]
        );
        assert_eq!(
            repositories(vec![], Some("missing.txt")).unwrap_err(),
            "File not found: missing.txt"
        );
    }

    #[test]
    fn encodes_json_like_php() {
        let v =
            json!({"url": "https://a/b", "name": "Café", "empty": {}, "list": {"0": 1, "1": 2}});
        assert_eq!(
            php_json_pretty(&v),
            "{\n    \"url\": \"https://a/b\",\n    \"name\": \"Caf\\u00e9\",\n    \"empty\": [],\n    \"list\": [\n        1,\n        2\n    ]\n}"
        );
    }

    #[test]
    fn php_casts() {
        assert_eq!(php_int("7"), 7);
        assert_eq!(php_int("abc"), 0);
        assert_eq!(text(&json!(9.8)), "9.8");
        assert_eq!(text(&json!(true)), "1");
        assert!(php_empty(&json!("0")));
        assert!(!php_empty(&json!("/a/b")));
        assert_eq!(last_chars("ctx7sk-abcd1234", 4), "1234");
        assert_eq!(last_chars("ab", 4), "ab");
    }
}
