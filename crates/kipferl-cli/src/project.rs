use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::os::unix::fs::PermissionsExt;
use std::path::Path;

use ruff_python_ast::Stmt;

use crate::named_error::at;

include!("generated_stubs.rs");

const RESET: &str = "\x1b[0m";
const DIM: &str = "\x1b[2m";
const GREEN: &str = "\x1b[32m";

const PYRIGHT_CONFIG: &str = r#"{
  "include": ["."],
  "exclude": [".kipferl"],
  "stubPath": ".kipferl/stubs",
  "extraPaths": [".kipferl/packages"],
  "reportMissingImports": false,
  "reportMissingModuleSource": false,
  "pythonVersion": "3.12",
  "typeCheckingMode": "basic"
}
"#;

#[derive(Debug, Clone, Copy, Default)]
pub enum Template {
    #[default]
    Cli,
    Api,
    Interactive,
}

impl Template {
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "cli" => Some(Self::Cli),
            "api" => Some(Self::Api),
            "interactive" => Some(Self::Interactive),
            _ => None,
        }
    }

    const fn source(self) -> &'static str {
        match self {
            Self::Cli => include_str!("../templates/starters/cli.py"),
            Self::Api => include_str!("../templates/starters/api.py"),
            Self::Interactive => include_str!("../templates/starters/interactive.py"),
        }
    }

    const fn test(self) -> &'static str {
        match self {
            Self::Cli => include_str!("../templates/starters/test_cli.py"),
            Self::Api => include_str!("../templates/starters/test_api.py"),
            Self::Interactive => include_str!("../templates/starters/test_interactive.py"),
        }
    }

    const fn description(self) -> &'static str {
        match self {
            Self::Cli => "Look around your computer.",
            Self::Api => "Compare GitHub repositories.",
            Self::Interactive => "Answer three questions and get a packing list.",
        }
    }

    const fn examples(self) -> &'static str {
        match self {
            Self::Cli => {
                "kipferl run -- tools git ffmpeg\nkipferl run -- files ~/Downloads --top 5\nkipferl run -- files --help"
            }
            Self::Api => {
                "kipferl run -- astral-sh/ruff psf/black\nkipferl run -- python/cpython --json"
            }
            Self::Interactive => "kipferl run -- --output summer.md",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AiInstructions {
    Agents,
    Claude,
    Copilot,
    All,
}

impl AiInstructions {
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "agents" => Some(Self::Agents),
            "claude" => Some(Self::Claude),
            "copilot" => Some(Self::Copilot),
            "all" => Some(Self::All),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct ProjectOptions {
    pub add_stubs: bool,
    pub template: Template,
    pub project_files: bool,
    pub ai: Option<AiInstructions>,
    pub create_app: bool,
    pub app_name: Option<String>,
}

pub fn sanitize_name(name: &str) -> Result<String, &'static str> {
    if name.is_empty() {
        return Err("project name cannot be empty");
    }
    if name.len() > 240 {
        return Err("project name is too long");
    }
    if name.chars().any(|character| {
        character == '/' || character == '\\' || character == '\0' || character.is_control()
    }) {
        return Err("project name cannot contain path separators or control characters");
    }

    let sanitized: String = name
        .chars()
        .map(|character| match character {
            ' ' | '-' => '_',
            'A'..='Z' => character.to_ascii_lowercase(),
            _ => character,
        })
        .collect();
    if sanitized == "." || sanitized == ".." || sanitized.is_empty() {
        return Err("project name is not valid");
    }
    Ok(sanitized)
}

#[expect(
    clippy::arithmetic_side_effects,
    reason = "The fixed starter workflow creates at most ten logical files/groups, independent of user input length"
)]
pub fn initialize(
    directory: &Path,
    options: &ProjectOptions,
    output: &mut dyn Write,
) -> io::Result<usize> {
    let mut files_created = 0;

    if options.create_app
        && let Some(name) = &options.app_name
    {
        let mut module = sanitize_name(name).map_err(io::Error::other)?;
        if options.project_files && !is_importable(&module) {
            "main".clone_into(&mut module);
        }
        files_created += usize::from(create_app(
            directory,
            name,
            &module,
            options.template,
            output,
        )?);
        if options.project_files {
            files_created +=
                create_project_files(directory, name, &module, options.template, output)?;
        }
    }

    if options.add_stubs {
        let stub_directory = directory.join(".kipferl/stubs");
        fs::create_dir_all(&stub_directory).map_err(at(&stub_directory))?;
        for (name, content) in STUBS {
            let path = stub_directory.join(name);
            fs::write(&path, content).map_err(at(&path))?;
        }
        writeln!(
            output,
            "{GREEN}+{RESET} Created .kipferl/stubs/ ({} stub files)",
            STUBS.len()
        )?;
        files_created += 1;
        files_created += usize::from(write_if_absent(
            &directory.join("pyrightconfig.json"),
            PYRIGHT_CONFIG,
            "pyrightconfig.json",
            output,
        )?);
    }

    if let Some(ai) = options.ai {
        for (kind, path) in [
            (AiInstructions::Agents, "AGENTS.md"),
            (AiInstructions::Claude, "CLAUDE.md"),
            (AiInstructions::Copilot, ".github/copilot-instructions.md"),
        ] {
            if ai != kind && ai != AiInstructions::All {
                continue;
            }
            let file = directory.join(path);
            if let Some(parent) = file.parent() {
                fs::create_dir_all(parent).map_err(at(parent))?;
            }
            files_created += usize::from(write_if_absent(
                &file,
                include_str!("../templates/AGENTS.md"),
                path,
                output,
            )?);
        }
    }

    Ok(files_created)
}

