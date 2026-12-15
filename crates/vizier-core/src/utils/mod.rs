use regex::Regex;
use std::path::PathBuf;

#[cfg(feature = "channel-discord")]
pub mod discord;
pub mod json_schema;
pub mod markdown;
pub mod ollama;
pub mod rate_limit;
pub mod tar;
#[cfg(feature = "channel-telegram")]
pub mod telegram;

pub fn remove_think_tags(text: &str) -> String {
    let re = Regex::new(r"(.*\n)*</think>\n?").unwrap();
    

    re.replace_all(text, "").trim().to_string()
}

/// Build a filesystem path in a cross-platform way using PathBuf.
///
/// This ensures compatibility on Windows (which uses backslashes) and Unix systems.
///
/// # Example
/// ```
/// # use vizier_core::utils::build_path;
/// let path = build_path("/home/user", &["projects", "vizier"]);
/// // Returns: /home/user/projects/vizier on Unix, \home\user\projects\vizier on Windows
/// ```
pub fn build_path(base: &str, components: &[&str]) -> PathBuf {
    let mut path = PathBuf::from(base);
    for component in components {
        path.push(component);
    }
    path
}

/// Build a glob pattern path in a cross-platform way.
///
/// Glob patterns require forward slashes even on Windows, so this function
/// constructs the path using PathBuf for safety, then converts to string with forward slashes.
///
/// # Example
/// ```
/// # use vizier_core::utils::build_glob_path;
/// let glob_pattern = build_glob_path("/home/user", &["projects", "**", "*.md"]);
/// // Returns: /home/user/projects/**/*.md (with forward slashes on all platforms)
/// ```
pub fn build_glob_path(base: &str, components: &[&str]) -> String {
    let mut path = PathBuf::from(base);
    for component in components {
        path.push(component);
    }

    // Convert to string using forward slashes (required for glob patterns)
    path.to_string_lossy().to_string().replace('\\', "/")
}

/// Get the workspace directory for a specific agent.
///
/// # Example
/// ```
/// # use vizier_core::utils::agent_workspace;
/// let workspace = agent_workspace("/home/user/.vizier", "my_agent");
/// // Returns: /home/user/.vizier/agents/my_agent
/// ```
pub fn agent_workspace(workspace: &str, agent_id: &str) -> PathBuf {
    build_path(workspace, &["agents", agent_id])
}

/// A display name for a [`crate::schema::Requester`]: a person's username or an agent's name,
/// falling back to the stored id. One rule shared by notifications and artifact events.
pub async fn actor_display_name(
    storage: &crate::storage::VizierStorage,
    actor: &crate::schema::Requester,
) -> String {
    use crate::storage::agent::AgentStorage;
    use crate::storage::user::UserStorage;
    match actor {
        crate::schema::Requester::User(id) => storage
            .get_user_by_id(id)
            .await
            .ok()
            .flatten()
            .map(|user| user.username)
            .unwrap_or_else(|| id.clone()),
        crate::schema::Requester::Agent(id) => storage
            .get_agent(id)
            .await
            .ok()
            .flatten()
            .map(|config| config.name)
            .unwrap_or_else(|| id.clone()),
    }
}

