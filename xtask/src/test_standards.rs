//! `cargo xtask test-standards` enforces docs/testing-standard.md over `crates/` and `apps/`.
//! # Rules
//! - Scans for empty tests, bad `#[ignore]`, clock, sleep, network, user folders and unseeded randomness in tests.
//! - An `#[ignore]` needs both a reason and an issue number in the attribute.
//! - The only golden file bless variable is `PCBCRAFT_BLESS`.
//! - Baseline counts in `ci/test-standards-baseline.txt` may only fall for ratcheted rules.
//! - `--bless` rewrites that baseline file.
//! - `--bless` never adds bless-variable exemptions.
//! # Dependencies
//! - docs/testing-standard.md
//! - ci/test-standards-baseline.txt
//! - xtask/src/coverage.rs
//!
//! # Do not
//! - Add a token to the deny list without a line in docs/testing-standard.md.
use crate::coverage::{block_end, test_module_ranges};
use std::collections::BTreeMap;
use std::path::Path;

/// Tokens that make a test depend on the wall clock, the network or the
/// person's real folders.
const DENY: [(&str, &str); 14] = [
    ("Instant::now", "clock"),
    ("SystemTime::now", "clock"),
    ("thread::sleep", "sleep"),
    ("TcpStream::connect", "network"),
    ("reqwest::", "network"),
    ("ureq::", "network"),
    ("dirs::config_dir", "user folder"),
    ("dirs::home_dir", "user folder"),
    ("config_dir()", "user folder"),
    ("env::var(\"HOME\")", "user folder"),
    ("env::var(\"APPDATA\")", "user folder"),
    ("thread_rng", "unseeded random"),
    ("from_entropy", "unseeded random"),
    ("rand::random", "unseeded random"),
];

/// One reported problem.
#[derive(Debug, Clone, PartialEq)]
pub struct Finding {
    pub rule: &'static str,
    pub path: String,
    pub line: u32,
    pub text: String,
}

/// True for files that hold only test code.
pub fn is_test_file(path: &str) -> bool {
    path.contains("/tests/")
        || path.contains("/src/e2e/")
        || path.ends_with("/tests.rs")
        || path.ends_with("_tests.rs")
        || path.starts_with("crates/testkit/")
}

/// The only argument forms of `TcpStream::connect` that are allowed: the host
/// is a loopback constant or literal on the same line, so no other host can be
/// reached.
const LOOPBACK_ARGS: [&str; 6] = [
    "((Ipv4Addr::LOCALHOST,",
    "((Ipv6Addr::LOCALHOST,",
    "((std::net::Ipv4Addr::LOCALHOST,",
    "((std::net::Ipv6Addr::LOCALHOST,",
    "(\"127.0.0.1:",
    "(\"[::1]:",
];

/// The name of the one wait helper a test crate may sleep in.
const WAIT_HELPER: &str = "fn wait_until";

/// The source lines with comments and the contents of string literals removed,
/// so a token in a message is not read as code.
fn code_lines(source: &str) -> Vec<String> {
    // `Some((raw, hashes))` inside a string, which may run over several lines.
    let mut string: Option<(bool, usize)> = None;
    let mut out = Vec::new();
    for line in source.lines() {
        let chars: Vec<char> = line.chars().collect();
        let mut code = String::new();
        let mut c = 0;
        while c < chars.len() {
            if let Some((raw, hashes)) = string {
                if !raw && chars[c] == '\\' {
                    c += 1;
                } else if chars[c] == '"' && (1..=hashes).all(|i| chars.get(c + i) == Some(&'#')) {
                    code.push('"');
                    string = None;
                    c += hashes;
                }
                c += 1;
                continue;
            }
            match chars[c] {
                '/' if chars.get(c + 1) == Some(&'/') => break,
                '"' => {
                    let hashes = chars[..c].iter().rev().take_while(|h| **h == '#').count();
                    let raw = c > hashes && chars[c - hashes - 1] == 'r';
                    string = Some((raw, if raw { hashes } else { 0 }));
                }
                '\'' if chars.get(c + 2) == Some(&'\'') => {
                    c += 3;
                    continue;
                }
                '\'' if chars.get(c + 1) == Some(&'\\') && chars.get(c + 3) == Some(&'\'') => {
                    c += 4;
                    continue;
                }
                _ => {}
            }
            code.push(chars[c]);
            c += 1;
        }
        out.push(code);
    }
    out
}

