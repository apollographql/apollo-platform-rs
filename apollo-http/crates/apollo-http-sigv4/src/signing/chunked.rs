//! Streaming body wrapper for `STREAMING-AWS4-HMAC-SHA256-PAYLOAD` chunked
//! signing.

use std::collections::VecDeque;
use std::pin::Pin;
use std::task::{Context, Poll};
use std::time::SystemTime;

use apollo_opentelemetry::metrics::AddValueGuard;
use aws_sigv4::http_request::SigningSettings;
use aws_sigv4::sign::v4;
use aws_smithy_runtime_api::client::identity::Identity;
use bytes::{Bytes, BytesMut};
use http_body::{Body, Frame, SizeHint};
use opentelemetry::trace::TraceContextExt as _;
use opentelemetry::{Context as OtelContext, KeyValue};
use tower::BoxError;

use super::build_v4_signing_params;
use super::error::SigV4SigningError;
use super::instruments::{ATTR_ERROR, ERROR_TYPE_SIGNING};

/// Wire-format constants per the SigV4 chunked-upload spec.
const CHUNK_SIG_HEADER: &[u8] = b";chunk-signature=";
const CRLF: &[u8] = b"\r\n";

/// Number of hex characters in a SigV4 HMAC-SHA256 signature.
const SIGNATURE_HEX_LEN: u64 = 64;

/// Build the Content-Length the wire body will produce when the original
/// `decoded_size` is split into `chunk_size` pieces and re-framed as SigV4
/// chunks.
pub(super) fn framed_content_length(decoded_size: u64, chunk_size: usize) -> u64 {
    let chunk_size = chunk_size as u64;
    let full_chunks = decoded_size / chunk_size;
    let remainder = decoded_size % chunk_size;

    let mut total = 0u64;
    if full_chunks > 0 {
        total += full_chunks * (chunk_size + chunk_framing_overhead(chunk_size));
    }
    if remainder > 0 {
        total += remainder + chunk_framing_overhead(remainder);
    }
    // Terminal chunk: "0;chunk-signature=<sig>\r\n\r\n"
    total += 1 + CHUNK_SIG_HEADER.len() as u64 + SIGNATURE_HEX_LEN + (CRLF.len() as u64) * 2;
    total
}

fn chunk_framing_overhead(data_len: u64) -> u64 {
    let hex_len = hex_len(data_len);
    hex_len + CHUNK_SIG_HEADER.len() as u64 + SIGNATURE_HEX_LEN + (CRLF.len() as u64) * 2
}

fn hex_len(n: u64) -> u64 {
    if n == 0 {
        1
    } else {
        // floor(log16(n)) + 1
        (64 - n.leading_zeros() as u64).div_ceil(4)
    }
}

/// Streaming SigV4 chunked body. Wraps an inner [`Body`], partitions its
/// data frames into `chunk_size` SigV4 chunks, signs each chunk by chaining
/// from the previous signature, and emits the framed wire bytes.
pub(super) struct ChunkedBody<B> {
    inner: B,
    chunk_size: usize,
    region: String,
    service_name: String,
    time: SystemTime,
    credentials: Identity,
    accumulator: BytesMut,
    running_signature: String,
    framed_length: u64,
    queue: VecDeque<Bytes>,
    inner_done: bool,
    terminal_emitted: bool,
    /// Span context inherited from the signing future. Held here to keep the
    /// signing span alive through streaming. The span covers the full
    /// chunked-upload lifetime, ending when this body is dropped.
    span_cx: OtelContext,
    /// Counter guard inherited from the signing future. Held here so the
    /// metric fires when the body finishes streaming rather than when the
    /// signing setup completes.
    counter_guard: AddValueGuard<u64>,
}

