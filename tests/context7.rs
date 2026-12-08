use mockito::{Matcher, Server};
use serde_json::json;
use std::path::{Path, PathBuf};
use std::process::Command;

/// A fresh, empty home dir per test.
fn home(test: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("context7-rust-{test}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn context7_env(
    server: &Server,
    home: &Path,
    args: &[&str],
    env: &[(&str, &str)],
) -> (i32, String) {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_context7"));
    cmd.args(args)
        .env("CONTEXT7_API_BASE_URL", format!("{}/api/v2", server.url()))
        .env("HOME", home)
        .env("COLUMNS", "80")
        .env_remove("CONTEXT7_API_KEY");
    for (k, v) in env {
        cmd.env(k, v);
    }
    let out = cmd.output().unwrap();
    (
        out.status.code().unwrap(),
        String::from_utf8_lossy(&out.stdout).into_owned(),
    )
}

fn context7(server: &Server, home: &Path, args: &[&str]) -> (i32, String) {
    context7_env(server, home, args, &[])
}

fn login(server: &Server, home: &Path) {
    let (code, _) = context7(server, home, &["auth:save", "ctx7sk-abcd1234"]);
    assert_eq!(code, 0);
}

/// `  label ....... value` at COLUMNS=80.
fn line(label: &str, value: &str) -> String {
    let dots = 76 - label.len() - value.len() - 2;
    format!("  {label} {} {value}\n", ".".repeat(dots))
}

#[test]
fn saves_shows_and_forgets_the_api_key() {
    let server = Server::new();
    let home = home("auth");

    let (code, out) = context7(&server, &home, &["auth:show"]);
    assert_eq!(code, 0);
    assert!(
        out.contains("  WARN  No Context7 API key saved. Run \"context7 auth:save <api-key>\"."),
        "{out}"
    );

    let (code, out) = context7(&server, &home, &["auth:save", "ctx7sk-abcd1234"]);
    assert_eq!(code, 0);
    let path = home.join(".context7-cli").join("config.json");
    assert!(
        out.contains(&format!("  INFO  Credentials saved to {}.", path.display())),
        "{out}"
    );
    assert_eq!(
        std::fs::read_to_string(&path).unwrap(),
        "{\n    \"api_key\": \"ctx7sk-abcd1234\"\n}"
    );

    let (code, out) = context7(&server, &home, &["auth:show"]);
    assert_eq!(code, 0);
    assert!(out.contains(&line("API Key", "********1234")), "{out}");
    assert!(!out.contains("abcd1234"), "{out}");

    let (code, out) = context7(&server, &home, &["auth:forget"]);
    assert_eq!(code, 0);
    assert!(out.contains("  INFO  Context7 API key removed."), "{out}");
    assert!(!path.exists());
}

#[test]
fn saves_the_key_from_the_environment() {
    let server = Server::new();
    let home = home("from-env");

    let (code, out) = context7(&server, &home, &["auth:save", "--from-env"]);
    assert_eq!(code, 1);
    assert!(
        out.contains("  ERROR  CONTEXT7_API_KEY is not set."),
        "{out}"
    );

    let (code, _) = context7_env(
        &server,
        &home,
        &["auth:save", "--from-env"],
        &[("CONTEXT7_API_KEY", "ctx7sk-env-key")],
    );
    assert_eq!(code, 0);
    let saved = std::fs::read_to_string(home.join(".context7-cli").join("config.json")).unwrap();
    assert!(saved.contains("ctx7sk-env-key"), "{saved}");

    std::fs::remove_dir_all(home.join(".context7-cli")).unwrap();
    let (code, _) = context7(&server, &home, &["auth:save", "-n"]);
    assert_eq!(code, 1);
}

#[test]
fn searches_libraries_with_the_saved_key() {
    let mut server = Server::new();
    let home = home("search");
    login(&server, &home);
    let mock = server
        .mock("GET", "/api/v2/libs/search")
        .match_header("authorization", "Bearer ctx7sk-abcd1234")
        .match_query(Matcher::AllOf(vec![
            Matcher::UrlEncoded("libraryName".into(), "next.js".into()),
            Matcher::UrlEncoded("query".into(), "app router".into()),
            Matcher::UrlEncoded("fast".into(), "false".into()),
        ]))
        .with_body(
            r#"{"results":[{"id":"/vercel/next.js","title":"Next.js","trustScore":9.8,"totalSnippets":1234,"stars":120000},{"id":"/x/y"}]}"#,
        )
        .create();

    let (code, out) = context7(&server, &home, &["search", "next.js", "app router"]);
    mock.assert();
    assert_eq!(code, 0, "{out}");
    assert!(
        out.contains(
            "+-----------------+---------+-------------+----------+--------+\n\
             | ID              | Title   | Trust Score | Snippets | Stars  |\n\
             +-----------------+---------+-------------+----------+--------+\n\
             | /vercel/next.js | Next.js | 9.8         | 1234     | 120000 |\n\
             | /x/y            | -       | -           | -        | -      |\n"
        ),
        "{out}"
    );
}

#[test]
fn search_reports_no_results_and_passes_fast() {
    let mut server = Server::new();
    server
        .mock("GET", "/api/v2/libs/search")
        .match_query(Matcher::UrlEncoded("fast".into(), "true".into()))
        .with_body(r#"{"results":[]}"#)
        .create();

    let (code, out) = context7(
        &server,
        &home("search-empty"),
        &["search", "react", "state", "--fast"],
    );
    assert_eq!(code, 0);
    assert!(out.contains("  INFO  No results found."), "{out}");
}

#[test]
fn fetches_docs_as_text_or_json() {
    let mut server = Server::new();
    server
        .mock("GET", "/api/v2/context")
        .match_header("accept", "text/plain")
        .match_query(Matcher::AllOf(vec![
            Matcher::UrlEncoded("libraryId".into(), "/vercel/next.js".into()),
            Matcher::UrlEncoded("type".into(), "txt".into()),
        ]))
        .with_body("========\nuseState returns a stateful value.\n")
        .create();
    server
        .mock("GET", "/api/v2/context")
        .match_query(Matcher::UrlEncoded("type".into(), "json".into()))
        .with_body(r#"{"snippets":[{"source":"https://x/y"}]}"#)
        .create();

    let home = home("docs");
    let (code, out) = context7(&server, &home, &["docs", "/vercel/next.js", "useState"]);
    assert_eq!(code, 0);
    assert_eq!(out, "========\nuseState returns a stateful value.\n\n");

    let (code, out) = context7(
        &server,
        &home,
        &["docs", "/vercel/next.js", "useState", "--type=json"],
    );
    assert_eq!(code, 0);
    assert_eq!(
        out,
        "{\n    \"snippets\": [\n        {\n            \"source\": \"https://x/y\"\n        }\n    ]\n}\n"
    );
}

#[test]
fn reports_when_no_documentation_is_found() {
    let mut server = Server::new();
    server
        .mock("GET", "/api/v2/context")
        .match_query(Matcher::Any)
        .with_body(" \n")
        .create();
    let (code, out) = context7(&server, &home("docs-empty"), &["docs", "/a/b", "q"]);
    assert_eq!(code, 0);
    assert!(out.contains("  INFO  No documentation found."), "{out}");
}

#[test]
fn surfaces_api_errors() {
    let mut server = Server::new();
    server
        .mock("GET", "/api/v2/context")
        .match_query(Matcher::Any)
        .with_status(404)
        .with_body(r#"{"error":"library_not_found","message":"Library not found"}"#)
        .create();
    let (code, out) = context7(&server, &home("docs-404"), &["docs", "/a/b", "q"]);
    assert_eq!(code, 1);
    assert!(out.contains("  ERROR  library_not_found."), "{out}");
}

#[test]
fn shows_metrics_as_json_or_details() {
    let mut server = Server::new();
    server
        .mock("GET", "/api/v2/libs/metrics")
        .match_query(Matcher::AllOf(vec![
            Matcher::UrlEncoded("libraryId".into(), "/vercel/next.js".into()),
            Matcher::UrlEncoded("days".into(), "30".into()),
        ]))
        .with_body(r#"{"totalRequests":42,"daily":[{"day":"2026-12-01"}]}"#)
        .create();
    server
        .mock("GET", "/api/v2/libs/metrics")
        .match_query(Matcher::UrlEncoded("days".into(), "7".into()))
        .with_body(r#"{"totalRequests":42,"daily":[]}"#)
        .create();

    let home = home("metrics");
    let (code, out) = context7(&server, &home, &["metrics", "/vercel/next.js"]);
    assert_eq!(code, 0);
    assert!(out.contains("    \"totalRequests\": 42,\n"), "{out}");

    let (code, out) = context7(
        &server,
        &home,
        &["metrics", "/vercel/next.js", "--days=7", "--format=txt"],
    );
    assert_eq!(code, 0);
    assert_eq!(out, line("totalRequests", "42"));
}

#[test]
fn write_commands_require_an_api_key() {
    let server = Server::new();
    let home = home("anon");
    for args in [
        &["refresh", "/a/b"][..],
        &["add:github", "a/b"],
        &["add:gitlab", "https://gitlab.com/a/b"],
        &["add:bitbucket", "https://bitbucket.org/a/b"],
        &["add:git", "https://git.example.com/a/b"],
        &["add:openapi", "https://a/openapi.json"],
        &["add:llmstxt", "https://a/llms.txt"],
        &["add:website", "https://a/docs"],
        &["policies:show"],
        &["policies:update", "{}"],
    ] {
        let (code, out) = context7(&server, &home, args);
        assert_eq!(code, 1, "{args:?}");
        assert!(
            out.contains("  ERROR  No Context7 API key found. Run \"context7 auth:save <api-key>\" first (get one at https://context7.com/dashboard)."),
            "{out}"
        );
    }
}

#[test]
fn refresh_posts_to_the_v1_endpoint() {
    let mut server = Server::new();
    let home = home("refresh");
    login(&server, &home);
    let mock = server
        .mock("POST", "/api/v1/refresh")
        .match_header("content-type", "application/json")
        .match_body(Matcher::Json(
            json!({"libraryName": "/vercel/next.js", "branch": "canary", "gitToken": "gh-token"}),
        ))
        .with_body("{}")
        .create();

    let (code, out) = context7(
        &server,
        &home,
        &[
            "refresh",
            "/vercel/next.js",
            "--branch=canary",
            "--git-token=gh-token",
        ],
    );
    mock.assert();
    assert_eq!(code, 0, "{out}");
    assert!(
        out.contains("  INFO  Refresh requested for /vercel/next.js."),
        "{out}"
    );
}

#[test]
fn submits_sources() {
    let mut server = Server::new();
    let home = home("add");
    login(&server, &home);
    let git = server
        .mock("POST", "/api/v2/add/repo/git")
        .match_body(Matcher::Json(json!({
            "docsRepoUrl": "https://git.example.com/a/b", "gitToken": "t",
            "private": true, "skipVersionFiltering": true, "generateDocs": true
        })))
        .with_body(r#"{"message":"Repository submitted successfully","libraryName":"/a/b"}"#)
        .create();
    let website = server
        .mock("POST", "/api/v2/add/website")
        .match_body(Matcher::Json(json!({"websiteUrl": "https://a/docs"})))
        .with_body("{}")
        .create();
    let openapi = server
        .mock("POST", "/api/v2/add/openapi")
        .match_body(Matcher::Json(json!({"openApiUrl": "https://a/o.json"})))
        .with_body("{}")
        .create();

    let (code, out) = context7(
        &server,
        &home,
        &[
            "add:git",
            "https://git.example.com/a/b",
            "--git-token=t",
            "--private",
            "--skip-version-filtering",
            "--generate-docs",
        ],
    );
    git.assert();
    assert_eq!(code, 0, "{out}");
    assert!(
        out.contains("  INFO  Repository submitted successfully."),
        "{out}"
    );
    assert!(out.contains(&line("Library ID", "/a/b")), "{out}");

    let (code, out) = context7(&server, &home, &["add:website", "https://a/docs"]);
    website.assert();
    assert_eq!(code, 0);
    assert!(
        out.contains("  INFO  Website submitted successfully."),
        "{out}"
    );

    let (code, out) = context7(&server, &home, &["add:openapi", "https://a/o.json"]);
    openapi.assert();
    assert_eq!(code, 0);
    assert!(
        out.contains("  INFO  OpenAPI spec submitted successfully."),
        "{out}"
    );
}

#[test]
fn submits_several_github_repositories_and_reports_failures() {
    let mut server = Server::new();
    let home = home("github");
    login(&server, &home);
    server
        .mock("POST", "/api/v2/add/repo/github")
        .match_body(Matcher::Json(
            json!({"docsRepoUrl": "https://github.com/acme/one"}),
        ))
        .with_status(409)
        .with_body(r#"{"error":"Library already exists"}"#)
        .create();
    server
        .mock("POST", "/api/v2/add/repo/github")
        .match_body(Matcher::Json(
            json!({"docsRepoUrl": "https://github.com/acme/two"}),
        ))
        .with_body(r#"{"libraryName":"/acme/two"}"#)
        .create();

    let (code, out) = context7(
        &server,
        &home,
        &["add:github", "acme/one", "acme/two", "--delay=0"],
    );
    assert_eq!(code, 1, "{out}");
    assert!(
        out.contains(&line(
            "[1/2] https://github.com/acme/one",
            "Library already exists"
        )),
        "{out}"
    );
    assert!(
        out.contains(&line("[2/2] https://github.com/acme/two", "/acme/two")),
        "{out}"
    );
    assert!(out.contains("  INFO  1 submitted, 1 failed."), "{out}");
    assert!(out.contains("  ⇂ https://github.com/acme/one\n"), "{out}");

    let (code, out) = context7(&server, &home, &["add:github"]);
    assert_eq!(code, 1);
    assert!(
        out.contains("  ERROR  Pass at least one repository URL or a --from file."),
        "{out}"
    );

    let (code, out) = context7(&server, &home, &["add:github", "--from=missing.txt"]);
    assert_eq!(code, 1);
    assert!(
        out.contains("  ERROR  File not found: missing.txt."),
        "{out}"
    );
}

#[test]
fn shows_and_updates_policies() {
    let mut server = Server::new();
    let home = home("policies");
    login(&server, &home);
    server
        .mock("GET", "/api/v2/policies")
        .with_body(
            r#"{"accessibleLibraryCount":42,"sourceTypes":{"public_repos":{"enabled":true},"websites":{"enabled":false}},
                "libraryFilters":{"quality":{"repoFilters":{"minStars":100}}}}"#,
        )
        .create();
    let patch = server
        .mock("PATCH", "/api/v2/policies")
        .match_body(Matcher::Json(
            json!({"sourceTypes": {"websites": {"enabled": false}}}),
        ))
        .with_body(r#"{"sourceTypes":{"websites":{"enabled":false}}}"#)
        .create();

    let (code, out) = context7(&server, &home, &["policies:show"]);
    assert_eq!(code, 0, "{out}");
    assert_eq!(
        out,
        [
            line("Accessible Libraries", "42"),
            line("public_repos", "enabled"),
            line("websites", "disabled"),
            line("Min Stars", "100"),
        ]
        .concat()
    );

    let (code, out) = context7(
        &server,
        &home,
        &[
            "policies:update",
            r#"{"sourceTypes":{"websites":{"enabled":false}}}"#,
        ],
    );
    patch.assert();
    assert_eq!(code, 0, "{out}");
    assert!(out.contains("\"enabled\": false"), "{out}");

    let (code, out) = context7(&server, &home, &["policies:update", "not json"]);
    assert_eq!(code, 1);
    assert!(out.contains("  ERROR  Invalid JSON payload."), "{out}");

    let (code, out) = context7(&server, &home, &["policies:update", "@missing.json"]);
    assert_eq!(code, 1);
    assert!(
        out.contains("  ERROR  Could not read file: @missing.json."),
        "{out}"
    );
}

#[test]
fn lists_every_command_and_accepts_abbreviations() {
    let server = Server::new();
    let home = home("help");
    let (code, out) = context7(&server, &home, &["--help"]);
    assert_eq!(code, 0);
    for cmd in [
        "docs",
        "metrics",
        "refresh",
        "search",
        "self-update",
        "add:bitbucket",
        "add:git",
        "add:github",
        "add:gitlab",
        "add:llmstxt",
        "add:openapi",
        "add:website",
        "auth:forget",
        "auth:save",
        "auth:show",
        "policies:show",
        "policies:update",
    ] {
        assert!(out.contains(cmd), "{cmd}: {out}");
    }

    let (code, out) = context7(&server, &home, &["auth:sh"]);
    assert_eq!(code, 0);
    assert!(out.contains("No Context7 API key saved"), "{out}");
}

#[test]
fn missing_argument_exits_1() {
    let server = Server::new();
    let (code, _) = context7(&server, &home("usage"), &["docs"]);
    assert_eq!(code, 1);
}