/// True when every `TcpStream::connect` on the line names a loopback host.
fn loopback_only(line: &str) -> bool {
    let line = line.split_whitespace().collect::<String>();
    line.split("TcpStream::connect").skip(1).all(|rest| {
        LOOPBACK_ARGS.iter().any(|allowed| {
            // A literal must be the whole address: digits and the closing quote.
            rest.strip_prefix(allowed).is_some_and(|after| {
                allowed.ends_with(',')
                    || after
                        .trim_start_matches(|c: char| c.is_ascii_digit())
                        .starts_with('"')
            })
        })
    })
}

/// True when `text` is a call such as `name(25)` or a range such as `0..200`:
/// `prefix` followed by a number literal.
fn has_literal_after(text: &str, prefix: &str) -> bool {
    text.split_once(prefix)
        .is_some_and(|(_, rest)| rest.starts_with(|c: char| c.is_ascii_digit()))
}

/// Line indexes of the sleep inside each bounded `wait_until` in test code, as
/// `(line of the fn, line of the sleep)`. Bounded means one sleep of a literal
/// number of milliseconds, inside a `for` over a literal range, and no `while`
/// or `loop` in the helper.
fn wait_helpers(path: &str, source: &str) -> Vec<(usize, usize)> {
    let lines: Vec<&str> = source.lines().collect();
    let code = code_lines(source);
    let ranges = test_module_ranges(source);
    let mut out = Vec::new();
    for (n, line) in code.iter().enumerate() {
        let number = n as u32 + 1;
        let in_test =
            is_test_file(path) || ranges.iter().any(|(a, b)| number >= *a && number <= *b);
        let named = line
            .split_once(WAIT_HELPER)
            .is_some_and(|(_, rest)| rest.starts_with(['(', '<']));
        if !in_test || !named {
            continue;
        }
        let Some(end) = block_end(&lines, n) else {
            continue;
        };
        let body = &code[n..=end];
        let unbounded = body.iter().any(|l| {
            l.split(|c: char| !c.is_alphanumeric() && c != '_')
                .any(|word| word == "while" || word == "loop")
        });
        let sleeps: Vec<usize> = (n..=end)
            .filter(|k| code[*k].contains("thread::sleep"))
            .collect();
        let [sleep] = sleeps[..] else {
            continue;
        };
        let in_for = (n..sleep).any(|k| {
            code[k].trim_start().starts_with("for ")
                && has_literal_after(&code[k], " in 0..")
                && block_end(&lines, k).is_some_and(|e| sleep < e)
        });
        if !unbounded && in_for && has_literal_after(&code[sleep], "from_millis(") {
            out.push((n, sleep));
        }
    }
    out
}

/// A test crate here is one package's `src` unit tests, or its `tests` folder.
fn test_crate(path: &str) -> String {
    let package: Vec<&str> = path.split('/').take(2).collect();
    let part = if path.contains("/tests/") {
        "tests"
    } else {
        "src"
    };
    format!("{}/{part}", package.join("/"))
}

/// A finding for every `wait_until` after the first in one test crate. `files`
/// are `(path, source)` pairs in the order they are reported.
pub fn extra_wait_helpers(files: &[(String, String)]) -> Vec<Finding> {
    let mut first: BTreeMap<String, String> = BTreeMap::new();
    let mut out = Vec::new();
    for (path, source) in files {
        for (n, _) in wait_helpers(path, source) {
            let at = format!("{path}:{}", n + 1);
            match first.get(&test_crate(path)) {
                Some(other) => out.push(Finding {
                    rule: "wait-helper",
                    path: path.clone(),
                    line: n as u32 + 1,
                    text: other.clone(),
                }),
                None => {
                    first.insert(test_crate(path), at);
                }
            }
        }
    }
    out
}

