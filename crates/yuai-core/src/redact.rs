//! 密钥掩码与日志脱敏：任何进入错误消息、日志或界面的文本都先经过这里。

/// 仅保留前 3 位与后 4 位，其余用圆点代替；短密钥完全隐藏。
pub fn mask_key(secret: &str) -> String {
    let trimmed = secret.trim();
    let chars: Vec<char> = trimmed.chars().collect();
    if chars.len() <= 8 {
        return "••••••".to_string();
    }
    let head: String = chars.iter().take(3).collect();
    let tail: String = chars.iter().skip(chars.len() - 4).collect();
    format!("{head}••••••{tail}")
}

/// 把已知密钥字面量替换为掩码。
pub fn redact_secrets(text: &str, secrets: &[&str]) -> String {
    let mut out = text.to_string();
    for secret in secrets {
        let trimmed = secret.trim();
        if trimmed.len() >= 4 {
            out = out.replace(trimmed, &mask_key(trimmed));
        }
    }
    out
}

/// 兜底：把文本里形似 `sk-...` 或 `Bearer ...` 的片段替换为掩码。
pub fn redact_patterns(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = String::with_capacity(text.len());
    let mut i = 0usize;
    while i < bytes.len() {
        if bytes[i..].starts_with(b"sk-") {
            let mut j = i + 3;
            while j < bytes.len()
                && (bytes[j].is_ascii_alphanumeric() || bytes[j] == b'_' || bytes[j] == b'-')
            {
                j += 1;
            }
            if j - i >= 11 {
                out.push_str("sk-••••••");
                i = j;
                continue;
            }
        }
        if bytes[i..].len() >= 7 && bytes[i..i + 7].eq_ignore_ascii_case(b"Bearer ") {
            let mut j = i + 7;
            while j < bytes.len()
                && !bytes[j].is_ascii_whitespace()
                && bytes[j] != b'"'
                && bytes[j] != b'\''
            {
                j += 1;
            }
            if j - i > 10 {
                out.push_str("Bearer ••••••");
                i = j;
                continue;
            }
        }
        let ch = text[i..].chars().next().unwrap_or(' ');
        out.push(ch);
        i += ch.len_utf8();
    }
    out
}

/// 组合脱敏：先替换已知密钥，再做模式兜底。
pub fn redact(text: &str, secrets: &[&str]) -> String {
    redact_patterns(&redact_secrets(text, secrets))
}

/// 截断过长的服务端错误正文，避免界面被整页 HTML 淹没。
pub fn snippet(text: &str, max_chars: usize) -> String {
    let cleaned: String = text
        .chars()
        .map(|c| {
            if c.is_control() && c != '\n' && c != '\t' {
                ' '
            } else {
                c
            }
        })
        .collect();
    let trimmed = cleaned.trim();
    if trimmed.chars().count() <= max_chars {
        return trimmed.to_string();
    }
    let head: String = trimmed.chars().take(max_chars).collect();
    format!("{head}…")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mask_keeps_edges_only() {
        assert_eq!(mask_key("sk-1234567890abcdef"), "sk-••••••cdef");
        assert_eq!(mask_key("short"), "••••••");
    }

    #[test]
    fn redacts_known_secret_and_patterns() {
        let key = "sk-abcdef1234567890";
        let text = format!("error: invalid key {key}, header Bearer {key}");
        let out = redact(&text, &[key]);
        assert!(!out.contains("abcdef1234567890"));
        assert!(out.contains("sk-••••••"));
    }
}