/// Construction inputs for [`ChunkedBody`]. Grouped into a struct to keep
/// the call site readable and silence `clippy::too_many_arguments`.
pub(super) struct ChunkedBodyConfig {
    pub(super) chunk_size: usize,
    pub(super) region: String,
    pub(super) service_name: String,
    pub(super) time: SystemTime,
    pub(super) credentials: Identity,
    pub(super) seed_signature: String,
    pub(super) decoded_content_length: u64,
    pub(super) span_cx: OtelContext,
    pub(super) counter_guard: AddValueGuard<u64>,
}

impl<B> ChunkedBody<B> {
    /// Wraps `inner` so its data frames are accumulated into `chunk_size`-byte
    /// SigV4 chunks, each signed by chaining from `seed_signature`.
    pub(super) fn new(inner: B, cfg: ChunkedBodyConfig) -> Self {
        let framed_length = framed_content_length(cfg.decoded_content_length, cfg.chunk_size);
        Self {
            inner,
            chunk_size: cfg.chunk_size,
            region: cfg.region,
            service_name: cfg.service_name,
            time: cfg.time,
            credentials: cfg.credentials,
            accumulator: BytesMut::with_capacity(cfg.chunk_size),
            running_signature: cfg.seed_signature,
            framed_length,
            queue: VecDeque::new(),
            inner_done: false,
            terminal_emitted: false,
            span_cx: cfg.span_cx,
            counter_guard: cfg.counter_guard,
        }
    }
}

impl<B> ChunkedBody<B> {
    /// Signs `chunk_data` (possibly empty for the terminal chunk), advances
    /// `self.running_signature` to the new chunk's signature, and returns the
    /// fully-framed wire bytes:
    /// `{size-hex};chunk-signature={sig}\r\n<data>\r\n`. The terminal chunk
    /// is just this with `chunk_data` empty — the same `0` size and CRLF CRLF
    /// trailer fall out of the formula.
    fn sign_chunk(&mut self, chunk_data: Bytes) -> Result<Bytes, SigV4SigningError> {
        let params = build_v4_signing_params(
            &self.credentials,
            &self.region,
            &self.service_name,
            self.time,
            SigningSettings::default(),
        )?;
        let output = v4::sign_chunk(&chunk_data, &self.running_signature, &params)
            .map_err(|source| SigV4SigningError::Signing { source })?;
        let signature = output.signature();

        let size_hex = format!("{:x}", chunk_data.len());
        let mut framed = BytesMut::with_capacity(
            size_hex.len()
                + CHUNK_SIG_HEADER.len()
                + signature.len()
                + CRLF.len()
                + chunk_data.len()
                + CRLF.len(),
        );
        framed.extend_from_slice(size_hex.as_bytes());
        framed.extend_from_slice(CHUNK_SIG_HEADER);
        framed.extend_from_slice(signature.as_bytes());
        framed.extend_from_slice(CRLF);
        framed.extend_from_slice(&chunk_data);
        framed.extend_from_slice(CRLF);

        self.running_signature = signature.to_string();
        Ok(framed.freeze())
    }
}

