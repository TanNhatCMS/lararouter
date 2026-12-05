/// Registry provider MVP — DỮ LIỆU, không phải logic port.
/// Nguồn: `decolua/9router@0.5.123` `open-sse/providers/registry/*.js`
/// (đo 2026-12-03). Mỗi entry: id, tên, auth, endpoint, model mặc định.
/// Model list đầy đủ của upstream thay đổi liên tục — registry này chỉ
/// ghim các model MVP, model khác user thêm qua custom models.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AuthType {
    ApiKey,
    OAuth,
    None,
}

#[derive(Debug, Clone)]
pub struct ProviderDef {
    pub id: &'static str,
    pub name: &'static str,
    pub auth: AuthType,
    /// Endpoint chat mặc định (OpenAI-compatible) hoặc native.
    pub base_url: &'static str,
    /// Native format của provider: "openai" | "claude" | "responses" | "gemini" | "kiro".
    pub native_format: &'static str,
    pub models: &'static [&'static str],
    pub default_model: &'static str,
}

pub const PROVIDERS: &[ProviderDef] = &[
    ProviderDef {
        id: "claude",
        name: "Claude Code",
        auth: AuthType::OAuth,
        base_url: "https://api.anthropic.com/v1/messages",
        native_format: "claude",
        models: &[
            "claude-opus-5-5",
            "claude-opus-5",
            "claude-sonnet-5-5",
            "claude-sonnet-5",
            "claude-haiku-5-5",
            "claude-haiku-4-5-20251001",
        ],
        default_model: "claude-sonnet-5",
    },
    ProviderDef {
        id: "codex",
        name: "Codex",
        auth: AuthType::OAuth,
        base_url: "https://chatgpt.com/backend-api/codex/responses",
        native_format: "responses",
        models: &[
            "gpt-6.2-sol",
            "gpt-6.2-astra",
            "gpt-6.1-sol",
            "gpt-6.1-terra",
            "gpt-6-sol",
            "gpt-6-luna",
        ],
        default_model: "gpt-6.2-sol",
    },
    ProviderDef {
        id: "antigravity",
        name: "Antigravity",
        auth: AuthType::OAuth,
        base_url: "https://daily-cloudcode-pa.sandbox.googleapis.com/v1internal:generateContent",
        native_format: "gemini",
        models: &[
            "gemini-4-hydrogen-high",
            "gemini-4-hydrogen",
            "gemini-4-carbon-high",
            "gemini-4-carbon",
            "gemini-4-argon-high",
        ],
        default_model: "gemini-4-hydrogen",
    },
    ProviderDef {
        id: "kiro",
        name: "Kiro",
        auth: AuthType::OAuth,
        base_url: "https://runtime.us-east-1.kiro.dev/generateAssistantResponse",
        native_format: "kiro",
        models: &[
            "claude-opus-5.5",
            "claude-opus-5",
            "claude-sonnet-5.5",
            "claude-sonnet-4.5",
            "claude-haiku-4.5",
            "deepseek-3.2",
            "glm-5",
            "MiniMax-M2.5",
            "qwen3-coder-next",
        ],
        default_model: "claude-sonnet-4.5",
    },
    ProviderDef {
        id: "glm",
        name: "GLM",
        auth: AuthType::ApiKey,
        base_url: "https://api.z.ai/api/coding/paas/v4/chat/completions",
        native_format: "openai",
        models: &[
            "glm-5.3",
            "glm-5.3-flash",
            "glm-5.2",
            "glm-5.1",
            "glm-5-turbo",
            "glm-5",
            "glm-4.7",
        ],
        default_model: "glm-5",
    },
    ProviderDef {
        id: "minimax",
        name: "MiniMax",
        auth: AuthType::ApiKey,
        base_url: "https://api.minimax.io/v1/chat/completions",
        native_format: "openai",
        models: &["MiniMax-M3", "MiniMax-M2.7", "MiniMax-M2.5", "MiniMax-M2.1"],
        default_model: "MiniMax-M2.5",
    },
    ProviderDef {
        id: "deepseek",
        name: "DeepSeek",
        auth: AuthType::ApiKey,
        base_url: "https://api.deepseek.com/chat/completions",
        native_format: "openai",
        models: &[
            "deepseek-v4-pro",
            "deepseek-v4-flash",
            "deepseek-chat",
            "deepseek-reasoner",
        ],
        default_model: "deepseek-chat",
    },
    ProviderDef {
        id: "groq",
        name: "Groq",
        auth: AuthType::ApiKey,
        base_url: "https://api.groq.com/openai/v1/chat/completions",
        native_format: "openai",
        models: &[
            "llama-3.3-70b-versatile",
            "meta-llama/llama-4-maverick-17b-128e-instruct",
            "qwen/qwen3-32b",
            "openai/gpt-oss-120b",
        ],
        default_model: "llama-3.3-70b-versatile",
    },
    ProviderDef {
        id: "ollama",
        name: "Ollama (local)",
        auth: AuthType::None,
        base_url: "http://localhost:11434/api/chat",
        native_format: "openai",
        models: &["qwen3:8b", "llama3.1:8b", "gemma3:4b"],
        default_model: "qwen3:8b",
    },
    // Node OpenAI-compatible tùy chỉnh (quyết định user #5): endpoint
    // lấy từ `baseUrl` trong credentials của connection (vd
    // `http://localhost:8080/v1/chat/completions`). Không có baseUrl thì
    // provider này không gọi được (prepare trả URL rỗng -> lỗi mạng,
    // retryable -> fallback sang target tiếp theo).
    ProviderDef {
        id: "generic",
        name: "OpenAI-compatible (tùy chỉnh)",
        auth: AuthType::ApiKey,
        base_url: "",
        native_format: "openai",
        models: &[],
        default_model: "",
    },
];

pub fn find_provider(id: &str) -> Option<&'static ProviderDef> {
    PROVIDERS.iter().find(|p| p.id == id)
}

/// Tách `"provider/model"` -> `(provider, model)`. Không có prefix thì
/// model thuộc provider mặc định theo format request (OpenAI -> groq
/// không đoán được nên trả `None`).
pub fn split_model_id(model: &str) -> (Option<&str>, &str) {
    match model.split_once('/') {
        Some((provider, rest)) if find_provider(provider).is_some() => (Some(provider), rest),
        _ => (None, model),
    }
}
