//! A small server-sent-events parser: feed it bytes as they arrive, get back
//! the `data:` payloads of complete events.

#[derive(Debug, Default)]
pub struct SseParser {
    buf: String,
    data: Vec<String>,
}

impl SseParser {
    pub fn new() -> Self {
        Self::default()
    }

    /// Add a chunk; returns the data of every event completed by it.
    pub fn push(&mut self, chunk: &str) -> Vec<String> {
        self.buf.push_str(chunk);
        let mut out = Vec::new();
        while let Some(pos) = self.buf.find('\n') {
            let line: String = self.buf.drain(..=pos).collect();
            let line = line.trim_end_matches(['\n', '\r']);
            if line.is_empty() {
                if !self.data.is_empty() {
                    out.push(self.data.join("\n"));
                    self.data.clear();
                }
            } else if let Some(rest) = line.strip_prefix("data:") {
                self.data
                    .push(rest.strip_prefix(' ').unwrap_or(rest).to_string());
            }
            // `event:`, `id:`, `retry:` and `:` comments are ignored.
        }
        out
    }

    /// Whatever is left when the stream ends.
    pub fn finish(&mut self) -> Option<String> {
        let rest = std::mem::take(&mut self.buf);
        let line = rest.trim_end_matches(['\n', '\r']);
        if let Some(d) = line.strip_prefix("data:") {
            self.data.push(d.strip_prefix(' ').unwrap_or(d).to_string());
        }
        (!self.data.is_empty()).then(|| std::mem::take(&mut self.data).join("\n"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splits_events_across_chunks() {
        let mut p = SseParser::new();
        assert!(p.push("data: {\"a\"").is_empty());
        assert_eq!(p.push(":1}\n\ndata: [DO"), vec!["{\"a\":1}"]);
        assert_eq!(p.push("NE]\r\n\r\n"), vec!["[DONE]"]);
        assert_eq!(p.finish(), None);
    }

    #[test]
    fn multiline_data_and_comments() {
        let mut p = SseParser::new();
        let out = p.push(": keep-alive\nevent: x\ndata: one\ndata: two\n\n");
        assert_eq!(out, vec!["one\ntwo"]);
    }

    #[test]
    fn unterminated_last_event() {
        let mut p = SseParser::new();
        assert!(p.push("data: tail").is_empty());
        assert_eq!(p.finish().as_deref(), Some("tail"));
    }
}
