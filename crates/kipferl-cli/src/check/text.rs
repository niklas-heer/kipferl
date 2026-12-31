//! The report as text for people. Everything else is in `--json`.
use std::collections::{BTreeMap, BTreeSet};
use std::io::{self, Write};

use super::analysis::{Kind, Verdict};
use super::{BOLD, DIM, GREEN, Located, RED, RESET, Report, YELLOW};
use crate::layout;

/// How many names or lines a sentence lists before it says "and more".
const NAMED: usize = 3;
const LINES: usize = 10;

/// Differences that have the same cause.
struct Group<'a> {
    first: &'a Located,
    about: &'a str,
    /// An ordinary program can meet it, so its question is always shown.
    is_common: bool,
    names: BTreeSet<&'a str>,
    /// Every place after the first one, as file and line.
    more: Vec<(&'a str, usize)>,
}

/// `all` lists what the summary otherwise only counts.
pub fn write(report: &Report, all: bool, stdout: &mut dyn Write) -> io::Result<()> {
    let mut problems = Vec::new();
    let mut differences = Vec::new();
    let mut rare = Vec::new();
    let mut guarded = Vec::new();
    for finding in &report.findings {
        if finding.guarded {
            guarded.push(finding);
        } else if finding.rare {
            rare.push(finding);
        } else if finding.status == Verdict::Different {
            differences.push(finding);
        } else {
            problems.push(finding);
        }
    }
    let differences = grouped(&differences);
    let rare = grouped(&rare);
    write_problems(&problems, stdout)?;
    let places = if all { usize::MAX } else { LINES };
    write_differences(
        "Known differences from Python:",
        &differences,
        places,
        stdout,
    )?;
    if all {
        write_differences(
            "Differences that depend on what the source does not show:",
            &rare,
            places,
            stdout,
        )?;
        write_guarded(&guarded, stdout)?;
        write_untested(&report.untested, stdout)?;
    }
    write_result(report, stdout)?;
    write_counts(report, differences.len(), stdout)?;
    if !all {
        write_hidden(report, &rare, &guarded, stdout)?;
    }
    Ok(())
}

fn write_problems(problems: &[&Located], stdout: &mut dyn Write) -> io::Result<()> {
    // The same gap often occurs many times, so show it once with all lines.
    let mut groups: Vec<(&Located, Vec<usize>)> = Vec::new();
    let mut index = BTreeMap::new();
    for finding in problems {
        let key = (
            &finding.file,
            finding.status,
            &finding.name,
            &finding.reason,
        );
        let position = *index.entry(key).or_insert(groups.len());
        match groups.get_mut(position) {
            Some((_, lines)) => lines.push(finding.line),
            None => groups.push((finding, Vec::new())),
        }
    }
    for (finding, more) in groups {
        write_problem(finding, &more, stdout)?;
    }
    if !problems.is_empty() {
        writeln!(stdout)?;
    }
    Ok(())
}

fn write_problem(finding: &Located, more: &[usize], stdout: &mut dyn Write) -> io::Result<()> {
    let (color, label) = match finding.status {
        Verdict::Invalid => (RED, "invalid"),
        Verdict::Unsupported => (RED, "unsupported"),
        Verdict::Different => (YELLOW, "different"),
        Verdict::Unknown => (YELLOW, "unknown"),
    };
    layout::line(
        stdout,
        &format!(
            "{BOLD}{}:{}:{}{RESET} {color}{label}{RESET} ",
            finding.file, finding.line, finding.column
        ),
        4,
        &finding.reason,
    )?;
    if let Some(source) = &finding.source {
        // Tabs take one column here, so the mark stays below its text.
        let source = source.replace('\t', " ");
        let before = finding.column.saturating_sub(1);
        writeln!(stdout, "    {source}")?;
        writeln!(stdout, "    {}{RED}^{RESET}", " ".repeat(before))?;
    }
    if let Some(suggestion) = &finding.suggestion {
        layout::line(stdout, "    ", 4, suggestion)?;
    }
    if !more.is_empty() {
        let lines: Vec<_> = more.iter().take(LINES).map(ToString::to_string).collect();
        let rest = if more.len() > LINES { " and more" } else { "" };
        layout::line(
            stdout,
            &format!("    {DIM}"),
            4,
            &format!("Also on line {}{rest}{RESET}", lines.join(", ")),
        )?;
    }
    if finding.status == Verdict::Invalid {
        layout::line(
            stdout,
            &format!("    {DIM}"),
            4,
            &format!("Python stops here, so the rest of the file was not checked.{RESET}"),
        )?;
    }
    Ok(())
}