/// Whether the tests of a project can import a module with this name, and get
/// this one instead of a module that comes with Python or Kipferl.
fn is_importable(name: &str) -> bool {
    let known = crate::check::has_module(name);
    let Ok(parsed) = ruff_python_parser::parse_module(&format!("import {name} as app")) else {
        return false;
    };
    let [Stmt::Import(import)] = &*parsed.syntax().body else {
        return false;
    };
    let [alias] = &*import.names else {
        return false;
    };
    // `my.app` would be a module inside a package.
    !known && alias.name.as_str() == name && !name.contains('.')
}

fn create_app(
    directory: &Path,
    name: &str,
    module: &str,
    template: Template,
    output: &mut dyn Write,
) -> io::Result<bool> {
    let filename = format!("{module}.py");
    let path = directory.join(&filename);
    // The name appears inside both a quoted string and a triple-quoted
    // docstring. Escape quotes so every accepted project name stays data.
    let content = template
        .source()
        .replace("__APP_NAME__", &name.replace('"', "\\\""));
    let created = write_if_absent(&path, &content, &filename, output)?;
    if created {
        fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).map_err(at(&path))?;
    }
    Ok(created)
}

#[expect(
    clippy::arithmetic_side_effects,
    reason = "The loop counts successful writes in a fixed four-element array"
)]
fn create_project_files(
    directory: &Path,
    name: &str,
    module: &str,
    template: Template,
    output: &mut dyn Write,
) -> io::Result<usize> {
    let sanitized = sanitize_name(name).map_err(io::Error::other)?;
    let filename = format!("{module}.py");
    let config = serde_json::json!({
        "version": "0.1.0",
        "description": template.description(),
        "entry": filename,
        "output": format!("dist/{sanitized}"),
        "assets": [],
        "tests": ["tests"]
    });
    let config = format!("{}\n", serde_json::to_string_pretty(&config)?);
    let readme = include_str!("../templates/starters/README.md")
        .replace("__WHAT__", template.description())
        .replace("__FILE__", &filename)
        .replace("__EXAMPLES__", template.examples())
        .replace("__OUTPUT__", &sanitized)
        .replace("__APP_NAME__", name);
    let test = template
        .test()
        .replace("__IMPORT__", &format!("import {module} as app"));
    // A test that is called like the program would import itself.
    let test_file = if module == "test_app" {
        "tests/test_main.py"
    } else {
        "tests/test_app.py"
    };
    let tests = directory.join("tests");
    fs::create_dir_all(&tests).map_err(at(&tests))?;
    let mut created = 0;
    for (path, content) in [
        ("kipferl.json", config.as_str()),
        ("README.md", readme.as_str()),
        (test_file, test.as_str()),
        (".gitignore", "dist/\n.kipferl/\n__pycache__/\n"),
    ] {
        created += usize::from(write_if_absent(
            &directory.join(path),
            content,
            path,
            output,
        )?);
    }
    Ok(created)
}

fn write_if_absent(
    path: &Path,
    content: &str,
    display_path: &str,
    output: &mut dyn Write,
) -> io::Result<bool> {
    let mut file = match OpenOptions::new().write(true).create_new(true).open(path) {
        Ok(file) => file,
        Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {
            writeln!(
                output,
                "{DIM}-{RESET} {display_path} already exists (skipped)"
            )?;
            return Ok(false);
        }
        Err(error) => return Err(at(path)(error)),
    };
    file.write_all(content.as_bytes()).map_err(at(path))?;
    writeln!(output, "{GREEN}+{RESET} Created {display_path}")?;
    Ok(true)
}
