/// Classify a relative file path into a human-readable language label.
pub fn detect(path: &str) -> &'static str {
    let name = path.rsplit(['/', '\\']).next().unwrap_or(path);
    let lower = name.to_ascii_lowercase();
    match lower.as_str() {
        "dockerfile" | "containerfile" => return "Docker",
        "makefile" | "gnumakefile" => return "Make",
        "cargo.toml" | "cargo.lock" => return "TOML",
        "package.json" | "tsconfig.json" | "jsconfig.json" => return "JSON",
        "cmakelists.txt" => return "CMake",
        ".gitignore" | ".gitattributes" | ".editorconfig" => return "Config",
        _ => {}
    }
    let Some((_, ext)) = lower.rsplit_once('.') else {
        return "Other";
    };
    match ext {
        "rs" => "Rust",
        "ts" | "mts" | "cts" => "TypeScript",
        "tsx" => "TSX",
        "js" | "mjs" | "cjs" => "JavaScript",
        "jsx" => "JSX",
        "py" | "pyi" => "Python",
        "go" => "Go",
        "c" | "h" => "C",
        "cc" | "cpp" | "cxx" | "hh" | "hpp" | "hxx" => "C++",
        "java" => "Java",
        "kt" | "kts" => "Kotlin",
        "swift" => "Swift",
        "rb" => "Ruby",
        "php" => "PHP",
        "cs" => "C#",
        "zig" => "Zig",
        "lua" => "Lua",
        "sh" | "bash" | "zsh" | "fish" => "Shell",
        "ps1" | "psm1" => "PowerShell",
        "sql" => "SQL",
        "html" | "htm" => "HTML",
        "css" | "scss" | "sass" | "less" => "CSS",
        "vue" => "Vue",
        "svelte" => "Svelte",
        "json" | "jsonc" | "json5" => "JSON",
        "toml" => "TOML",
        "yaml" | "yml" => "YAML",
        "xml" | "svg" => "XML",
        "md" | "mdx" | "markdown" => "Markdown",
        "txt" | "rst" => "Text",
        "ini" | "cfg" | "conf" | "env" => "Config",
        "proto" => "Protobuf",
        "graphql" | "gql" => "GraphQL",
        _ => "Other",
    }
}
