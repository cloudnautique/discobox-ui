//! Exec stream frames travel through a websocket byte pipe.

use bytes::{Buf, Bytes, BytesMut};
use std::collections::VecDeque;

const MAX_PAYLOAD: usize = 16 << 20;
const HEADER: usize = 5;

pub const INPUT: u8 = 0;
pub const STDOUT: u8 = 1;
pub const STDERR: u8 = 2;
pub const RESIZE: u8 = 3;
pub const ERROR: u8 = 5;
pub const EXIT: u8 = 6;
pub const READY: u8 = 8;
pub const SESSION: u8 = 9;
pub const SESSION_OK: u8 = 10;
pub const ACTION: u8 = 11;
pub const ACK: u8 = 12;

pub struct Frame {
    pub kind: u8,
    pub payload: Bytes,
}

pub fn encode(kind: u8, payload: &[u8]) -> Bytes {
    assert!(payload.len() <= MAX_PAYLOAD);
    let mut bytes = Vec::with_capacity(HEADER + payload.len());
    bytes.push(kind);
    bytes.extend((payload.len() as u32).to_be_bytes());
    bytes.extend(payload);
    bytes.into()
}

#[derive(Default)]
pub struct Decoder(BytesMut);

impl Decoder {
    pub fn append(&mut self, bytes: &[u8]) {
        self.0.extend_from_slice(bytes);
    }

    pub fn next(&mut self) -> Result<Option<Frame>, &'static str> {
        if self.0.len() < HEADER {
            return Ok(None);
        }
        let len = u32::from_be_bytes(self.0[1..HEADER].try_into().unwrap()) as usize;
        if len > MAX_PAYLOAD {
            return Err("The terminal server sent a frame larger than 16 MiB");
        }
        if self.0.len() < HEADER + len {
            return Ok(None);
        }
        let kind = self.0[0];
        let mut frame = self.0.split_to(HEADER + len);
        frame.advance(HEADER);
        Ok(Some(Frame { kind, payload: frame.freeze() }))
    }
}

/// Positions belong to one logical terminal session. A reconnect uses the same token.
pub struct Resume {
    token: [u8; 32],
    instance: [u8; 16],
    accepted: u64,
    ack: u64,
    pending: VecDeque<(u64, Bytes)>,
    pending_bytes: usize,
}

impl Resume {
    pub fn new() -> Self {
        Self {
            token: rand::random(),
            instance: [0; 16],
            accepted: 0,
            ack: 0,
            pending: VecDeque::new(),
            pending_bytes: 0,
        }
    }

    pub fn hello(&self) -> Bytes {
        let mut payload = [0; 64];
        payload[..8].copy_from_slice(&(self.ack + 1).to_be_bytes());
        payload[8..16].copy_from_slice(&self.accepted.to_be_bytes());
        payload[16..48].copy_from_slice(&self.token);
        payload[48..].copy_from_slice(&self.instance);
        encode(SESSION, &payload)
    }

    pub fn session_ok(&mut self, bytes: &[u8]) -> Result<(), &'static str> {
        if bytes.len() != 24 {
            return Err("Invalid terminal SessionOK length");
        }
        let ack = u64::from_be_bytes(bytes[..8].try_into().unwrap());
        let instance: [u8; 16] = bytes[8..].try_into().unwrap();
        if instance == [0; 16] {
            return Err("Invalid terminal instance");
        }
        if self.instance != [0; 16] && self.instance != instance && ack != self.accepted {
            return Err("The revived terminal did not discard pending input");
        }
        self.ack(ack)?;
        self.instance = instance;
        Ok(())
    }

    pub fn accept(&mut self, bytes: &[u8]) -> Bytes {
        self.accepted += 1;
        let mut payload = Vec::with_capacity(9 + bytes.len());
        payload.extend(self.accepted.to_be_bytes());
        payload.push(INPUT);
        payload.extend(bytes);
        let action = encode(ACTION, &payload);
        self.pending_bytes += action.len();
        self.pending.push_back((self.accepted, action.clone()));
        action
    }

    pub fn can_accept(&self) -> bool {
        self.pending.len() < 256 && self.pending_bytes < (1 << 20)
    }

    pub fn pending(&self) -> Option<(u64, Bytes)> {
        self.pending.front().cloned()
    }

    pub fn position(&self) -> u64 {
        self.ack
    }

    pub fn ack_frame(&mut self, bytes: &[u8]) -> Result<(), &'static str> {
        let position: [u8; 8] = bytes.try_into().map_err(|_| "Invalid terminal Ack length")?;
        self.ack(u64::from_be_bytes(position))
    }

    fn ack(&mut self, position: u64) -> Result<(), &'static str> {
        if position < self.ack || position > self.accepted {
            return Err("The terminal server acknowledged an invalid input position");
        }
        self.ack = position;
        while self.pending.front().is_some_and(|(at, _)| *at <= position) {
            self.pending_bytes -= self.pending.pop_front().unwrap().1.len();
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn joins_partial_frames_and_splits_coalesced_frames() {
        let first = encode(STDOUT, b"abcdef");
        let second = encode(ACK, &1u64.to_be_bytes());
        let mut decoder = Decoder::default();
        decoder.append(&first[..3]);
        assert!(decoder.next().unwrap().is_none());
        decoder.append(&first[3..8]);
        assert!(decoder.next().unwrap().is_none());
        decoder.append(&[&first[8..], &second].concat());
        assert_eq!(decoder.next().unwrap().unwrap().payload, b"abcdef"[..]);
        assert_eq!(decoder.next().unwrap().unwrap().kind, ACK);
        assert!(decoder.next().unwrap().is_none());
    }

    #[test]
    fn rejects_oversized_frame_from_its_header() {
        let mut decoder = Decoder::default();
        decoder.append(&[STDOUT, 1, 0, 0, 1]);
        assert!(decoder.next().is_err());
    }

    #[test]
    fn replays_unacknowledged_actions_and_drops_them_if_the_host_was_revived() {
        let mut session = Resume::new();
        let original_hello = session.hello();
        let reply = |ack: u64, mark| [&ack.to_be_bytes()[..], &[mark; 16]].concat();
        session.session_ok(&reply(0, 1)).unwrap();
        session.accept(b"a");
        let second = session.accept(b"b");
        session.ack_frame(&1u64.to_be_bytes()).unwrap();
        let hello = session.hello();
        assert_eq!(&hello[21..53], &original_hello[21..53]);
        assert_eq!(&hello[5..13], &2u64.to_be_bytes());
        assert_eq!(&hello[13..21], &2u64.to_be_bytes());
        assert_eq!(&hello[53..], &[1; 16]);
        session.session_ok(&reply(1, 1)).unwrap();
        assert_eq!(session.pending(), Some((2, second)));
        assert!(session.ack_frame(&3u64.to_be_bytes()).is_err());
        assert!(session.session_ok(&reply(1, 2)).is_err());
        session.session_ok(&reply(2, 2)).unwrap();
        assert!(session.pending().is_none());
    }
}