/// Checks one file's text. `path` is relative to the repository root.
///
/// # Rules
/// - `TcpStream::connect` is allowed only when the host is a loopback constant or a `127.0.0.1` or `[::1]` literal on the same line.
/// - `thread::sleep` is allowed only inside one bounded `wait_until` per test crate: a literal `for` range and a single sleep of literal milliseconds.
pub fn scan(path: &str, source: &str) -> Vec<Finding> {
    let lines: Vec<&str> = source.lines().collect();
    let ranges = test_module_ranges(source);
    let in_test = |n: u32| is_test_file(path) || ranges.iter().any(|(a, b)| n >= *a && n <= *b);
    let code = code_lines(source);
    let helper_sleeps: Vec<usize> = wait_helpers(path, source)
        .into_iter()
        .map(|(_, sleep)| sleep)
        .collect();
    let mut out = Vec::new();
    let mut push = |rule: &'static str, n: usize, text: &str| {
        out.push(Finding {
            rule,
            path: path.to_string(),
            line: n as u32 + 1,
            text: text.trim().to_string(),
        });
    };
    for (n, line) in lines.iter().enumerate() {
        let trimmed = line.trim_start();
        if trimmed.starts_with("//") {
            continue;
        }
        if trimmed.contains("env::var") {
            let other = ["BLESS", "GOLDEN", "UPDATE_"]
                .iter()
                .any(|k| trimmed.contains(k));
            if other && !trimmed.contains("\"PCBCRAFT_BLESS\"") {
                push("bless", n, line);
            }
        }
        if trimmed.starts_with("#[ignore") {
            let reason_ok = trimmed.contains("= \"")
                && trimmed
                    .split('#')
                    .skip(2)
                    .any(|rest| rest.starts_with(|c: char| c.is_ascii_digit()));
            if !reason_ok {
                push("ignore", n, line);
            }
        }
        if in_test(n as u32 + 1) {
            let denied = DENY.iter().any(|(token, _)| {
                // A token that holds a string is looked for in the line as written.
                let text = if token.contains('"') {
                    if !code[n].contains("env::var(") {
                        return false;
                    }
                    *line
                } else {
                    code[n].as_str()
                };
                text.contains(token)
                    && !(*token == "TcpStream::connect" && loopback_only(line))
                    && !(*token == "thread::sleep" && helper_sleeps.contains(&n))
            });
            if denied {
                push("environment", n, line);
            }
        }
        if trimmed.starts_with("#[test]") {
            let mut j = n + 1;
            let mut should_panic = false;
            while j < lines.len() && lines[j].trim_start().starts_with("#[") {
                should_panic |= lines[j].contains("should_panic");
                j += 1;
            }
            let Some(end) = block_end(&lines, j) else {
                continue;
            };
            let body = lines[j..=end].join("\n");
            let asserts = body.contains("assert")
                || body.contains(".expect(")
                || body.contains(".unwrap(")
                || body.contains('?')
                || should_panic;
            if !asserts {
                push("no-assert", j, lines[j]);
            }
        }
    }
    out
}

/// Counts findings per `(rule, path)`.
pub fn counts(findings: &[Finding]) -> BTreeMap<(String, String), u32> {
    let mut map = BTreeMap::new();
    for f in findings {
        *map.entry((f.rule.to_string(), f.path.clone())).or_insert(0) += 1;
    }
    map
}

/// Parses the baseline: `rule | path | count` per line, `#` comments allowed.
pub fn parse_baseline(text: &str) -> Result<BTreeMap<(String, String), u32>, String> {
    let mut map = BTreeMap::new();
    for (n, line) in text.lines().enumerate() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let parts: Vec<&str> = line.split('|').map(str::trim).collect();
        let count = parts.get(2).and_then(|c| c.parse::<u32>().ok());
        match (parts.first(), parts.get(1), count) {
            (Some(rule), Some(path), Some(count)) if parts.len() == 3 => {
                map.insert((rule.to_string(), path.to_string()), count);
            }
            _ => return Err(format!("test-standards baseline line {}: `{line}`", n + 1)),
        }
    }
    Ok(map)
}