impl<B> ChunkedBody<B>
where
    B: Body<Data = Bytes> + Unpin,
    B::Error: Into<BoxError> + Send + Sync + 'static,
{
    fn poll_frame_inner(
        &mut self,
        cx: &mut Context<'_>,
    ) -> Poll<Option<Result<Frame<Bytes>, SigV4SigningError>>> {
        loop {
            if let Some(bytes) = self.queue.pop_front() {
                return Poll::Ready(Some(Ok(Frame::data(bytes))));
            }

            // If inner is exhausted and accumulator is empty, emit the
            // terminal chunk (once) and then end the stream.
            if self.inner_done && self.accumulator.is_empty() {
                if !self.terminal_emitted {
                    let terminal = self.sign_chunk(Bytes::new())?;
                    self.terminal_emitted = true;
                    return Poll::Ready(Some(Ok(Frame::data(terminal))));
                }
                return Poll::Ready(None);
            }

            // If inner is done but the accumulator still has data, flush
            // the last partial chunk before emitting the terminal.
            if self.inner_done {
                let remaining = self.accumulator.split().freeze();
                let framed = self.sign_chunk(remaining)?;
                self.queue.push_back(framed);
                continue;
            }

            match Pin::new(&mut self.inner).poll_frame(cx) {
                Poll::Pending => return Poll::Pending,
                Poll::Ready(None) => {
                    self.inner_done = true;
                    continue;
                }
                Poll::Ready(Some(Err(e))) => {
                    return Poll::Ready(Some(Err(SigV4SigningError::BodyRead {
                        source: e.into(),
                    })));
                }
                Poll::Ready(Some(Ok(frame))) => {
                    let Ok(data) = frame.into_data() else {
                        // Trailer frames are ignored — chunked signing
                        // re-frames data-only.
                        continue;
                    };
                    self.accumulator.extend_from_slice(&data);
                    let chunk_size = self.chunk_size;
                    while self.accumulator.len() >= chunk_size {
                        let chunk_data = self.accumulator.split_to(chunk_size).freeze();
                        let framed = self.sign_chunk(chunk_data)?;
                        self.queue.push_back(framed);
                    }
                    continue;
                }
            }
        }
    }
}

impl<B> Body for ChunkedBody<B>
where
    B: Body<Data = Bytes> + Unpin,
    B::Error: Into<BoxError> + Send + Sync + 'static,
{
    type Data = Bytes;
    type Error = BoxError;

    fn poll_frame(
        self: Pin<&mut Self>,
        cx: &mut Context<'_>,
    ) -> Poll<Option<Result<Frame<Bytes>, BoxError>>> {
        let this = self.get_mut();
        let result = this.poll_frame_inner(cx);
        if matches!(&result, Poll::Ready(Some(Err(_)))) {
            this.span_cx
                .span()
                .set_attribute(KeyValue::new(ATTR_ERROR, ERROR_TYPE_SIGNING));
            this.counter_guard
                .set(KeyValue::new(ATTR_ERROR, ERROR_TYPE_SIGNING));
        }
        result.map_err(BoxError::from)
    }

    fn size_hint(&self) -> SizeHint {
        SizeHint::with_exact(self.framed_length)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hex_len_handles_known_values() {
        assert_eq!(hex_len(0), 1);
        assert_eq!(hex_len(1), 1);
        assert_eq!(hex_len(15), 1);
        assert_eq!(hex_len(16), 2);
        assert_eq!(hex_len(255), 2);
        assert_eq!(hex_len(256), 3);
        assert_eq!(hex_len(65535), 4);
        assert_eq!(hex_len(65536), 5);
        assert_eq!(hex_len(0xFFFF_FFFF), 8);
        assert_eq!(hex_len(0x1_0000_0000), 9);
    }

    #[test]
    fn framed_length_matches_aws_example() {
        // From https://docs.aws.amazon.com/AmazonS3/latest/API/sigv4-streaming.html
        // 66_560 byte payload, 65_536 byte chunks → framed Content-Length
        // 66_824 (per the doc's example PUT).
        let framed = framed_content_length(66_560, 65_536);
        assert_eq!(framed, 66_824);
    }

    #[test]
    fn framed_length_handles_single_chunk_payload() {
        // 100 byte body in a 64 KiB chunk: one data chunk + terminal.
        // Data chunk overhead = hex("64") = 2 chars + ";chunk-signature=" (17)
        //                       + 64 sig + 2 (CRLF) + 2 (CRLF) = 87
        // Body bytes = 100. Terminal chunk = 1 + 17 + 64 + 4 = 86.
        // Total = 100 + 87 + 86 = 273.
        let framed = framed_content_length(100, 65_536);
        assert_eq!(framed, 273);
    }

    #[test]
    fn framed_length_handles_empty_body() {
        // Only the terminal chunk: 1 + 17 + 64 + 4 = 86.
        let framed = framed_content_length(0, 65_536);
        assert_eq!(framed, 86);
    }
}