pub fn format_thinking(name: &String, args: &serde_json::Value) -> String {
    let title = match &*name.clone() {
        "think" => "is thinking:".to_string(),
        "memory_read" => "memory:".to_string(),
        "memory_write" => "memory:".to_string(),
        "memory_list" => "📚 Listing memories:".to_string(),
        "memory_detail" => "🔎 Memory detail:".to_string(),
        "memory_follow" => "🔗 Following links:".to_string(),
        "memory_graph" => "📊 Knowledge graph:".to_string(),
        "memory_delete" => "🗑️ Deleting memory:".to_string(),
        "list_task" => "📋 Listing tasks:".to_string(),
        "delete_task" => "🗑️ Deleting task:".to_string(),
        "get_task_detail" => "📋 Task detail:".to_string(),
        "update_skill" => "✏️ Updating skill:".to_string(),
        "delete_skill" => "🗑️ Deleting skill:".to_string(),
        "list_skills" => "📚 Listing skills:".to_string(),
        "read_skill_resource" => "📖 Reading skill resource:".to_string(),
        "execute_skill_resource" => "▶️ Executing skill resource:".to_string(),
        "list_session_files" => "📂 Listing session files".to_string(),
        "read_document_file" => "📄 Reading document:".to_string(),
        "get_session_file_path" => "📍 Getting file path:".to_string(),
        "load_path_as_session_file" => "📥 Loading file:".to_string(),
        "send_attachment" => "📎 Sending attachment:".to_string(),
        "send_session_file" => "📎 Sending file:".to_string(),
        "promote_artifact" => "⭐ Promoting artifact:".to_string(),
        "update_artifact" => "✏️ Updating artifact:".to_string(),
        "list_artifacts" => "📚 Listing artifacts".to_string(),
        "delete_artifact" => "🗑️ Deleting artifact:".to_string(),
        "load_artifact_as_session_file" => "📥 Loading artifact:".to_string(),
        "fetch" => "🌐 Fetching:".to_string(),
        "http_client" => format!("🔗 HTTP {}:", args["method"].as_str().unwrap_or("GET")),
        "brave_search_web" | "searxng_search_web" => "🌐 Searching web:".to_string(),
        "brave_search_news" | "searxng_search_news" => "📰 Finding news:".to_string(),
        "shell_exec" => "🖥️ Running shell:".to_string(),
        "metavizier_create_agent" => "🤖 Creating agent:".to_string(),
        "metavizier_list_agents" => "🤖 Listing agents".to_string(),
        "metavizier_get_agent" => "🤖 Reading agent settings:".to_string(),
        "metavizier_update_agent" => "🤖 Changing agent:".to_string(),
        "metavizier_request_deletion" => "🤖 Asking to delete agents:".to_string(),
        "metavizier_confirm_deletion" => "🤖 Deleting agents".to_string(),
        "metavizier_list_integrations" => "🤖 Listing an agent's integrations:".to_string(),
        "metavizier_add_integration" => "🤖 Adding integration:".to_string(),
        "metavizier_update_integration" => "🤖 Changing integration:".to_string(),
        "metavizier_remove_integration" => "🤖 Removing integration:".to_string(),
        "metavizier_connect_global_server" => "🤖 Changing a global MCP connection:".to_string(),
        "metavizier_list_options" => "🤖 Listing agent options:".to_string(),
        "tts_generate" => "🔊 Generating speech:".to_string(),
        "stt_transcribe" => "🎤 Transcribing:".to_string(),
        "image_generate" => "🎨 Generating image:".to_string(),
        "read_image_file" => "🖼️ Reading image:".to_string(),
        "write_dream_journal" => "💤 Writing dream journal:".to_string(),
        "read_dream_journal" => "💤 Reading dream journal:".to_string(),
        "schedule_one_time_task" => "⏰ Scheduling task:".to_string(),
        "schedule_cron_task" => "🔄 Setting up recurring task:".to_string(),
        "consult_agent" => "🤝 Consulting:".to_string(),
        "wait_consultations" => "⏳ Waiting for consultations".to_string(),
        "reply_consultation" => "↩️ Answering a consultation".to_string(),
        "ask_consulting_agent" => "❓ Asking the consulting agent".to_string(),
        "spawn_subagents" => "⚡ Hiring workers".to_string(),
        "wait_subagents" => "⏳ Waiting for workers".to_string(),
        "reply_subagent" => "↩️ Answering a worker".to_string(),
        "ask_main_agent" => "❓ Asking the main agent".to_string(),
        "create_skill" => "🎯 Creating skill:".to_string(),
        "discord_send_message" => "💬 Discord message".to_string(),
        "discord_react_message" => "👍 Discord reaction".to_string(),
        "discord_get_message_by_id" => "📩 Discord message".to_string(),
        "telegram_send_message" => "✈️ Telegram message".to_string(),
        "telegram_react_message" => "👍 Telegram reaction".to_string(),
        "telegram_get_message_by_id" => "📩 Telegram message".to_string(),
        "webui_send_message" => "💬 WebUI message:".to_string(),
        "webui_create_conversation" => "➕ New WebUI conversation:".to_string(),
        "webui_list_topics" => "📋 WebUI topics:".to_string(),
        "list_sessions" => "📋 Conversations:".to_string(),
        "wake_session" => "💬 Waking conversation:".to_string(),
        _ => format!("use {}", name),
    };

    let content = match &*name.clone() {
        "think" => args["thought"]
            .as_str()
            .unwrap()
            .split('\n')
            .map(|line| format!("> {}", line))
            .collect::<Vec<_>>()
            .join("\n"),
        "python_interpreter" => {
            format!("```python\n{}\n```", args["script"].as_str().unwrap())
        }
        "shell_exec" => format!("```bash\n{}\n```", args["commands"].as_str().unwrap()),
        "memory_read" => format!("searching for '{}'", args["query"].as_str().unwrap()),
        "memory_write" => format!("writing '{}'", args["title"].as_str().unwrap()),
        "memory_list" => {
            let limit = args["limit"].as_u64().unwrap_or(50);
            let offset = args["offset"].as_u64().unwrap_or(0);
            format!("showing {} starting at {}", limit, offset)
        }
        "memory_detail" | "memory_delete" => {
            format!("'{}'", args["slug"].as_str().unwrap_or("?"))
        }
        "memory_follow" => {
            let slug = args["slug"].as_str().unwrap_or("?");
            let depth = args["depth"].as_u64().unwrap_or(1);
            format!("'{}' depth: {}", slug, depth)
        }
        "memory_graph" => {
            if let Some(tags) = args["tags"].as_array() {
                if !tags.is_empty() {
                    let tag_strs: Vec<&str> = tags.iter().filter_map(|t| t.as_str()).collect();
                    format!("tags: [{}]", tag_strs.join(", "))
                } else {
                    "all memories".to_string()
                }
            } else {
                "all memories".to_string()
            }
        }
        "list_task" => {
            if let Some(active) = args["is_active"].as_bool() {
                format!("filter: active={}", active)
            } else {
                "all tasks".to_string()
            }
        }
        "delete_task" | "get_task_detail" => {
            format!("'{}'", args["slug"].as_str().unwrap_or("?"))
        }
        "update_skill" => format!("'{}'", args["slug"].as_str().unwrap_or("?")),
        "delete_skill" => format!("'{}'", args["slug"].as_str().unwrap_or("?")),
        "list_skills" => {
            if let Some(kw) = args["keyword"].as_str() {
                format!("keyword: '{}'", kw)
            } else {
                "all skills".to_string()
            }
        }
        "read_skill_resource" => {
            format!(
                "'{}/{}'",
                args["slug"].as_str().unwrap_or("?"),
                args["path"].as_str().unwrap_or("?")
            )
        }
        "execute_skill_resource" => {
            format!(
                "'{}/{}'",
                args["slug"].as_str().unwrap_or("?"),
                args["path"].as_str().unwrap_or("?")
            )
        }
        "read_document_file" | "send_session_file" => {
            format!("'{}'", args["filename"].as_str().unwrap_or("?"))
        }
        "metavizier_create_agent" => format!("'{}'", args["name"].as_str().unwrap_or("?")),
        "metavizier_get_agent" | "metavizier_update_agent" | "metavizier_list_integrations"
        | "metavizier_update_integration" | "metavizier_remove_integration"
        | "metavizier_connect_global_server" => {
            format!("'{}'", args["agent_id"].as_str().unwrap_or("?"))
        }
        "metavizier_add_integration" => format!("'{}'", args["kind"].as_str().unwrap_or("?")),
        "metavizier_request_deletion" => args["agent_ids"]
            .as_array()
            .map(|ids| ids.iter().filter_map(|id| id.as_str()).collect::<Vec<_>>().join(", "))
            .unwrap_or_default(),
        "metavizier_list_options" => format!("'{}'", args["what"].as_str().unwrap_or("?")),
        "delete_artifact" => format!("'{}'", args["name"].as_str().unwrap_or("?")),
        "send_attachment" => {
            format!("'{}'", args["artifact"].as_str().unwrap_or("?"))
        }
        "fetch" => format!("'{}'", args["url"].as_str().unwrap_or("?")),
        "http_client" => format!("'{}'", args["url"].as_str().unwrap_or("?")),
        "brave_search_web" | "brave_search_news" | "searxng_search_web" | "searxng_search_news" => {
            format!("'{}'", args["query"].as_str().unwrap_or("?"))
        }
        "tts_generate" => {
            let text = args["text"].as_str().unwrap_or("");
            if text.len() > 60 {
                format!("'{}...'", &text[..60])
            } else {
                format!("'{}'", text)
            }
        }
        "stt_transcribe" => {
            format!("'{}'", args["filename"].as_str().unwrap_or("?"))
        }
        "image_generate" => {
            let prompt = args["prompt"].as_str().unwrap_or("");
            if prompt.len() > 60 {
                format!("'{}...'", &prompt[..60])
            } else {
                format!("'{}'", prompt)
            }
        }
        "read_image_file" => {
            format!("'{}'", args["filename"].as_str().unwrap_or("?"))
        }
        "write_dream_journal" => {
            format!("'{}'", args["stage"].as_str().unwrap_or("?"))
        }
        "read_dream_journal" => {
            let parts = vec![
                args["stage"].as_str().map(|s| format!("stage: {}", s)),
                args["cycle_id"].as_str().map(|s| format!("cycle: {}", s)),
                args["limit"].as_u64().map(|l| format!("limit: {}", l)),
            ];
            let filters: Vec<String> = parts.into_iter().flatten().collect();
            if filters.is_empty() {
                "recent entries".to_string()
            } else {
                filters.join(", ")
            }
        }
        "schedule_one_time_task" | "schedule_cron_task" => {
            format!("'{}'", args["title"].as_str().unwrap_or("?"))
        }
        "consult_agent" => args["consultations"]
            .as_array()
            .map(|a| {
                a.iter()
                    .filter_map(|c| c["agent"].as_str())
                    .collect::<Vec<_>>()
                    .join(", ")
            })
            .unwrap_or_default(),
        "create_skill" => format!("'{}'", args["name"].as_str().unwrap_or("?")),
        "webui_send_message" => {
            format!("@{}", args["username"].as_str().unwrap_or("?"))
        }
        "webui_list_topics" => {
            format!("@{}", args["username"].as_str().unwrap_or("?"))
        }
        "webui_create_conversation" => {
            format!("@{}", args["username"].as_str().unwrap_or("?"))
        }
        "wake_session" => {
            format!("'{}'", args["instruction"].as_str().unwrap_or("?"))
        }
        _ => format!(
            "```js\n{}\n```",
            serde_json::to_string_pretty(&args).unwrap()
        ),
    };

    if title.ends_with(':') || title.ends_with('.') {
        format!("{} {}", title, content)
    } else {
        format!("{}\n{}", title, content)
    }
}

pub fn get_mime_type(filename: &str) -> String {
    mime_guess::from_path(filename)
        .first_or_text_plain()
        .to_string()
}

/// The prefix of every masked value.
pub const MASK: &str = "••••";

/// `••••` and the value's last four characters, or only the mask for a short value. Shared by
/// integrations and agent secrets so they mask identically.
pub fn mask_secret(secret: &str) -> String {
    let chars: Vec<char> = secret.chars().collect();
    if chars.len() <= 8 {
        return MASK.to_string();
    }
    let last: String = chars[chars.len() - 4..].iter().collect();
    format!("{MASK}{last}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn secrets_are_masked_to_their_last_four() {
        assert_eq!(mask_secret("ghp_1234567890a91c"), "••••a91c");
        assert_eq!(mask_secret("short"), "••••");
        assert_eq!(mask_secret(""), "••••");
        // Exactly eight characters is still short.
        assert_eq!(mask_secret("12345678"), "••••");
        assert_eq!(mask_secret("123456789"), "••••6789");
        // Characters, not bytes: a multi-byte tail is kept whole.
        assert_eq!(mask_secret("abcdefghé漢字"), "••••hé漢字");
    }
}
