use clap::Command;

/// Generate shell completion script directly from clap's live command metadata.
pub fn generate(shell: &str, cmd: &Command) -> Option<String> {
    let flags: Vec<(String, String)> = cmd
        .get_arguments()
        .filter_map(|arg| {
            let long = arg.get_long()?;
            let help = arg
                .get_help()
                .map(|h| h.to_string().replace(['\'', '"', '\n'], " "))
                .unwrap_or_default();
            Some((format!("--{long}"), help))
        })
        .collect();

    match shell {
        "bash" => Some(bash(&flags)),
        "zsh" => Some(zsh(&flags)),
        "fish" => Some(fish(&flags)),
        "powershell" => Some(powershell(&flags)),
        "elvish" => Some(elvish(&flags)),
        _ => None,
    }
}

fn bash(flags: &[(String, String)]) -> String {
    let opts = flags
        .iter()
        .map(|(f, _)| f.as_str())
        .collect::<Vec<_>>()
        .join(" ");
    format!(
        "_whatdid() {{\n  local cur=\"${{COMP_WORDS[COMP_CWORD]}}\"\n  if [[ \"$cur\" == -* ]]; then\n    COMPREPLY=( $(compgen -W \"{opts}\" -- \"$cur\") )\n  fi\n}}\ncomplete -F _whatdid whatdid\n"
    )
}

fn zsh(flags: &[(String, String)]) -> String {
    let mut out = String::from("#compdef whatdid\n\n_whatdid() {\n  _arguments \\\n");
    for (flag, help) in flags {
        out.push_str(&format!("    '{flag}[{help}]' \\\n"));
    }
    out.push_str("    '*:command:_command_names -e'\n}\n\n_whatdid \"$@\"\n");
    out
}

fn fish(flags: &[(String, String)]) -> String {
    let mut out = String::new();
    for (flag, help) in flags {
        let name = flag.trim_start_matches('-');
        out.push_str(&format!("complete -c whatdid -l {name} -d '{help}'\n"));
    }
    out
}

fn powershell(flags: &[(String, String)]) -> String {
    let items = flags
        .iter()
        .map(|(f, _)| format!("'{f}'"))
        .collect::<Vec<_>>()
        .join(", ");
    format!(
        "Register-ArgumentCompleter -Native -CommandName whatdid -ScriptBlock {{\n  param($wordToComplete, $commandAst, $cursorPosition)\n  @({items}) | Where-Object {{ $_ -like \"$wordToComplete*\" }} | ForEach-Object {{\n    [System.Management.Automation.CompletionResult]::new($_, $_, 'ParameterName', $_)\n  }}\n}}\n"
    )
}

fn elvish(flags: &[(String, String)]) -> String {
    let mut out =
        String::from("set edit:completion:arg-completer[whatdid] = {|@words|\n  var cands = [\n");
    for (flag, help) in flags {
        out.push_str(&format!(
            "    &to-complete={flag} &display='{flag} {help}'\n"
        ));
    }
    out.push_str("  ]\n  for c $cands { echo $c[to-complete] }\n}\n");
    out
}
