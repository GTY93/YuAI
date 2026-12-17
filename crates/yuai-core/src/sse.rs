//! 按 SSE 事件边界解析字节流：支持跨包 UTF-8、CRLF、多行 data、注释与结尾残留事件。

use crate::error::{AppError, ErrorKind};

const MAX_BUFFER_BYTES: usize = 4 * 1024 * 1024;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SseEvent {
    pub event: Option<String>,
    pub data: String,
}

#[derive(Default)]
pub struct SseParser {
    buf: Vec<u8>,
}

impl SseParser {
    pub fn new() -> Self {
        Self { buf: Vec::new() }
    }

    pub fn buffered_len(&self) -> usize {
        self.buf.len()
    }

    /// 追加一段网络字节，返回其中已经完整的事件。未成界的字节留在缓冲区，等待下一个包。
    pub fn push(&mut self, chunk: &[u8]) -> Result<Vec<SseEvent>, AppError> {
        if chunk.is_empty() {
            return Ok(Vec::new());
        }
        self.buf.extend_from_slice(chunk);
        let mut events = Vec::new();
        while let Some((idx, sep_len)) = find_boundary(&self.buf) {
            let block: Vec<u8> = self.buf[..idx].to_vec();
            self.buf.drain(..idx + sep_len);
            if let Some(event) = parse_block(&block) {
                events.push(event);
            }
        }
        if self.buf.len() > MAX_BUFFER_BYTES {
            return Err(
                AppError::new(ErrorKind::Server, "流式响应格式异常：单条事件超过 4 MB。")
                    .hint("请检查 Base URL 是否指向了正确的 Chat Completions 接口。"),
            );
        }
        Ok(events)
    }

    /// 流结束时调用：把没有以空行结尾的最后一条事件也解析出来。
    pub fn finish(&mut self) -> Vec<SseEvent> {
        if self.buf.is_empty() {
            return Vec::new();
        }
        let block = std::mem::take(&mut self.buf);
        parse_block(&block).into_iter().collect()
    }
}

fn find_boundary(buf: &[u8]) -> Option<(usize, usize)> {
    let len = buf.len();
    let mut i = 0usize;
    while i < len {
        let b = buf[i];
        if b == b'\n' {
            if i + 1 < len && buf[i + 1] == b'\n' {
                return Some((i, 2));
            }
            if i + 3 < len && buf[i + 1] == b'\r' && buf[i + 2] == b'\n' && buf[i + 3] == b'\n' {
                return Some((i, 4));
            }
            if i + 2 < len && buf[i + 1] == b'\r' && buf[i + 2] == b'\n' {
                // "\n\r\n" 等价于两个换行
                return Some((i, 3));
            }
        } else if b == b'\r' {
            if i + 1 < len && buf[i + 1] == b'\r' {
                return Some((i, 2));
            }
            if i + 3 < len && buf[i + 1] == b'\n' && buf[i + 2] == b'\r' && buf[i + 3] == b'\n' {
                return Some((i, 4));
            }
        }
        i += 1;
    }
    None
}

fn parse_block(block: &[u8]) -> Option<SseEvent> {
    if block.is_empty() {
        return None;
    }
    let text = match std::str::from_utf8(block) {
        Ok(text) => text.to_string(),
        Err(_) => String::from_utf8_lossy(block).into_owned(),
    };
    let text = text.trim_start_matches('\u{feff}');
    let mut event_name: Option<String> = None;
    let mut data_lines: Vec<&str> = Vec::new();
    for raw_line in text.split('\n') {
        let line = raw_line.strip_suffix('\r').unwrap_or(raw_line);
        if line.is_empty() || line.starts_with(':') {
            continue;
        }
        let (field, value) = match line.split_once(':') {
            Some((field, value)) => (field, value.strip_prefix(' ').unwrap_or(value)),
            None => (line, ""),
        };
        match field {
            "data" => data_lines.push(value),
            "event" => event_name = Some(value.to_string()),
            _ => {}
        }
    }
    if data_lines.is_empty() {
        return None;
    }
    Some(SseEvent {
        event: event_name,
        data: data_lines.join("\n"),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn data_of(events: &[SseEvent]) -> Vec<&str> {
        events.iter().map(|e| e.data.as_str()).collect()
    }

    #[test]
    fn splits_events_and_handles_done() {
        let mut parser = SseParser::new();
        let events = parser.push(b"data: {\"a\":1}\n\ndata: [DONE]\n\n").unwrap();
        assert_eq!(data_of(&events), vec!["{\"a\":1}", "[DONE]"]);
        assert_eq!(parser.buffered_len(), 0);
    }

    #[test]
    fn handles_crlf_and_multiline_data() {
        let mut parser = SseParser::new();
        let events = parser
            .push(b"event: message\r\ndata: line1\r\ndata: line2\r\n\r\n: keep-alive\r\n\r\n")
            .unwrap();
        assert_eq!(events.len(), 1);
        assert_eq!(events[0].event.as_deref(), Some("message"));
        assert_eq!(events[0].data, "line1\nline2");
    }

    #[test]
    fn waits_for_event_boundary_across_chunks() {
        let mut parser = SseParser::new();
        assert!(parser.push(b"data: {\"x\":").unwrap().is_empty());
        let events = parser.push(b"1}\n\ndata: tail").unwrap();
        assert_eq!(data_of(&events), vec!["{\"x\":1}"]);
        assert_eq!(parser.buffered_len(), b"data: tail".len());
        let rest = parser.finish();
        assert_eq!(data_of(&rest), vec!["tail"]);
    }

    #[test]
    fn reassembles_utf8_split_inside_a_character() {
        let payload = "data: {\"content\":\"你好，宇见\"}\n\n";
        let bytes = payload.as_bytes();
        // 把字节流切成 3 段，其中切点落在中文字符内部
        let cut1 = payload.find("你").unwrap() + 1;
        let cut2 = payload.find("宇").unwrap() + 2;
        let mut parser = SseParser::new();
        let mut events = Vec::new();
        events.extend(parser.push(&bytes[..cut1]).unwrap());
        events.extend(parser.push(&bytes[cut1..cut2]).unwrap());
        events.extend(parser.push(&bytes[cut2..]).unwrap());
        assert_eq!(events.len(), 1);
        assert_eq!(events[0].data, "{\"content\":\"你好，宇见\"}");
    }

    #[test]
    fn tolerates_bom_and_skips_comment_only_blocks() {
        let mut parser = SseParser::new();
        let events = parser
            .push("\u{feff}data: hello\n\n:\n\n".as_bytes())
            .unwrap();
        assert_eq!(data_of(&events), vec!["hello"]);
    }

    #[test]
    fn rejects_oversized_unterminated_event() {
        let mut parser = SseParser::new();
        let big = vec![b'a'; MAX_BUFFER_BYTES + 16];
        assert!(parser.push(&big).is_err());
    }
}
