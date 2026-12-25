//! Contract checks for the Tauri command payload convention.
//!
//! Every command that takes user arguments must name that argument `payload`,
//! because the UI bridge always invokes commands as `{ payload: ... }`.

/// Scan source text for `#[tauri::command]` signatures. Handles multi-line
/// signatures and nested parentheses in parameter types, but is a text scan,
/// not a Rust parser: it assumes one `fn` directly after each command
/// attribute and no `#[tauri::command]` text inside comments or strings.
fn command_user_args(source: &str) -> Vec<(String, Vec<(String, String)>)> {
    let mut out = Vec::new();
    let mut rest = source;
    while let Some(pos) = rest.find("#[tauri::command]") {
        rest = &rest[pos + "#[tauri::command]".len()..];
        let Some(fn_pos) = rest.find("fn ") else { break };
        rest = &rest[fn_pos + 3..];
        let Some(paren_rel) = rest.find('(') else { break };
        let name: String = rest[..paren_rel].trim().to_string();
        let args_text = &rest[paren_rel + 1..];
        let mut depth = 1usize;
        let mut end = None;
        for (i, c) in args_text.char_indices() {
            match c {
                '(' => depth += 1,
                ')' => {
                    depth -= 1;
                    if depth == 0 {
                        end = Some(i);
                        break;
                    }
                }
                _ => {}
            }
        }
        let Some(end) = end else { break };
        let args = &args_text[..end];
        rest = &args_text[end + 1..];

        let mut params = Vec::new();
        let mut angle = 0usize;
        let mut paren = 0usize;
        let mut start = 0usize;
        let mut push = |chunk: &str| {
            let trimmed = chunk.trim();
            if let Some((name, ty)) = trimmed.split_once(':') {
                params.push((name.trim().to_string(), ty.trim().to_string()));
            }
        };
        for (i, c) in args.char_indices() {
            match c {
                '<' => angle += 1,
                '>' => angle = angle.saturating_sub(1),
                '(' => paren += 1,
                ')' => paren = paren.saturating_sub(1),
                ',' if angle == 0 && paren == 0 => {
                    push(&args[start..i]);
                    start = i + 1;
                }
                _ => {}
            }
        }
        push(&args[start..]);
        out.push((name, params));
    }
    out
}

#[test]
fn commands_with_user_args_name_them_payload() {
    let sources = [
        ("lib.rs", include_str!("lib.rs")),
        ("updater.rs", include_str!("updater.rs")),
        ("models.rs", include_str!("models.rs")),
        ("stt.rs", include_str!("stt.rs")),
        ("cloud/mod.rs", include_str!("cloud/mod.rs")),
        ("tutorial.rs", include_str!("tutorial.rs")),
    ];
    let mut checked = 0usize;
    let mut violations = Vec::new();
    for (file, source) in sources {
        for (name, params) in command_user_args(source) {
            checked += 1;
            for (param, ty) in params {
                let is_injected = ty.contains("State<")
                    || ty.contains("AppHandle")
                    || ty.contains("Window")
                    || ty.contains("Webview");
                if !is_injected && param != "payload" {
                    violations.push(format!("{file}: {name}({param}: {ty})"));
                }
            }
        }
    }
    assert!(checked > 20, "scanner found only {checked} commands");
    assert!(violations.is_empty(), "non-payload arguments: {violations:#?}");
}

#[test]
fn photo_commands_only_take_injected_handle_state_and_payload() {
    let commands = command_user_args(include_str!("lib.rs"));
    for name in ["save_photo", "share_photo"] {
        let (_, params) = commands
            .iter()
            .find(|(cmd, _)| cmd == name)
            .unwrap_or_else(|| panic!("missing command {name}"));
        assert_eq!(params.len(), 3, "{name} params: {params:?}");
        assert_eq!(params[0].1, "tauri::AppHandle");
        assert!(params[1].1.contains("State<"));
        assert_eq!(params[2], ("payload".to_string(), "PhotoPayload".to_string()));
    }
}

#[test]
fn scanner_rejects_old_install_update_signature() {
    let old = "#[tauri::command]\npub async fn install_update(\n    app: AppHandle,\n    path: String,\n) -> Result<(), String> { Ok(()) }";
    let commands = command_user_args(old);
    assert_eq!(commands.len(), 1);
    assert_eq!(commands[0].0, "install_update");
    assert_eq!(
        commands[0].1,
        vec![
            ("app".to_string(), "AppHandle".to_string()),
            ("path".to_string(), "String".to_string()),
        ]
    );
}