/// One entry for each cause, in the order of the first use.
fn grouped<'a>(findings: &[&'a Located]) -> Vec<Group<'a>> {
    let mut groups: Vec<Group<'a>> = Vec::new();
    for finding in findings {
        let about = finding.about.as_deref().unwrap_or(&finding.reason);
        let name = finding.name.trim_start_matches("builtins.");
        let known = groups.iter_mut().find(|group| {
            group.about == about
                && group.first.condition == finding.condition
                && (finding.about.is_some() || group.first.name == finding.name)
        });
        if let Some(group) = known {
            group.names.insert(name);
            group.is_common |= finding.common;
            let place = (finding.file.as_str(), finding.line);
            if place != (group.first.file.as_str(), group.first.line)
                && !group.more.contains(&place)
            {
                group.more.push(place);
            }
        } else {
            groups.push(Group {
                first: finding,
                about,
                is_common: finding.common,
                names: BTreeSet::from([name]),
                more: Vec::new(),
            });
        }
    }
    groups
}

fn write_differences(
    title: &str,
    groups: &[Group<'_>],
    places: usize,
    stdout: &mut dyn Write,
) -> io::Result<()> {
    if groups.is_empty() {
        return Ok(());
    }
    writeln!(stdout, "{BOLD}{title}{RESET}")?;
    for group in groups {
        let names = if group.first.about.is_some() {
            format!("{}: ", listed(&group.names, usize::MAX))
        } else {
            String::new()
        };
        let when = group
            .first
            .condition
            .as_ref()
            .map(|when| format!(" This matters only when {when}."))
            .unwrap_or_default();
        layout::line(
            stdout,
            &format!("  {DIM}{}:{}{RESET} ", group.first.file, group.first.line),
            4,
            &format!("{names}{}.{when}", group.about.trim_end_matches('.')),
        )?;
        if !group.more.is_empty() {
            layout::line(
                stdout,
                &format!("    {DIM}"),
                4,
                &format!(
                    "{}{RESET}",
                    listed_places(&group.first.file, &group.more, places)
                ),
            )?;
        }
    }
    writeln!(stdout)
}

/// "Also on line 7" in the same file, or "Also in a.py:3, 7, b.py:2".
fn listed_places(first: &str, places: &[(&str, usize)], limit: usize) -> String {
    let is_one_file = places.iter().all(|(file, _)| *file == first);
    let mut text = if is_one_file {
        "Also on line "
    } else {
        "Also in "
    }
    .to_owned();
    let mut last = None;
    for (file, line) in places.iter().take(limit) {
        if last.is_some() {
            text.push_str(", ");
        }
        if !is_one_file && last != Some(file) {
            text.push_str(file);
            text.push(':');
        }
        text.push_str(&line.to_string());
        last = Some(file);
    }
    if places.len() > limit {
        text.push_str(" and more");
    }
    text
}

fn write_guarded(findings: &[&Located], stdout: &mut dyn Write) -> io::Result<()> {
    if findings.is_empty() {
        return Ok(());
    }
    writeln!(stdout, "{BOLD}Handled by the program itself:{RESET}")?;
    let mut seen = BTreeSet::new();
    for finding in findings {
        if seen.insert((&finding.file, &finding.reason)) {
            layout::line(
                stdout,
                &format!("  {DIM}{}:{}{RESET} ", finding.file, finding.line),
                4,
                &finding.reason,
            )?;
        }
    }
    writeln!(stdout)
}

fn write_untested(names: &BTreeSet<String>, stdout: &mut dyn Write) -> io::Result<()> {
    if names.is_empty() {
        return Ok(());
    }
    writeln!(
        stdout,
        "{BOLD}No test compares these with Python yet:{RESET}"
    )?;
    let names = names.iter().map(|name| readable(name)).collect();
    layout::line(stdout, "  ", 2, &listed(&names, usize::MAX))?;
    writeln!(stdout)
}

fn write_result(report: &Report, stdout: &mut dyn Write) -> io::Result<()> {
    let summary = &report.summary;
    let files = plural(report.files.len(), "file", "files");
    if summary.invalid == 0 && summary.unsupported == 0 {
        return layout::line(
            stdout,
            &format!("{GREEN}✓{RESET} "),
            2,
            &format!("{files}: nothing unsupported found"),
        );
    }
    let mut parts = Vec::new();
    if summary.invalid > 0 {
        parts.push(format!("{} not valid Python 3.12", summary.invalid));
    }
    if summary.unsupported > 0 {
        parts.push(format!("{} unsupported", summary.unsupported));
    }
    layout::line(
        stdout,
        &format!("{RED}✗{RESET} "),
        2,
        &format!("{files}: {}", parts.join(", ")),
    )
}

/// Count what the lines above the result explain.
fn write_counts(report: &Report, differences: usize, stdout: &mut dyn Write) -> io::Result<()> {
    if differences > 0 {
        layout::line(
            stdout,
            "  ",
            2,
            &format!(
                "{} from Python listed above",
                plural(differences, "known difference", "known differences")
            ),
        )?;
    }
    if report.summary.unknown > 0 {
        layout::line(
            stdout,
            "  ",
            2,
            &format!(
                "{} not be decided from the source",
                plural(report.summary.unknown, "use could", "uses could")
            ),
        )?;
    }
    if report.python.is_none() {
        layout::line(
            stdout,
            &format!("  {YELLOW}"),
            2,
            &format!(
                "This build has no conformance data, so only syntax and Kipferl's own modules were checked.{RESET}"
            ),
        )?;
    }
    Ok(())
}

/// Say what is not shown, and how to see it.
fn write_hidden(
    report: &Report,
    rare: &[Group<'_>],
    guarded: &[&Located],
    stdout: &mut dyn Write,
) -> io::Result<()> {
    let mut notes = Vec::new();
    let missing: BTreeSet<_> = guarded
        .iter()
        .filter(|finding| finding.status == Verdict::Unsupported && finding.kind != Kind::Syntax)
        .map(|finding| readable(&finding.name))
        .collect();
    if !missing.is_empty() {
        let verb = if missing.len() == 1 { "is" } else { "are" };
        notes.push(format!(
            "{} {verb} not available, but the program handles that itself",
            listed(&missing, NAMED)
        ));
    }
    // An ordinary program can meet these, so their question stands here.
    for group in rare.iter().filter(|group| group.is_common) {
        if let Some(when) = &group.first.condition {
            let verb = if group.names.len() == 1 {
                "differs"
            } else {
                "differ"
            };
            notes.push(format!(
                "{} {verb} from Python if {when}, which the source does not show",
                listed(&group.names, NAMED)
            ));
        }
    }
    let others = rare.iter().filter(|group| !group.is_common).count();
    if others > 0 {
        notes.push(format!(
            "{} on what the source does not show (list with --all)",
            plural(
                others,
                "known difference from Python depends",
                "known differences from Python depend"
            )
        ));
    }
    if !report.untested.is_empty() {
        let names = report.untested.iter().map(|name| readable(name)).collect();
        notes.push(format!(
            "No test compares {} with Python yet{}",
            listed(&names, NAMED),
            if names.len() > NAMED {
                " (list with --all)"
            } else {
                ""
            }
        ));
    }
    for note in notes {
        layout::line(stdout, &format!("  {DIM}"), 2, &format!("{note}{RESET}"))?;
    }
    Ok(())
}

/// How a person would write a name of the report.
fn readable(name: &str) -> &str {
    name.trim_start_matches("builtins.")
}

/// "a, b and c", or "a, b, c and 4 more".
fn listed(names: &BTreeSet<&str>, limit: usize) -> String {
    let shown: Vec<_> = names.iter().take(limit).copied().collect();
    let hidden = names.len().saturating_sub(shown.len());
    if hidden > 0 {
        return format!("{} and {hidden} more", shown.join(", "));
    }
    match shown.split_last() {
        Some((last, rest)) if !rest.is_empty() => format!("{} and {last}", rest.join(", ")),
        _ => shown.concat(),
    }
}

fn plural(count: usize, one: &str, many: &str) -> String {
    format!("{count} {}", if count == 1 { one } else { many })
}
