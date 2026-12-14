//! A small server-sent-events parser: feed it bytes as they arrive, get back
//! the `data:` payloads of complete events.

#[derive(Debug, Default)]
pub struct SseParser {
    /// Bytes of an unfinished line. Kept as bytes so a character split
    /// across two network chunks is decoded whole.
    buf: Vec<u8>,
    data: Vec<String>,
}

impl SseParser {
    pub fn new() -> Self {
        Self::default()
    }

    /// Add a chunk; returns the data of every event completed by it.
    pub fn push(&mut self, chunk: &[u8]) -> Vec<String> {
        self.buf.extend_from_slice(chunk);
        let mut out = Vec::new();
        while let Some(pos) = self.buf.iter().position(|b| *b == b'\n') {
            let bytes: Vec<u8> = self.buf.drain(..=pos).collect();
            let line = String::from_utf8_lossy(&bytes);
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
        let rest = String::from_utf8_lossy(&rest);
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
        assert!(p.push(b"data: {\"a\"").is_empty());
        assert_eq!(p.push(b":1}\n\ndata: [DO"), vec!["{\"a\":1}"]);
        assert_eq!(p.push(b"NE]\r\n\r\n"), vec!["[DONE]"]);
        assert_eq!(p.finish(), None);
    }

    #[test]
    fn multiline_data_and_comments() {
        let mut p = SseParser::new();
        let out = p.push(b": keep-alive\nevent: x\ndata: one\ndata: two\n\n");
        assert_eq!(out, vec!["one\ntwo"]);
    }

    #[test]
    fn a_character_split_across_chunks_survives() {
        let mut p = SseParser::new();
        let text = "data: café\n\n".as_bytes();
        let split = text.iter().position(|b| *b == 0xc3).unwrap() + 1;
        assert!(p.push(&text[..split]).is_empty());
        assert_eq!(p.push(&text[split..]), vec!["café"]);
    }

    #[test]
    fn unterminated_last_event() {
        let mut p = SseParser::new();
        assert!(p.push(b"data: tail").is_empty());
        assert_eq!(p.finish().as_deref(), Some("tail"));
    }
}
