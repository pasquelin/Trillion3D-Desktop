//! An input of the tests fed message by message, shared by the programs of the MCP tests.

/// An input of the tests fed message by message: what a client writes, in time.
pub struct ChannelInput {
    messages: std::sync::mpsc::Receiver<Vec<u8>>,
    buffer: Vec<u8>,
    read: usize,
}

impl ChannelInput {
    /// The input of the messages `messages`, ended once their sender is dropped.
    pub fn new(messages: std::sync::mpsc::Receiver<Vec<u8>>) -> Self {
        Self {
            messages,
            buffer: Vec::new(),
            read: 0,
        }
    }
}

impl std::io::Read for ChannelInput {
    fn read(&mut self, out: &mut [u8]) -> std::io::Result<usize> {
        let available = std::io::BufRead::fill_buf(self)?;
        let taken = available.len().min(out.len());
        out[..taken].copy_from_slice(&available[..taken]);
        std::io::BufRead::consume(self, taken);
        Ok(taken)
    }
}

impl std::io::BufRead for ChannelInput {
    fn fill_buf(&mut self) -> std::io::Result<&[u8]> {
        if self.read == self.buffer.len() {
            // The end of the input when the test closes it.
            self.buffer = self.messages.recv().unwrap_or_default();
            self.read = 0;
        }
        Ok(&self.buffer[self.read..])
    }

    fn consume(&mut self, taken: usize) {
        self.read = (self.read + taken).min(self.buffer.len());
    }
}
