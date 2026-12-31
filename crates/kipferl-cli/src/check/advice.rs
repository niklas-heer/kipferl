//! Replacements for things that Kipferl lacks.
//!
//! This is advice, not data about support: an entry is shown only when the
//! conformance data says that the name is missing, and never when the
//! replacement is missing as well.
use super::ignored;
use super::support::{Status, Support};

struct Advice {
    name: &'static str,
    text: &'static str,
    /// What the text recommends.
    uses: &'static [&'static str],
}

const fn advice(name: &'static str, text: &'static str, uses: &'static [&'static str]) -> Advice {
    Advice { name, text, uses }
}

const ADVICE: &[Advice] = &[
    advice(
        "asyncio",
        "Run the steps one after another, or start programs with subprocess.Popen.",
        &["subprocess.Popen"],
    ),
    advice(
        "threading",
        "Run the steps one after another, or start programs with subprocess.Popen.",
        &["subprocess.Popen"],
    ),
    advice(
        "concurrent",
        "Run the steps one after another, or start programs with subprocess.Popen.",
        &["subprocess.Popen"],
    ),
    advice(
        "multiprocessing",
        "Start programs with subprocess.Popen.",
        &["subprocess.Popen"],
    ),
    advice(
        "syntax.AsyncFunctionDef",
        "Use def and call the function directly.",
        &[],
    ),
    advice("syntax.Await", "Call the function directly.", &[]),
    advice(
        "syntax.Nonlocal",
        "Keep the value in an object or a one-item list.",
        &[],
    ),
    advice(
        "syntax.FormattedValue",
        "Write the name yourself: f\"name={name!r}\".",
        &[],
    ),
    advice(
        "builtins.int.keeps-values-over-64-bits",
        "Use a float, or keep the number below 2**63.",
        &[],
    ),
    advice(ignored::FINALIZER, ignored::CLEAN_UP, &[]),
    advice("syntax.MatchMapping", "Use if and dict.get.", &[]),
    advice(
        "syntax.TypeAlias",
        "Assign the type to a name: Alias = int.",
        &[],
    ),
    advice("syntax.TryStar", "Use except.", &[]),
    advice(
        "decimal",
        "Count in the smallest unit with int, for example cents.",
        &[],
    ),
    advice("urllib.request", "Use http.client.", &["http.client"]),
    advice("requests", "Use urllib.request.", &["urllib.request"]),
    advice("requests", "Use http.client.", &["http.client"]),
    advice("httpx", "Use urllib.request.", &["urllib.request"]),
    advice("httpx", "Use http.client.", &["http.client"]),
    advice("aiohttp", "Use http.client.", &["http.client"]),
    advice(
        "click",
        "Use argparse for arguments and Kipferl's tui and input for output and questions.",
        &["argparse", "tui", "input"],
    ),
    advice(
        "typer",
        "Use argparse for arguments and Kipferl's tui and input for output and questions.",
        &["argparse", "tui", "input"],
    ),
    advice(
        "rich",
        "Use Kipferl's tui module, for example tui.table and tui.progress.",
        &["tui.table", "tui.progress"],
    ),
    advice("tqdm", "Use tui.progress.", &["tui.progress"]),
    advice("tabulate", "Use tui.table.", &["tui.table"]),
    advice("prettytable", "Use tui.table.", &["tui.table"]),
    advice("questionary", "Use Kipferl's input module.", &["input"]),
    advice("inquirer", "Use Kipferl's input module.", &["input"]),
    advice(
        "colorama",
        "Use tui.style or the ansi module.",
        &["tui.style", "ansi"],
    ),
    advice("termcolor", "Use tui.style.", &["tui.style"]),
    advice("tomli", "Use tomllib.", &["tomllib"]),
    advice(
        "numpy",
        "Use lists with math and statistics. Compiled packages cannot run in Kipferl.",
        &["math", "statistics"],
    ),
    advice(
        "pandas",
        "Use csv and dictionaries. Compiled packages cannot run in Kipferl.",
        &["csv"],
    ),
    advice(
        "pytest",
        "Write test_*.py files with assert and run kipferl test.",
        &[],
    ),
];

/// Advice for a line that Python 3 rejects. The parser describes the error in
/// general terms, and this mistake is common in old scripts.
pub fn for_invalid(source: &str, offset: usize) -> Option<&'static str> {
    let start = source
        .get(..offset)?
        .rfind('\n')
        .map_or(0, |newline| newline.saturating_add(1));
    let line = source.get(start..)?.lines().next()?.trim_start();
    line.strip_prefix("print ")
        .is_some_and(|rest| !rest.trim_start().starts_with(['(', '=']))
        .then_some("print is a function in Python 3, so it needs parentheses: print(\"text\").")
}

/// Advice for a name, or for the module it belongs to.
pub fn suggest(name: &str, support: &Support) -> Option<String> {
    let usable = |advice: &&Advice| {
        advice.uses.iter().all(|used| {
            support
                .get(used)
                .is_some_and(|entry| entry.status != Status::Missing)
        })
    };
    let covers = |advice: &&Advice| {
        name.strip_prefix(advice.name)
            .is_some_and(|rest| rest.is_empty() || rest.starts_with('.'))
    };
    let known = ADVICE.iter().filter(covers).find(usable);
    known.map(|advice| advice.text.to_owned()).or_else(|| {
        let root = name.split('.').next()?;
        // Anything else outside the data is a package from elsewhere.
        (name != "syntax" && support.get(root).is_none() && root != "syntax")
            .then(|| format!("If it is a pure Python package, try: kipferl add {root}"))
    })
}