/// Writes the baseline text for the ratcheted rules.
pub fn baseline_text(findings: &[Finding]) -> String {
    let mut out = String::from(
        "# Existing breaches of docs/testing-standard.md. A count may fall, never rise.\n# rule | file | count\n",
    );
    for ((rule, path), count) in counts(findings) {
        if rule != "bless" && rule != "wait-helper" {
            out.push_str(&format!("{rule} | {path} | {count}\n"));
        }
    }
    out
}

/// Problems that are not covered by the baseline.
pub fn judge(findings: &[Finding], baseline: &BTreeMap<(String, String), u32>) -> Vec<String> {
    let mut problems = Vec::new();
    let now = counts(findings);
    for f in findings.iter().filter(|f| f.rule == "bless") {
        problems.push(format!(
            "{}:{}: reads a golden-file variable other than PCBCRAFT_BLESS: {}",
            f.path, f.line, f.text
        ));
    }
    for f in findings.iter().filter(|f| f.rule == "wait-helper") {
        problems.push(format!(
            "{}:{}: a second wait helper in this test crate; use the one at {}",
            f.path, f.line, f.text
        ));
    }
    for ((rule, path), count) in &now {
        if rule == "bless" || rule == "wait-helper" {
            continue;
        }
        let allowed = baseline
            .get(&(rule.clone(), path.clone()))
            .copied()
            .unwrap_or(0);
        if *count > allowed {
            for f in findings
                .iter()
                .filter(|f| f.rule == rule && &f.path == path)
            {
                problems.push(format!("{}:{}: {rule}: {}", f.path, f.line, f.text));
            }
            problems.push(format!(
                "{path}: {count} `{rule}` findings, the baseline allows {allowed}"
            ));
        }
    }
    problems
}

/// Collects `.rs` files below `dir` as paths relative to `root`.
fn files(root: &Path, dir: &Path, out: &mut Vec<String>) -> Result<(), String> {
    for entry in std::fs::read_dir(dir).map_err(|e| format!("{}: {e}", dir.display()))? {
        let path = entry.map_err(|e| e.to_string())?.path();
        if path.is_dir() {
            if path.file_name().is_some_and(|n| n == "target") {
                continue;
            }
            files(root, &path, out)?;
        } else if path.extension().is_some_and(|e| e == "rs")
            && let Ok(rel) = path.strip_prefix(root)
        {
            out.push(rel.to_string_lossy().replace('\\', "/"));
        }
    }
    Ok(())
}

