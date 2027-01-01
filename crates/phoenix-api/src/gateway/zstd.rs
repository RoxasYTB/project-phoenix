use zstd_safe::{CCtx, DCtx, InBuffer, OutBuffer};

const LARGE_OUTPUT: usize = 1024 * 1024;

pub struct ZstdStream {
    ctx: DCtx<'static>,
    out: Vec<u8>,
}

impl Default for ZstdStream {
    fn default() -> Self {
        Self::new()
    }
}

impl ZstdStream {
    pub fn new() -> Self {
        Self { ctx: DCtx::create(), out: Vec::with_capacity(64 * 1024) }
    }

    pub fn push(&mut self, frame: &[u8]) -> Result<Option<String>, String> {
        self.out.clear();
        let mut input = InBuffer::around(frame);
        loop {
            if self.out.capacity() - self.out.len() < 16 * 1024 {
                self.out.reserve(self.out.capacity().max(64 * 1024));
            }
            let len = self.out.len();
            let mut output = OutBuffer::around_pos(&mut self.out, len);
            self.ctx.decompress_stream(&mut output, &mut input).map_err(|c| zstd_safe::get_error_name(c).to_owned())?;
            let full = output.pos() == output.capacity();
            if input.pos() == frame.len() && !full {
                break;
            }
        }
        if self.out.is_empty() {
            return Ok(None);
        }
        let text = String::from_utf8(self.take_output()).map_err(|e| e.to_string())?;
        Ok(Some(text))
    }

    fn take_output(&mut self) -> Vec<u8> {
        if self.out.capacity() > LARGE_OUTPUT {
            std::mem::replace(&mut self.out, Vec::with_capacity(64 * 1024))
        } else {
            self.out.clone()
        }
    }
}

pub struct ZstdEncoder {
    ctx: CCtx<'static>,
}

impl Default for ZstdEncoder {
    fn default() -> Self {
        Self::new()
    }
}

impl ZstdEncoder {
    pub fn new() -> Self {
        Self { ctx: CCtx::create() }
    }

    pub fn encode(&mut self, data: &[u8]) -> Vec<u8> {
        let mut out: Vec<u8> = Vec::with_capacity(zstd_safe::compress_bound(data.len()) + 64);
        let mut input = InBuffer::around(data);
        loop {
            let len = out.len();
            let mut output = OutBuffer::around_pos(&mut out, len);
            let left = self.ctx.compress_stream2(&mut output, &mut input, zstd_safe::zstd_sys::ZSTD_EndDirective::ZSTD_e_flush).expect("zstd");
            if left == 0 && input.pos() == data.len() {
                break;
            }
            out.reserve(64 * 1024);
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decodes_sequential_messages_with_shared_context() {
        let mut enc = ZstdEncoder::new();
        let mut dec = ZstdStream::new();
        let hello = r#"{"op":10,"d":{"heartbeat_interval":41250}}"#;
        assert_eq!(dec.push(&enc.encode(hello.as_bytes())).unwrap().unwrap(), hello);
        let big = format!(r#"{{"t":"X","d":"{}"}}"#, "abc".repeat(200_000));
        assert_eq!(dec.push(&enc.encode(big.as_bytes())).unwrap().unwrap(), big);
        let again = enc.encode(hello.as_bytes());
        assert!(again.len() < hello.len());
        assert_eq!(dec.push(&again).unwrap().unwrap(), hello);
        assert_eq!(dec.push(&enc.encode(b"{}")).unwrap().unwrap(), "{}");
    }

    #[test]
    fn a_large_message_is_handed_over_without_a_copy() {
        let mut dec = ZstdStream::new();
        dec.out = vec![b'a'; 2 * LARGE_OUTPUT];
        let buffer = dec.out.as_ptr();
        let large = dec.take_output();
        assert_eq!(large.as_ptr(), buffer);
        assert!(dec.out.capacity() <= 64 * 1024);
        dec.out = vec![b'a'; 16];
        let buffer = dec.out.as_ptr();
        let small = dec.take_output();
        assert_ne!(small.as_ptr(), buffer);
    }

    #[test]
    fn garbage_errors() {
        let mut dec = ZstdStream::new();
        assert!(dec.push(&[1, 2, 3, 4, 0, 0, 0xFF, 0xFF]).is_err());
    }
}