/// `cargo xtask test-standards [--bless]`.
///
/// # Rules
/// - Every check is text-only.
/// - Loopback `TcpStream::connect` and one bounded `wait_until` per crate are allowed only in [`scan`].
pub fn run(root: &Path, args: &[String]) -> Result<(), String> {
    let mut paths = Vec::new();
    for top in ["crates", "apps"] {
        files(root, &root.join(top), &mut paths)?;
    }
    paths.sort();
    let mut sources = Vec::new();
    for path in &paths {
        let source =
            std::fs::read_to_string(root.join(path)).map_err(|e| format!("{path}: {e}"))?;
        sources.push((path.clone(), source));
    }
    let mut findings: Vec<Finding> = sources.iter().flat_map(|(p, s)| scan(p, s)).collect();
    findings.extend(extra_wait_helpers(&sources));
    let baseline_path = root.join("ci/test-standards-baseline.txt");
    if args.iter().any(|a| a == "--bless") {
        std::fs::write(&baseline_path, baseline_text(&findings)).map_err(|e| e.to_string())?;
        println!("Baseline rewritten: ci/test-standards-baseline.txt");
        return Ok(());
    }
    let baseline = match std::fs::read_to_string(&baseline_path) {
        Ok(text) => parse_baseline(&text)?,
        Err(_) => BTreeMap::new(),
    };
    let problems = judge(&findings, &baseline);
    println!(
        "test-standards: {} files, {} findings, {} over the baseline",
        paths.len(),
        findings.len(),
        problems.len()
    );
    if problems.is_empty() {
        Ok(())
    } else {
        Err(problems.join("\n"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rules(path: &str, source: &str) -> Vec<&'static str> {
        scan(path, source).iter().map(|f| f.rule).collect()
    }

    #[test]
    fn a_test_with_no_assertion_is_reported() {
        let src = "#[test]\nfn runs_only() {\n    let _ = 1 + 1;\n}\n#[test]\nfn checks() {\n    assert_eq!(1, 1);\n}\n#[test]\nfn returns() -> Result<(), String> {\n    Err::<(), String>(String::new())?;\n    Ok(())\n}\n#[test]\n#[should_panic]\nfn panics() {\n    boom();\n}\n";
        let found = scan("crates/a/src/lib.rs", src);
        assert_eq!(found.len(), 1, "{found:?}");
        assert_eq!(found[0].rule, "no-assert");
        assert_eq!(found[0].line, 2);
    }

    #[test]
    fn braces_and_quotes_inside_raw_strings_do_not_end_a_test_early() {
        let src = "#[test]\nfn reads() {\n    let json = r#\"{\"a\":{}}\n    }\"#;\n    assert!(!json.is_empty());\n}\n";
        assert!(scan("crates/a/src/lib.rs", src).is_empty());
    }

    #[test]
    fn ignore_needs_a_reason_and_an_issue_number() {
        let bad = "#[ignore]\n#[ignore = \"needs a display\"]\n";
        assert_eq!(rules("crates/a/src/lib.rs", bad), vec!["ignore", "ignore"]);
        let good = "#[ignore = \"flaky: #517\"]\n";
        assert!(rules("crates/a/src/lib.rs", good).is_empty());
    }

    #[test]
    fn clocks_sleeps_and_real_folders_are_denied_in_test_code_only() {
        let src = "fn real() { let t = Instant::now(); }\n#[cfg(test)]\nmod tests {\n    fn t() { std::thread::sleep(d); }\n}\n";
        let found = scan("crates/a/src/lib.rs", src);
        assert_eq!(found.len(), 1, "{found:?}");
        assert_eq!(found[0].line, 4);
        assert_eq!(
            rules(
                "crates/a/tests/x.rs",
                "fn t() { let h = dirs::home_dir(); }\n"
            ),
            vec!["environment"]
        );
    }

    fn found_in_test_file(body: &str) -> usize {
        scan("crates/a/tests/x.rs", body).len()
    }

    #[test]
    fn a_connection_to_a_loopback_address_is_allowed() {
        for ok in [
            "let s = TcpStream::connect((Ipv4Addr::LOCALHOST, port))?;\n",
            "let s = TcpStream::connect((std::net::Ipv6Addr::LOCALHOST, port))?;\n",
            "let s = TcpStream::connect(\"127.0.0.1:7991\")?;\n",
            "let s = TcpStream::connect(\"[::1]:7991\")?;\n",
        ] {
            assert_eq!(found_in_test_file(ok), 0, "{ok}");
        }
    }

    #[test]
    fn a_connection_that_could_leave_the_machine_is_reported() {
        for bad in [
            "let s = TcpStream::connect(\"example.com:80\")?;\n",
            "let s = TcpStream::connect(\"10.0.0.1:80\")?;\n",
            "let s = TcpStream::connect(\"localhost:80\")?;\n",
            "let s = TcpStream::connect(\"127.0.0.1.example.com:80\")?;\n",
            "let s = TcpStream::connect(\"127.0.0.1:80.example.com:80\")?;\n",
            "let s = TcpStream::connect(address)?;\n",
            "let s = TcpStream::connect((host, 80))?; // 127.0.0.1\n",
            "let s = TcpStream::connect(\n",
            "let a = (TcpStream::connect(\"127.0.0.1:1\"), TcpStream::connect(address));\n",
            "let r = reqwest::get(\"http://127.0.0.1/\");\n",
            "let r = ureq::get(url).call();\n",
            "let h = std::env::var(\"HOME\");\n",
        ] {
            assert_eq!(found_in_test_file(bad), 1, "{bad}");
        }
        assert_eq!(
            found_in_test_file("let m = \"ureq::get and thread::sleep\";\n"),
            0
        );
    }

    const HELPER: &str = "fn wait_until(mut ready: impl FnMut() -> bool) -> bool {\n    for _ in 0..200 {\n        if ready() {\n            return true;\n        }\n        std::thread::sleep(Duration::from_millis(25));\n    }\n    false\n}\n";

    #[test]
    fn the_sleep_in_a_bounded_wait_helper_is_allowed() {
        assert_eq!(found_in_test_file(HELPER), 0);
        let in_module = format!("#[cfg(test)]\nmod tests {{\n{HELPER}}}\n");
        assert!(scan("crates/a/src/lib.rs", &in_module).is_empty());
    }

    #[test]
    fn bare_sleeps_and_unbounded_helpers_are_reported() {
        for bad in [
            "fn t() { std::thread::sleep(d); }\n".to_string(),
            "std::thread::sleep(d); // \"why\"\n".to_string(),
            HELPER.replace("wait_until", "pause"),
            HELPER.replace("wait_until", "wait_until_later"),
            HELPER.replace("for _ in 0..200", "loop"),
            HELPER.replace("for _ in 0..200", "while !ready()"),
            HELPER.replace("0..200", "0.."),
            HELPER.replace("0..200", "0..limit"),
            HELPER.replace("from_millis(25)", "from_secs(30)"),
            HELPER.replace("from_millis(25)", "from_millis(gap)"),
            HELPER.replace("    false\n", "    std::thread::sleep(d);\n    false\n"),
        ] {
            assert!(found_in_test_file(&bad) >= 1, "{bad}");
        }
    }

    #[test]
    fn one_test_crate_has_one_wait_helper() {
        let file = |path: &str| (path.to_string(), HELPER.to_string());
        let two = [file("crates/a/tests/x.rs"), file("crates/a/tests/y.rs")];
        let extra = extra_wait_helpers(&two);
        assert_eq!(extra.len(), 1, "{extra:?}");
        assert_eq!(extra[0].path, "crates/a/tests/y.rs");
        assert_eq!(judge(&extra, &BTreeMap::new()).len(), 1);
        let apart = [
            file("crates/a/tests/x.rs"),
            file("crates/a/src/x_tests.rs"),
            file("crates/b/tests/x.rs"),
        ];
        assert!(extra_wait_helpers(&apart).is_empty());
    }

    #[test]
    fn any_other_golden_variable_is_reported() {
        let src = "let a = std::env::var(\"UPDATE_GOLDEN\");\nlet b = std::env::var_os(\"PCBCRAFT_BLESS\");\nlet c = std::env::var(\"BLESS_GOLDEN\");\n";
        let found = scan("crates/a/src/lib.rs", src);
        assert_eq!(found.iter().map(|f| f.line).collect::<Vec<_>>(), vec![1, 3]);
        assert!(judge(&found, &BTreeMap::new()).len() == 2);
    }

    #[test]
    fn the_baseline_lets_old_findings_stay_but_not_grow() -> Result<(), String> {
        let src = "#[ignore]\n#[ignore]\n";
        let found = scan("crates/a/src/lib.rs", src);
        let text = baseline_text(&found);
        let baseline = parse_baseline(&text)?;
        assert!(judge(&found, &baseline).is_empty());
        let more = scan("crates/a/src/lib.rs", "#[ignore]\n#[ignore]\n#[ignore]\n");
        assert!(!judge(&more, &baseline).is_empty());
        assert!(judge(&scan("crates/a/src/lib.rs", "#[ignore]\n"), &baseline).is_empty());
        Ok(())
    }

    #[test]
    fn a_bad_baseline_line_is_an_error() {
        assert!(parse_baseline("ignore | a.rs").is_err());
        assert!(parse_baseline("# note\n\nignore | a.rs | 2\n").is_ok());
    }
}
